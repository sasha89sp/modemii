#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod core;
mod platform;

use anyhow::Result;
use slint::ComponentHandle;
use std::sync::Arc;

slint::include_modules!();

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
    let minimize_on_close = settings.minimize_to_tray;
    main_window.window().on_close_requested(move || {
        if minimize_on_close {
            if let Some(w) = weak_win.upgrade() {
                let _ = w.hide();
            }
            slint::CloseRequestResponse::KeepWindowShown
        } else {
            slint::CloseRequestResponse::HideWindow
        }
    });

    main_window.run()?;
    Ok(())
}
