#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod core;
mod platform;

use anyhow::Result;
use chrono::Local;
use slint::ComponentHandle;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

slint::include_modules!();

fn module_title(id: &str) -> &'static str {
    match id {
        "network" => "Модем и сеть",
        "multimodem" => "Мультимодем",
        "sms" => "SMS",
        "ussd" => "USSD",
        "calls" => "Звонки",
        "scenarios" => "Сценарии и Excel",
        "contacts" => "Контакты",
        "terminal" => "AT-терминал",
        "profiler" => "Профилировщик",
        "webdav" => "WebDAV",
        "settings" => "Настройки",
        "builder" => "Конструктор рабочего стола",
        _ => "Модуль",
    }
}

fn main() -> Result<()> {
    let storage = core::storage::PortableStorage::initialize()?;
    let settings = storage.load_or_migrate_settings()?;
    let db = Arc::new(core::db::Database::open_and_migrate(&storage.db_path())?);
    let event_bus = Arc::new(core::events::EventBus::new(256));
    let _manager = Arc::new(core::modem_manager::ModemManager::new(
        event_bus.clone(),
        db.clone(),
    ));

    let main_window = MainWindow::new()?;
    main_window.set_dark_theme(settings.dark_theme);
    main_window.set_app_version(env!("CARGO_PKG_VERSION").into());
    main_window.set_user_data_path(storage.root_dir().display().to_string().into());
    main_window.set_minimize_to_tray(settings.minimize_to_tray);

    // Wire real detachable native windows (↗)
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
                win.set_window_title(
                    format!("Huawei E173 Studio — {}", module_title(&key)).into(),
                );
                let _ = win.show();
                map.insert(key, win);
            }
        });
    }

    // Wire active modem switching from Multi-Modem tab
    {
        let weak = main_window.as_weak();
        main_window.on_select_modem(move |id| {
            let Some(w) = weak.upgrade() else { return };
            match id.as_str() {
                "m2" => {
                    w.set_active_modem_label("Билайн-2 (COM7)".into());
                    w.set_active_operator("Билайн (250-99)".into());
                    w.set_active_net_type("3G UMTS".into());
                    w.set_active_signal(72);
                    w.set_active_dbm(-73);
                    w.set_active_balance("180.50 ₽".into());
                    w.set_active_sim_ready(true);
                }
                "m3" => {
                    w.set_active_modem_label("МегаФон-3 (COM11)".into());
                    w.set_active_operator("Нет сети".into());
                    w.set_active_net_type("—".into());
                    w.set_active_signal(0);
                    w.set_active_dbm(-113);
                    w.set_active_balance("—".into());
                    w.set_active_sim_ready(false);
                }
                _ => {
                    w.set_active_modem_label("МТС-1 (COM3)".into());
                    w.set_active_operator("МТС (250-01)".into());
                    w.set_active_net_type("3G HSPA+".into());
                    w.set_active_signal(84);
                    w.set_active_dbm(-65);
                    w.set_active_balance("450.00 ₽".into());
                    w.set_active_sim_ready(true);
                }
            }
        });
    }

    // Wire AT-Terminal command handler
    {
        let weak = main_window.as_weak();
        main_window.on_send_at(move |cmd| {
            let Some(w) = weak.upgrade() else { return };
            let now = Local::now().format("%H:%M:%S");
            let current = w.get_terminal_log();
            let next = format!("{current}\n[{now}] TX: {cmd}\n[{now}] RX: OK");
            w.set_terminal_log(next.into());
        });
    }

    // Wire USSD command handler
    {
        let weak = main_window.as_weak();
        main_window.on_send_ussd(move |code, dcs| {
            let Some(w) = weak.upgrade() else { return };
            let current = w.get_ussd_log();
            let encoded = if dcs == 72 {
                core::pdu::encode_ucs2_hex(code.as_str())
            } else {
                core::pdu::encode_gsm7_packed(code.as_str())
            };
            let next = format!(
                "{current}\n> AT+CUSD=1,\"{encoded}\",{dcs}\n< +CUSD: 0,\"Запрос {code} выполнен (DCS {dcs})\",{dcs}"
            );
            w.set_ussd_log(next.into());
        });
    }

    // Wire real Win32 process metrics sampling when Profiler is enabled
    {
        let weak = main_window.as_weak();
        main_window.on_toggle_profiler(move |enabled| {
            if !enabled {
                return;
            }
            let Some(w) = weak.upgrade() else { return };
            #[cfg(target_os = "windows")]
            {
                let m = platform::windows::metrics::read_windows_process_metrics();
                w.set_prof_ram_ws(format!("{:.1} МБ", m.working_set_mb).into());
                w.set_prof_ram_priv(format!("Private: {:.1} МБ", m.private_bytes_mb).into());
                w.set_prof_handles(format!("{}", m.handle_count).into());
                w.set_prof_gdi_user(format!("GDI: {} · USER: {}", m.gdi_objects, m.user_objects).into());
            }
        });
    }

    // Windows system tray (Показать / Выход)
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
                std::time::Duration::from_millis(200),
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
