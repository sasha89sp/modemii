pub mod core;
pub mod platform;

#[cfg(feature = "ui")]
pub mod app_state;
#[cfg(feature = "ui")]
pub mod background;
#[cfg(feature = "ui")]
pub mod wiring_modem;
#[cfg(feature = "ui")]
pub mod wiring_tools;

#[cfg(feature = "ui")]
use anyhow::Result;
#[cfg(feature = "ui")]
use app_state::{apply_system_accent_to_theme, module_title, AppRuntime};
#[cfg(feature = "ui")]
use slint::ComponentHandle;
#[cfg(feature = "ui")]
use std::cell::RefCell;
#[cfg(feature = "ui")]
use std::collections::HashMap;
#[cfg(feature = "ui")]
use std::rc::Rc;
#[cfg(feature = "ui")]
use std::sync::atomic::Ordering;
#[cfg(feature = "ui")]
use std::sync::{Arc, Mutex};
#[cfg(feature = "ui")]
use std::time::Duration;

#[cfg(feature = "ui")]
slint::include_modules!();

#[cfg(feature = "ui")]
fn wire_all_store(store: &AppStore<'_>, runtime: &AppRuntime) {
    wiring_modem::wire_modem_callbacks(store, runtime);
    wiring_tools::wire_tools_callbacks(store, runtime);
}

/// Primary library entry point (keeps `main.rs` thin and ready for future Android/Linux ports).
#[cfg(feature = "ui")]
pub fn run() -> Result<()> {
    let launch = core::storage::parse_launch_args(std::env::args());
    let storage = core::storage::PortableStorage::initialize_with_dir(launch.custom_data_dir)?;

    // Install panic crash.log hook before any runtime work
    core::logging::install_panic_hook(storage.crash_log_path());

    // Enforce Single Instance BEFORE opening SQLite
    let main_weak_slot: Arc<Mutex<Option<slint::Weak<MainWindow>>>> = Arc::new(Mutex::new(None));
    #[cfg(target_os = "windows")]
    let _single_instance_guard = {
        let slot = main_weak_slot.clone();
        match platform::windows::single_instance::acquire_single_instance(
            storage.root_dir(),
            storage.is_read_only(),
            move || {
                let slot_ui = slot.clone();
                let _ = slint::invoke_from_event_loop(move || {
                    if let Ok(guard) = slot_ui.lock() {
                        if let Some(ref weak) = *guard {
                            if let Some(w) = weak.upgrade() {
                                let _ = w.show();
                            }
                        }
                    }
                });
            },
        ) {
            platform::windows::single_instance::SingleInstanceOutcome::Primary(guard) => guard,
            platform::windows::single_instance::SingleInstanceOutcome::SecondaryNotified => {
                return Ok(());
            }
        }
    };

    let settings = storage.load_or_migrate_settings()?;
    core::logging::init_tracing(
        storage.logs_dir(),
        &settings.log_level,
        storage.is_read_only(),
    );
    tracing::info!(
        version = env!("CARGO_PKG_VERSION"),
        data_dir = %storage.root_dir().display(),
        read_only = storage.is_read_only(),
        "Starting Huawei E173 Studio"
    );

    let initial_geo = settings.main_window_geo.clone();

    let (db_raw, db_warn) =
        core::db::Database::open_checked(&storage.db_path(), storage.is_read_only())?;
    if let Some(warn) = db_warn {
        storage.mark_read_only(warn);
    }
    let db = Arc::new(db_raw);
    let runtime = AppRuntime::new(storage, settings, db)?;
    let initial_dark = runtime.effective_dark_theme();

    let main_window = MainWindow::new()?;
    if let Ok(mut slot) = main_weak_slot.lock() {
        *slot = Some(main_window.as_weak());
    }

    if let Some(geo) = initial_geo {
        if geo.width >= 480 && geo.height >= 360 {
            main_window
                .window()
                .set_size(slint::PhysicalSize::new(geo.width, geo.height));
            if geo.width < 768 {
                main_window.global::<FluentTheme>().set_touch_mode(true);
                main_window.global::<FluentTheme>().set_compact_layout(true);
                runtime.builder_single_column.store(true, Ordering::Relaxed);
            } else if geo.width < 984 {
                main_window.global::<FluentTheme>().set_compact_layout(true);
            }
        }
        if let (Some(x), Some(y)) = (geo.x, geo.y) {
            let (vx, vy) =
                platform::ensure_window_on_visible_monitor(x, y, geo.width, geo.height);
            main_window
                .window()
                .set_position(slint::PhysicalPosition::new(vx, vy));
        }
    }

    apply_system_accent_to_theme(&main_window.global::<FluentTheme>());
    runtime.register_main_window(&main_window);
    wire_all_store(&main_window.global::<AppStore>(), &runtime);
    main_window.set_dark_theme(initial_dark);
    runtime.sync_all_stores();

    // Wire detachable native windows (↗) with shared AppStore sync + monitor-checked geometry
    let detached_windows: Rc<RefCell<HashMap<String, DetachedWindow>>> =
        Rc::new(RefCell::new(HashMap::new()));
    {
        let detached_ref = detached_windows.clone();
        let rt_det = runtime.clone();
        main_window.on_detach_module(move |module_id| {
            rt_det.touch_activity();
            let key = module_id.to_string();
            let mut map = detached_ref.borrow_mut();
            if let Some(existing) = map.get(&key) {
                let _ = existing.show();
                return;
            }
            if let Ok(win) = DetachedWindow::new() {
                win.set_module_id(module_id.clone());
                win.set_window_title(format!("Huawei E173 Studio — {}", module_title(&key)).into());
                let is_dark = rt_det.effective_dark_theme();
                let saved_geo = rt_det
                    .settings
                    .lock()
                    .ok()
                    .and_then(|s| s.detached_window_geos.get(&key).cloned());
                apply_system_accent_to_theme(&win.global::<FluentTheme>());
                win.set_dark_theme(is_dark);
                if let Some(geo) = saved_geo {
                    if geo.width >= 360 && geo.height >= 260 {
                        win.window()
                            .set_size(slint::PhysicalSize::new(geo.width, geo.height));
                    }
                    if let (Some(x), Some(y)) = (geo.x, geo.y) {
                        let (vx, vy) = platform::ensure_window_on_visible_monitor(
                            x,
                            y,
                            geo.width,
                            geo.height,
                        );
                        win.window()
                            .set_position(slint::PhysicalPosition::new(vx, vy));
                    }
                }
                wire_all_store(&win.global::<AppStore>(), &rt_det);
                rt_det.register_detached_window(&win);
                rt_det.sync_store(&win.global::<AppStore>());

                let weak_dw = win.as_weak();
                let rt_save = rt_det.clone();
                let key_save = key.clone();
                let det_map_close = detached_ref.clone();
                win.window().on_close_requested(move || {
                    if let Some(dw) = weak_dw.upgrade() {
                        let sz = dw.window().size();
                        let pos = dw.window().position();
                        if sz.width >= 360 && sz.height >= 260 {
                            if let Ok(mut s) = rt_save.settings.lock() {
                                s.detached_window_geos.insert(
                                    key_save.clone(),
                                    core::storage::WindowGeometry {
                                        width: sz.width,
                                        height: sz.height,
                                        x: Some(pos.x),
                                        y: Some(pos.y),
                                    },
                                );
                            }
                            let _ = rt_save.save_settings_now();
                        }
                    }
                    // Free GPU/RAM surface of closed detached window on the next UI tick (UI-thread Timer avoids Send bound on Rc)
                    let map_drop = det_map_close.clone();
                    let k_drop = key_save.clone();
                    slint::Timer::single_shot(Duration::from_millis(50), move || {
                        map_drop.borrow_mut().remove(&k_drop);
                        platform::trim_process_working_set();
                    });
                    slint::CloseRequestResponse::HideWindow
                });

                let _ = win.show();
                map.insert(key, win);
            }
        });
    }

    // Windows real USB Hotplug watcher (WM_DEVICECHANGE)
    #[cfg(target_os = "windows")]
    {
        let flag = runtime.rescan_flag.clone();
        platform::windows::hotplug::UsbHotplugWatcher::spawn(move || {
            flag.store(true, Ordering::SeqCst);
        });
    }

    background::spawn_background_modem_worker(runtime.clone(), main_window.as_weak());

    // 1-second UI telemetry timer (live call duration, PCM stats, optional Profiler)
    let telemetry_timer = slint::Timer::default();
    {
        let st_t = runtime.clone();
        telemetry_timer.start(
            slint::TimerMode::Repeated,
            Duration::from_secs(1),
            move || {
                if st_t.call_active_state.load(Ordering::Relaxed) {
                    let secs = st_t
                        .active_call_start
                        .lock()
                        .ok()
                        .and_then(|g| g.as_ref().map(|(t, _)| t.elapsed().as_secs()))
                        .unwrap_or(0);
                    let answered = st_t.call_answered_state.load(Ordering::Relaxed);
                    let prefix = if answered { "Разговор" } else { "Вызов" };
                    let dur_txt = format!("{prefix} · {:02}:{:02} ({secs} с)", secs / 60, secs % 60);
                    st_t.for_each_store(|s| s.set_call_duration_text(dur_txt.clone().into()));
                }

                if st_t.voice.state.active.load(Ordering::Relaxed) {
                    let tx = st_t.voice.state.tx_bytes.load(Ordering::Relaxed);
                    let rx = st_t.voice.state.rx_bytes.load(Ordering::Relaxed);
                    let txt = format!("TX: {tx} B · RX: {rx} B");
                    st_t.for_each_store(|s| s.set_pcm_stats(txt.clone().into()));
                }

                if st_t.profiler.is_enabled() {
                    #[cfg(target_os = "windows")]
                    {
                        let m = platform::windows::metrics::read_windows_process_metrics();
                        let cpu_t = format!("{:.1}%", m.cpu_percent);
                        let cpu_d = format!(
                            "User: {:.1}% · Kernel: {:.1}% · Пик: {:.1}%",
                            m.cpu_user_percent, m.cpu_kernel_percent, m.cpu_peak_percent
                        );
                        let ram_w = format!("{:.1} МБ", m.working_set_mb);
                        let ram_p = format!(
                            "Private: {:.1} МБ · Пик: {:.1} МБ",
                            m.private_bytes_mb, m.peak_working_set_mb
                        );
                        let handles = format!("{}", m.handle_count);
                        let gdi = format!("GDI: {} · USER: {}", m.gdi_objects, m.user_objects);
                        let subs = st_t.profiler.format_subsystems_summary();
                        let bottlenecks = st_t.profiler.analyze_bottlenecks(&m);
                        st_t.for_each_store(|s| {
                            s.set_prof_cpu_total(cpu_t.clone().into());
                            s.set_prof_cpu_detail(cpu_d.clone().into());
                            s.set_prof_ram_ws(ram_w.clone().into());
                            s.set_prof_ram_priv(ram_p.clone().into());
                            s.set_prof_handles(handles.clone().into());
                            s.set_prof_gdi_user(gdi.clone().into());
                            s.set_prof_subsystems(subs.clone().into());
                            s.set_prof_bottlenecks(bottlenecks.clone().into());
                        });
                    }
                }
            },
        );
    }

    // Windows System Tray (left-click restore + Показать / Выход)
    #[cfg(target_os = "windows")]
    let _tray_guard = {
        let tray = match platform::windows::tray::SystemTrayController::init() {
            Ok(ctrl) => Some(ctrl),
            Err(e) => {
                tracing::warn!("System tray init failed: {e}");
                runtime.db.log_system("WARN", "TRAY", &format!("Ошибка создания иконки трея: {e}"));
                None
            }
        };
        let tray_timer = slint::Timer::default();
        if let Some(ref ctrl) = tray {
            let show_id = ctrl.show_id.clone();
            let quit_id = ctrl.quit_id.clone();
            let weak_for_tray = main_window.as_weak();
            let rt_tray = runtime.clone();
            tray_timer.start(
                slint::TimerMode::Repeated,
                Duration::from_millis(200),
                move || {
                    while let Ok(ev) = tray_icon::TrayIconEvent::receiver().try_recv() {
                        if matches!(
                            ev,
                            tray_icon::TrayIconEvent::Click {
                                button: tray_icon::MouseButton::Left,
                                button_state: tray_icon::MouseButtonState::Up,
                                ..
                            } | tray_icon::TrayIconEvent::DoubleClick {
                                button: tray_icon::MouseButton::Left,
                                ..
                            }
                        ) {
                            rt_tray.in_tray.store(false, Ordering::Relaxed);
                            rt_tray.touch_activity();
                            if let Some(w) = weak_for_tray.upgrade() {
                                let _ = w.show();
                            }
                        }
                    }
                    while let Ok(ev) = tray_icon::menu::MenuEvent::receiver().try_recv() {
                        if ev.id() == &show_id {
                            rt_tray.in_tray.store(false, Ordering::Relaxed);
                            rt_tray.touch_activity();
                            if let Some(w) = weak_for_tray.upgrade() {
                                let _ = w.show();
                            }
                        } else if ev.id() == &quit_id {
                            rt_tray.db.checkpoint_truncate();
                            let _ = slint::quit_event_loop();
                        }
                    }
                },
            );
        }
        (tray, tray_timer)
    };

    let weak_win = main_window.as_weak();
    let rt_close = runtime.clone();
    main_window.window().on_close_requested(move || {
        if let Some(w) = weak_win.upgrade() {
            let sz = w.window().size();
            let pos = w.window().position();
            if sz.width >= 480 && sz.height >= 360 {
                if let Ok(mut s) = rt_close.settings.lock() {
                    s.main_window_geo = Some(core::storage::WindowGeometry {
                        width: sz.width,
                        height: sz.height,
                        x: Some(pos.x),
                        y: Some(pos.y),
                    });
                }
                let _ = rt_close.save_settings_now();
            }
            if w.global::<AppStore>().get_minimize_to_tray() {
                rt_close.in_tray.store(true, Ordering::Relaxed);
                let _ = w.hide();
                platform::trim_process_working_set();
                return slint::CloseRequestResponse::KeepWindowShown;
            }
        }
        rt_close.db.checkpoint_truncate();
        let _ = slint::quit_event_loop();
        slint::CloseRequestResponse::HideWindow
    });

    if launch.start_minimized {
        runtime.in_tray.store(true, Ordering::Relaxed);
        platform::trim_process_working_set();
    } else {
        main_window.show()?;
    }

    slint::run_event_loop_until_quit()?;
    runtime.db.checkpoint_truncate();
    Ok(())
}
