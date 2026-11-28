#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app_state;
mod core;
mod platform;
mod wiring_modem;
mod wiring_tools;

use anyhow::Result;
use app_state::{module_title, AppRuntime};
use chrono::Local;
use core::scenario_runner::{run_batch_and_export, ProgressCallback};
use slint::ComponentHandle;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};

slint::include_modules!();

fn wire_all_store(store: &AppStore<'_>, runtime: &AppRuntime) {
    wiring_modem::wire_modem_callbacks(store, runtime);
    wiring_tools::wire_tools_callbacks(store, runtime);
}

fn main() -> Result<()> {
    let storage = core::storage::PortableStorage::initialize()?;
    let settings = storage.load_or_migrate_settings()?;
    let initial_dark = settings.dark_theme;
    let initial_geo = settings.main_window_geo.clone();
    let db = Arc::new(core::db::Database::open_and_migrate(&storage.db_path())?);
    let runtime = AppRuntime::new(storage, settings, db)?;

    let main_window = MainWindow::new()?;
    if let Some(geo) = initial_geo {
        if geo.width >= 480 && geo.height >= 360 {
            main_window
                .window()
                .set_size(slint::PhysicalSize::new(geo.width, geo.height));
        }
        if let (Some(x), Some(y)) = (geo.x, geo.y) {
            if (-10_000..=10_000).contains(&x) && (-10_000..=10_000).contains(&y) {
                main_window
                    .window()
                    .set_position(slint::PhysicalPosition::new(x, y));
            }
        }
    }
    runtime.register_main_window(&main_window);
    wire_all_store(&main_window.global::<AppStore>(), &runtime);
    main_window.set_dark_theme(initial_dark);
    runtime.sync_all_stores();

    // Wire detachable native windows (↗) with shared AppStore sync + remembered size/position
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
                let (is_dark, saved_geo) = rt_det
                    .settings
                    .lock()
                    .map(|s| (s.dark_theme, s.detached_window_geos.get(&key).cloned()))
                    .unwrap_or((true, None));
                win.set_dark_theme(is_dark);
                if let Some(geo) = saved_geo {
                    if geo.width >= 360 && geo.height >= 260 {
                        win.window()
                            .set_size(slint::PhysicalSize::new(geo.width, geo.height));
                    }
                    if let (Some(x), Some(y)) = (geo.x, geo.y) {
                        if (-10_000..=10_000).contains(&x) && (-10_000..=10_000).contains(&y) {
                            win.window()
                                .set_position(slint::PhysicalPosition::new(x, y));
                        }
                    }
                }
                wire_all_store(&win.global::<AppStore>(), &rt_det);
                rt_det.register_detached_window(&win);
                rt_det.sync_store(&win.global::<AppStore>());

                let weak_dw = win.as_weak();
                let rt_save = rt_det.clone();
                let key_save = key.clone();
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

    // Background COM-port discovery, operator auto-run, and URC polling (+CLIP / +CMTI / +CDS)
    {
        let st_bg = runtime.clone();
        let wm_bg = main_window.as_weak();
        std::thread::spawn(move || {
            let mut last_poll = Instant::now() - Duration::from_secs(120);
            let mut last_clcc = Instant::now() - Duration::from_secs(10);
            loop {
                let auto_conn = st_bg.settings.lock().map(|s| s.auto_connect).unwrap_or(true);
                let forced = st_bg.rescan_flag.swap(false, Ordering::SeqCst);
                let sim_ready = st_bg.active_modem().map(|m| m.sim_ready).unwrap_or(false);
                let power_tier = st_bg.current_power_state();
                let poll_dur = st_bg
                    .settings
                    .lock()
                    .map(|s| {
                        core::modem_manager::compute_poll_interval(
                            sim_ready,
                            power_tier,
                            s.poll_active_sec,
                            s.poll_idle_sec,
                            s.poll_tray_sec,
                            s.poll_no_sim_sec,
                        )
                    })
                    .unwrap_or_else(|_| Duration::from_secs(15));

                if auto_conn && (forced || last_poll.elapsed() >= poll_dur) {
                    let scanned_opt = if forced {
                        Some(st_bg.rescan_hardware_modems())
                    } else {
                        st_bg.try_rescan_hardware_modems()
                    };
                    if let Some((scanned, changed)) = scanned_opt {
                        last_poll = Instant::now();
                        check_operator_autorun(&st_bg, &scanned);

                        // Skip redundant UI redraws in idle when modem snapshot is unchanged
                        if forced || changed {
                            let st_ui = st_bg.clone();
                            let _ = slint::invoke_from_event_loop(move || {
                                st_ui.refresh_modems_all();
                            });
                        }
                    }
                }

                // Quick URC (+CLIP / +CMTI / +CDS / +CUSD / ^CONN / ^CEND) and AT+CLCC check when AT port is free
                if let Some(modem) = st_bg.active_modem() {
                    let voice_uses_same_port = st_bg.voice.state.active.load(Ordering::Relaxed)
                        && modem.port_audio.as_deref() == Some(modem.port_at.as_str());
                    if !voice_uses_same_port {
                        if let Ok(_com) = st_bg.com_lock.try_lock() {
                            if let Ok(mut sess) =
                                core::serial_session::SerialSession::open(&modem.port_at, st_bg.baud_rate())
                            {
                                for urc in sess.poll_urcs() {
                                    st_bg.event_bus.publish(core::events::ModemEvent::UrcReceived {
                                        modem_id: modem.modem_id.clone(),
                                        urc: urc.clone(),
                                    });
                                    match urc {
                                        core::events::UrcEvent::CallerId { number } => {
                                            st_bg.db.log_system(
                                                "URC",
                                                &modem.label,
                                                &format!("+CLIP: входящий вызов от {number}"),
                                            );
                                            let st_u = st_bg.clone();
                                            let m_lbl = modem.label.clone();
                                            let _ = slint::invoke_from_event_loop(move || {
                                                let cname =
                                                    st_u.db.lookup_contact_name(&number).unwrap_or_default();
                                                let display = if cname.is_empty() {
                                                    number
                                                } else {
                                                    format!("{cname} ({number})")
                                                };
                                                st_u.show_popup(
                                                    "call",
                                                    "Входящий звонок (+CLIP)",
                                                    &display,
                                                    "Голосовой вызов по линии модема",
                                                    &m_lbl,
                                                );
                                                st_u.refresh_debug_all();
                                            });
                                        }
                                        core::events::UrcEvent::CallConnected { call_id, .. } => {
                                            st_bg.call_answered_state.store(true, Ordering::Relaxed);
                                            if let Ok(mut guard) = st_bg.active_call_start.lock() {
                                                if let Some((_, num)) = guard.as_ref() {
                                                    *guard = Some((Instant::now(), num.clone()));
                                                }
                                            }
                                            let _ = sess.send_at("AT^DDSETEX=2", Duration::from_millis(600));
                                            st_bg.db.log_system(
                                                "URC",
                                                &modem.label,
                                                &format!("^CONN: собеседник ответил (call_id={call_id}), активирован AT^DDSETEX=2"),
                                            );
                                            let st_u = st_bg.clone();
                                            let _ = slint::invoke_from_event_loop(move || {
                                                st_u.for_each_store(|s| {
                                                    s.set_call_clcc_state("Разговор (^CONN:)".into());
                                                    s.set_voice_status(
                                                        "Собеседник ответил (^CONN:) · аудиомост 8 кГц PCM активен"
                                                            .into(),
                                                    );
                                                });
                                                st_u.refresh_debug_all();
                                            });
                                        }
                                        core::events::UrcEvent::CallEnded { duration_sec, .. } => {
                                            st_bg.voice.stop_bridge();
                                            let mut logged_num = String::new();
                                            let mut fallback_dur = duration_sec;
                                            if let Ok(mut guard) = st_bg.active_call_start.lock() {
                                                if let Some((started, num)) = guard.take() {
                                                    logged_num = num;
                                                    if fallback_dur == 0 {
                                                        fallback_dur = started.elapsed().as_secs() as u32;
                                                    }
                                                }
                                            }
                                            if !logged_num.is_empty() {
                                                let _ = st_bg.db.insert_call(
                                                    &modem.imei,
                                                    &modem.label,
                                                    &logged_num,
                                                    "Исходящий",
                                                    fallback_dur,
                                                );
                                            }
                                            st_bg.call_answered_state.store(false, Ordering::Relaxed);
                                            st_bg.call_active_state.store(false, Ordering::Relaxed);
                                            st_bg.db.log_system(
                                                "URC",
                                                &modem.label,
                                                &format!("^CEND: вызов завершён (длит. {fallback_dur} с)"),
                                            );
                                            let st_u = st_bg.clone();
                                            let _ = slint::invoke_from_event_loop(move || {
                                                st_u.for_each_store(|s| {
                                                    s.set_call_active(false);
                                                    s.set_call_clcc_state("Завершён (^CEND:)".into());
                                                    s.set_voice_status(
                                                        format!("Вызов завершён сетью (^CEND:, {fallback_dur} с)").into(),
                                                    );
                                                });
                                                st_u.refresh_calls_and_wavs_all();
                                                st_u.refresh_debug_all();
                                            });
                                        }
                                        core::events::UrcEvent::IncomingSms { .. } => {
                                            let cnt =
                                                st_bg.sms_cmti_count.fetch_add(1, Ordering::Relaxed) + 1;
                                            st_bg.db.log_system(
                                                "URC",
                                                &modem.label,
                                                "Получено событие +CMTI — автосинхронизация SMS",
                                            );
                                            let st_u = st_bg.clone();
                                            let wm_u = wm_bg.clone();
                                            let _ = slint::invoke_from_event_loop(move || {
                                                st_u.for_each_store(|s| s.set_sms_cmti_count(cnt as i32));
                                                if let Some(w) = wm_u.upgrade() {
                                                    w.global::<AppStore>().invoke_sync_sms();
                                                }
                                                st_u.refresh_debug_all();
                                            });
                                        }
                                        core::events::UrcEvent::DeliveryReport { raw } => {
                                            let ts = Local::now().format("%H:%M:%S");
                                            let summary = format!("+CDS [{ts}]: {}", raw.trim());
                                            if let Ok(mut d) = st_bg.sms_diag_state.lock() {
                                                d.2 = summary.clone();
                                            }
                                            st_bg.db.log_system("URC", &modem.label, &summary);
                                            let st_u = st_bg.clone();
                                            let _ = slint::invoke_from_event_loop(move || {
                                                st_u.for_each_store(|s| {
                                                    s.set_sms_diag_cds(summary.clone().into());
                                                });
                                                st_u.refresh_debug_all();
                                            });
                                        }
                                        core::events::UrcEvent::UssdResponse { status, text, dcs } => {
                                            st_bg.db.log_system(
                                                "URC",
                                                &modem.label,
                                                &format!("+CUSD ({status}, DCS {dcs}): {text}"),
                                            );
                                            let st_u = st_bg.clone();
                                            let line = format!("< [URC +CUSD] {text}");
                                            let _ = slint::invoke_from_event_loop(move || {
                                                st_u.append_ussd_log(&line);
                                                st_u.refresh_debug_all();
                                            });
                                        }
                                        _ => {}
                                    }
                                }

                                // Poll AT+CLCC every 2 seconds during an active call to track exact answer state
                                if st_bg.call_active_state.load(Ordering::Relaxed)
                                    && last_clcc.elapsed() >= Duration::from_secs(2)
                                {
                                    last_clcc = Instant::now();
                                    if let Ok(clcc_opt) = sess.query_call_state_clcc() {
                                        let label_txt = match clcc_opt {
                                            Some((0, _)) => {
                                                if !st_bg.call_answered_state.swap(true, Ordering::Relaxed) {
                                                    if let Ok(mut guard) = st_bg.active_call_start.lock() {
                                                        if let Some((_, num)) = guard.as_ref() {
                                                            *guard = Some((Instant::now(), num.clone()));
                                                        }
                                                    }
                                                }
                                                "Разговор (CLCC=0)"
                                            }
                                            Some((2, _)) => "Набор номера (CLCC=2)",
                                            Some((3, _)) => "Идут гудки (CLCC=3)",
                                            Some((4, _)) => "Входящий (CLCC=4)",
                                            Some((5, _)) => "Ожидание (CLCC=5)",
                                            Some(_) => "Активный вызов (CLCC)",
                                            None => "Линия свободна",
                                        };
                                        let st_u = st_bg.clone();
                                        let clcc_s = label_txt.to_string();
                                        let _ = slint::invoke_from_event_loop(move || {
                                            st_u.for_each_store(|s| {
                                                s.set_call_clcc_state(clcc_s.clone().into());
                                            });
                                        });
                                    }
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
        telemetry_timer.start(
            slint::TimerMode::Repeated,
            Duration::from_secs(1),
            move || {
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

    // Windows System Tray (Показать / Выход)
    #[cfg(target_os = "windows")]
    let _tray_guard = {
        let tray = platform::windows::tray::SystemTrayController::init().ok();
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
                    while let Ok(ev) = tray_icon::menu::MenuEvent::receiver().try_recv() {
                        if ev.id() == &show_id {
                            rt_tray.in_tray.store(false, Ordering::Relaxed);
                            rt_tray.touch_activity();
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
                return slint::CloseRequestResponse::KeepWindowShown;
            }
        }
        slint::CloseRequestResponse::HideWindow
    });

    main_window.run()?;
    Ok(())
}

/// Triggers auto-run scenarios once per IMEI+IMSI session when a matching SIM registers.
fn check_operator_autorun(st: &AppRuntime, modems: &[core::events::ModemSnapshot]) {
    let (scenarios, cols) = match st.settings.lock() {
        Ok(s) => (s.scenarios.clone(), s.excel_columns.clone()),
        Err(_) => return,
    };
    let auto_scenarios: Vec<_> = scenarios
        .into_iter()
        .filter(|sc| sc.auto_run_on_register)
        .collect();
    if auto_scenarios.is_empty() {
        return;
    }

    for modem in modems.iter().filter(|m| m.sim_ready && !m.imsi.is_empty() && m.imsi != "—") {
        let op_lower = modem.operator_name.to_lowercase();
        let matched = auto_scenarios.iter().find(|sc| match sc.operator_filter.as_deref() {
            None | Some("") => true,
            Some(f) => op_lower.contains(&f.trim().to_lowercase()),
        });
        let Some(scenario) = matched.cloned() else { continue };

        let claimed = st
            .auto_run_guard
            .lock()
            .map(|mut g| g.try_claim(&modem.imei, &modem.imsi))
            .unwrap_or(false);
        if !claimed {
            continue;
        }

        st.db.log_system(
            "INFO",
            &modem.label,
            &format!("Автозапуск сценария «{}» при регистрации SIM", scenario.name),
        );

        let st_bg = st.clone();
        let st_prog = st.clone();
        let target = modem.clone();
        let cols_c = cols.clone();
        let progress_cb: ProgressCallback = Arc::new(move |modem_id, pct, status| {
            if let Ok(mut pmap) = st_prog.modem_progress.lock() {
                pmap.insert(modem_id.to_string(), (pct, status.to_string()));
            }
            let st_ui = st_prog.clone();
            let _ = slint::invoke_from_event_loop(move || {
                st_ui.refresh_modems_all();
            });
        });

        std::thread::spawn(move || {
            let (_runs, excel_res) = run_batch_and_export(
                vec![target],
                scenario.clone(),
                false,
                0,
                st_bg.baud_rate(),
                st_bg.storage.sounds_dir(),
                st_bg.storage.excel_path(),
                cols_c,
                st_bg.voice.clone(),
                st_bg.db.clone(),
                st_bg.modem_batch_stop.clone(),
                Some(progress_cb),
            );
            let note = match excel_res {
                Ok(p) => format!("Автозапуск «{}» завершён → {}", scenario.name, p.display()),
                Err(e) => format!("Автозапуск «{}»: ошибка Excel {e}", scenario.name),
            };
            let _ = slint::invoke_from_event_loop(move || {
                st_bg.for_each_store(|s| s.set_scenario_last_info(note.clone().into()));
                st_bg.refresh_scenarios_all();
                st_bg.refresh_modems_all();
                st_bg.trigger_webdav_auto_sync();
            });
        });
    }
}
