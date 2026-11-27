#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app_state;
mod core;
mod platform;
mod wiring_modem;
mod wiring_tools;

use anyhow::Result;
use app_state::{module_title, AppRuntime};
use slint::ComponentHandle;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};

slint::include_modules!();

fn main() -> Result<()> {
    let storage = core::storage::PortableStorage::initialize()?;
    let settings = storage.load_or_migrate_settings()?;
    let db = Arc::new(core::db::Database::open_and_migrate(&storage.db_path())?);
    let runtime = AppRuntime::new(storage, settings, db)?;

    let main_window = MainWindow::new()?;
    main_window.set_app_version(env!("CARGO_PKG_VERSION").into());
    main_window.set_user_data_path(runtime.storage.root_dir().display().to_string().into());
    runtime.refresh_all_ui(&main_window);

    // Wire detachable native windows (↗)
    let detached_windows: Rc<RefCell<HashMap<String, DetachedWindow>>> =
        Rc::new(RefCell::new(HashMap::new()));
    {
        let detached_ref = detached_windows.clone();
        main_window.on_detach_module(move |module_id| {
            let key = module_id.to_string();
            let mut map = detached_ref.borrow_mut();
            if let Some(existing) = map.get(&key) {
                let _ = existing.show();
                return;
            }
            if let Ok(win) = DetachedWindow::new() {
                win.set_module_id(module_id.clone());
                win.set_window_title(format!("Huawei E173 Studio — {}", module_title(&key)).into());
                let _ = win.show();
                map.insert(key, win);
            }
        });
    }

    // Wire all 12 modules to real hardware/storage/service backends
    wiring_modem::wire_modem_callbacks(&main_window, &runtime);
    wiring_tools::wire_tools_callbacks(&main_window, &runtime);

    // Windows real USB Hotplug watcher (WM_DEVICECHANGE)
    #[cfg(target_os = "windows")]
    {
        let flag = runtime.rescan_flag.clone();
        platform::windows::hotplug::UsbHotplugWatcher::spawn(move || {
            flag.store(true, Ordering::SeqCst);
        });
    }

    // Background COM-port discovery + adaptive telemetry polling (5s active / 60s when SIM missing)
    {
        let st_bg = runtime.clone();
        let wm_bg = main_window.as_weak();
        std::thread::spawn(move || {
            let mut last_poll = Instant::now() - Duration::from_secs(120);
            loop {
                let auto_conn = st_bg.settings.lock().map(|s| s.auto_connect).unwrap_or(true);
                let forced = st_bg.rescan_flag.swap(false, Ordering::SeqCst);
                let sim_ready = st_bg.active_modem().map(|m| m.sim_ready).unwrap_or(false);
                let interval_sec = st_bg
                    .settings
                    .lock()
                    .map(|s| {
                        if sim_ready {
                            s.poll_active_sec.max(3)
                        } else {
                            s.poll_no_sim_sec.max(15)
                        }
                    })
                    .unwrap_or(15);

                if auto_conn && (forced || last_poll.elapsed() >= Duration::from_secs(interval_sec)) {
                    let _ = st_bg.rescan_hardware_modems();
                    last_poll = Instant::now();
                    let st_ui = st_bg.clone();
                    let wm_ui = wm_bg.clone();
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(w) = wm_ui.upgrade() {
                            st_ui.refresh_modems_ui(&w);
                        }
                    });
                }

                // Quick URC check (+CLIP / +CMTI) on active modem when idle
                if let Some(modem) = st_bg.active_modem() {
                    if !st_bg.voice.state.active.load(Ordering::Relaxed) {
                        if let Ok(mut sess) = core::serial_session::SerialSession::open(&modem.port_at, st_bg.baud_rate()) {
                            for urc in sess.poll_urcs() {
                                match urc {
                                    core::events::UrcEvent::CallerId { number } => {
                                        let st_u = st_bg.clone();
                                        let wm_u = wm_bg.clone();
                                        let m_lbl = modem.label.clone();
                                        let _ = slint::invoke_from_event_loop(move || {
                                            let cname = st_u.db.lookup_contact_name(&number).unwrap_or_default();
                                            let display = if cname.is_empty() { number } else { format!("{cname} ({number})") };
                                            st_u.show_popup(wm_u, "call", "Входящий звонок (+CLIP)", &display, "Голосовой вызов по линии модема", &m_lbl);
                                        });
                                    }
                                    core::events::UrcEvent::IncomingSms { .. } => {
                                        let st_u = st_bg.clone();
                                        let wm_u = wm_bg.clone();
                                        let m_lbl = modem.label.clone();
                                        let _ = slint::invoke_from_event_loop(move || {
                                            if let Some(w) = wm_u.upgrade() {
                                                w.invoke_sync_sms();
                                                st_u.db.log_system("INFO", &m_lbl, "Получено событие +CMTI — автосинхронизация SMS");
                                            }
                                        });
                                    }
                                    _ => {}
                                }
                            }
                        }
                    }
                }

                std::thread::sleep(Duration::from_millis(750));
            }
        });
    }

    // 1-second UI telemetry timer (zero-cost no-op when Profiler and Voice Bridge are both OFF)
    let telemetry_timer = slint::Timer::default();
    {
        let st_t = runtime.clone();
        let wm_t = main_window.as_weak();
        telemetry_timer.start(
            slint::TimerMode::Repeated,
            Duration::from_secs(1),
            move || {
                let Some(w) = wm_t.upgrade() else { return };

                if st_t.voice.state.active.load(Ordering::Relaxed) {
                    let tx = st_t.voice.state.tx_bytes.load(Ordering::Relaxed);
                    let rx = st_t.voice.state.rx_bytes.load(Ordering::Relaxed);
                    w.set_pcm_stats(format!("TX: {tx} B · RX: {rx} B").into());
                }

                if st_t.profiler.is_enabled() {
                    #[cfg(target_os = "windows")]
                    {
                        let m = platform::windows::metrics::read_windows_process_metrics();
                        w.set_prof_cpu_total(format!("{:.1}%", m.cpu_percent).into());
                        w.set_prof_cpu_detail(
                            format!(
                                "User: {:.1}% · Kernel: {:.1}% · Пик: {:.1}%",
                                m.cpu_user_percent, m.cpu_kernel_percent, m.cpu_peak_percent
                            )
                            .into(),
                        );
                        w.set_prof_ram_ws(format!("{:.1} МБ", m.working_set_mb).into());
                        w.set_prof_ram_priv(format!("Private: {:.1} МБ", m.private_bytes_mb).into());
                        w.set_prof_handles(format!("{}", m.handle_count).into());
                        w.set_prof_gdi_user(
                            format!("GDI: {} · USER: {}", m.gdi_objects, m.user_objects).into(),
                        );
                        w.set_prof_subsystems(st_t.profiler.format_subsystems_summary().into());
                    }
                }
            },
        );
    }

    // Windows System Tray (Показать / Выход)
    #[cfg(target_os = "windows")]
    let _tray_guard = {
        let tray = platform::windows::tray::SystemTrayController::init().ok();
        let tray_timer = slint::Timer::default();
        if let Some(ref ctrl) = tray {
            let show_id = ctrl.show_id.clone();
            let quit_id = ctrl.quit_id.clone();
            let weak_for_tray = main_window.as_weak();
            tray_timer.start(
                slint::TimerMode::Repeated,
                Duration::from_millis(200),
                move || {
                    while let Ok(ev) = tray_icon::menu::MenuEvent::receiver().try_recv() {
                        if ev.id() == &show_id {
                            if let Some(w) = weak_for_tray.upgrade() {
                                let _ = w.show();
                            }
                        } else if ev.id() == &quit_id {
                            let _ = slint::quit_event_loop();
                        }
                    }
                },
            );
        }
        (tray, tray_timer)
    };

    let weak_win = main_window.as_weak();
    main_window.window().on_close_requested(move || {
        if let Some(w) = weak_win.upgrade() {
            if w.get_minimize_to_tray() {
                let _ = w.hide();
                return slint::CloseRequestResponse::KeepWindowShown;
            }
        }
        slint::CloseRequestResponse::HideWindow
    });

    main_window.run()?;
    Ok(())
}
