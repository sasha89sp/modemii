pub mod activity;
pub mod automation_outbox;
pub mod com_guard;
pub mod commands;
pub mod core_bridge;
pub mod diagnostics;
pub mod dto;
pub mod popups;
pub mod sms_forwarder;
pub mod sound;
pub mod state;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub mod tray;
#[cfg(any(target_os = "android", target_os = "ios"))]
pub mod tray {
    pub fn update_tray_summary<R: tauri::Runtime>(_app: &tauri::AppHandle<R>) {}
}
pub mod updater;
pub mod worker;

use huawei_e173_studio::core::storage::PortableStorage;
use state::{resolve_portable_data_dir, AppState};
#[cfg(target_os = "windows")]
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use tauri::Manager;

#[cfg(target_os = "windows")]
static SHOW_APP_HANDLE: std::sync::OnceLock<tauri::AppHandle> = std::sync::OnceLock::new();

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let custom_dir = resolve_portable_data_dir();

    #[cfg(target_os = "windows")]
    let _single_instance_guard = {
        use huawei_e173_studio::platform::windows::single_instance::{
            acquire_single_instance, SingleInstanceOutcome,
        };
        let pre_storage = PortableStorage::initialize_with_dir(custom_dir.clone())
            .or_else(|_| PortableStorage::initialize_with_dir(Some(PathBuf::from("UserData"))));
        if let Ok(st_pre) = pre_storage {
            #[cfg(target_os = "windows")]
            {
                if !st_pre.is_read_only() && std::env::var_os("WEBVIEW2_USER_DATA_FOLDER").is_none() {
                    let wv2_dir = st_pre.root_dir().join("WebView2");
                    if std::fs::create_dir_all(&wv2_dir).is_ok() {
                        std::env::set_var("WEBVIEW2_USER_DATA_FOLDER", &wv2_dir);
                    }
                }
                if std::env::var_os("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS").is_none() {
                    let low_gpu_pref = std::fs::read_to_string(st_pre.settings_path())
                        .ok()
                        .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
                        .and_then(|v| v.get("low_gpu_memory_mode").and_then(|b| b.as_bool()))
                        .unwrap_or(false);
                    let low_gpu = std::env::args().any(|a| a == "--low-gpu" || a == "--low-memory")
                        || low_gpu_pref;
                    let mut args = String::from("--disable-background-networking --disable-features=Translate,OptimizationHints,MediaRouter --renderer-process-limit=1");
                    if low_gpu {
                        args.push_str(" --disable-gpu --disable-gpu-compositing");
                    }
                    std::env::set_var("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS", args);
                }
            }
            let waiting_restart = std::env::args().any(|a| a == "--wait-pid");
            if waiting_restart {
                // Allow the exiting process to finish closing SQLite & releasing Mutex without a spurious SHOW.
                std::thread::sleep(std::time::Duration::from_millis(650));
            }
            let max_attempts = if waiting_restart { 20 } else { 1 };
            let mut acquired = None;
            for attempt in 0..max_attempts {
                match acquire_single_instance(st_pre.root_dir(), st_pre.is_read_only(), || {
                    if let Some(app) = SHOW_APP_HANDLE.get() {
                        tray::show_main_window(app);
                    }
                }) {
                    SingleInstanceOutcome::SecondaryNotified => {
                        if attempt + 1 < max_attempts {
                            std::thread::sleep(std::time::Duration::from_millis(300));
                            continue;
                        }
                        return;
                    }
                    SingleInstanceOutcome::Primary(guard) => {
                        acquired = Some(guard);
                        break;
                    }
                }
            }
            acquired
        } else {
            None
        }
    };
    #[cfg(not(target_os = "windows"))]
    let _ = PortableStorage::initialize_with_dir(custom_dir.clone());

    let app_state = AppState::new(custom_dir);
    let (started_minimized, initial_geo) = app_state
        .inner
        .lock()
        .map(|g| {
            updater::apply::cleanup_after_update(g.storage.root_dir());
            let geo = if g.settings.remember_window_state {
                g.settings.main_window_geo.clone()
            } else {
                None
            };
            (g.started_minimized, geo)
        })
        .unwrap_or((false, None));

    let builder = tauri::Builder::default()
        .manage(app_state)
        .setup(move |app| {
            #[cfg(target_os = "windows")]
            {
                let _ = SHOW_APP_HANDLE.set(app.handle().clone());
            }

            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            if let Some(win) = app.get_webview_window("main") {
                if let Some(ref geo) = initial_geo {
                    let w = geo.width.max(360);
                    let h = geo.height.max(540);
                    let _ = win.set_size(tauri::PhysicalSize::new(w, h));
                    if let (Some(x), Some(y)) = (geo.x, geo.y) {
                        let visible_on_monitor = win
                            .available_monitors()
                            .ok()
                            .map(|mons| {
                                mons.iter().any(|m| {
                                    let p = m.position();
                                    let sz = m.size();
                                    x + 80 >= p.x
                                        && x < p.x + sz.width as i32 - 40
                                        && y + 40 >= p.y
                                        && y < p.y + sz.height as i32 - 40
                                })
                            })
                            .unwrap_or(false);
                        if visible_on_monitor {
                            let _ = win.set_position(tauri::PhysicalPosition::new(x, y));
                        }
                    }
                    // Maximize is applied right when showing (`window_mark_ready` / `show_main_window`)
                    // because ShowWindow(SW_MAXIMIZE) reveals a `visible: false` Win32 window prematurely.
                }
            }

            if started_minimized {
                if let Some(win) = app.get_webview_window("main") {
                    let _ = win.hide();
                }
                let trimmed = huawei_e173_studio::platform::trim_process_working_set();
                if let Some(st) = app.try_state::<AppState>() {
                    if let Ok(mut g) = st.inner.lock() {
                        g.activity.record(
                            "INFO",
                            "Boot",
                            "",
                            "",
                            &format!(
                                "Тихий старт в системный трей (--minimized): окно не показывалось, Working Set сброшен ({trimmed} процессов: Rust + WebView2)"
                            ),
                            None,
                            Some("BOOT_MINIMIZED".into()),
                        );
                    }
                }
            } else {
                #[cfg(not(any(target_os = "android", target_os = "ios")))]
                {
                    let fallback_app = app.handle().clone();
                    std::thread::spawn(move || {
                        std::thread::sleep(std::time::Duration::from_millis(3200));
                        let Some(st) = fallback_app.try_state::<AppState>() else {
                            return;
                        };
                        if st.minimized_to_tray.load(Ordering::Relaxed) {
                            return;
                        }
                        if !st.main_window_shown.swap(true, Ordering::SeqCst) {
                            let should_max = st
                                .inner
                                .lock()
                                .map(|g| {
                                    g.settings.remember_window_state
                                        && g.settings
                                            .main_window_geo
                                            .as_ref()
                                            .map(|geo| geo.maximized)
                                            .unwrap_or(false)
                                })
                                .unwrap_or(false);
                            if let Some(win) = fallback_app.get_webview_window("main") {
                                if should_max {
                                    let _ = win.maximize();
                                }
                                let _ = win.show();
                                let _ = win.set_focus();
                            }
                            if let Ok(mut g) = st.inner.lock() {
                                g.activity.record(
                                    "WARN",
                                    "Boot",
                                    "",
                                    "",
                                    "Сработал резервный таймаут показа окна (3200мс): UI не вызвал window_mark_ready",
                                    Some(3200),
                                    Some("BOOT_SHOW_FALLBACK".into()),
                                );
                            }
                        }
                    });
                }
            }

            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            {
                match tray::init_tray(app.handle()) {
                    Ok(tray_handle) => {
                        app.manage(tray_handle);
                        tray::update_tray_summary(app.handle());
                    }
                    Err(err) => {
                        if let Some(st) = app.try_state::<AppState>() {
                            if let Ok(mut g) = st.inner.lock() {
                                g.activity.record(
                                    "WARN",
                                    "Tray",
                                    "",
                                    "",
                                    &format!("Не удалось создать иконку в трее: {err}"),
                                    None,
                                    Some("TRAY_INIT_ERR".into()),
                                );
                            }
                        }
                    }
                }
            }

            sms_forwarder::init_worker(app.handle().clone());
            worker::spawn_background_worker(app.handle().clone());
            Ok(())
        })
        .on_window_event(|#[allow(unused_variables)] window, event| {
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            if window.label() == "main" {
                let app_handle = window.app_handle();
                match event {
                    tauri::WindowEvent::Resized(new_size) => {
                        if let Some(st) = app_handle.try_state::<AppState>() {
                            let in_tray = st.minimized_to_tray.load(Ordering::Relaxed);
                            if !in_tray {
                                let is_min = window.is_minimized().unwrap_or(false);
                                if is_min {
                                    let trim_enabled = st
                                        .inner
                                        .lock()
                                        .map(|g| g.settings.trim_memory_on_minimize)
                                        .unwrap_or(true);
                                    if trim_enabled {
                                        let seq = st.minimize_trim_seq.fetch_add(1, Ordering::SeqCst) + 1;
                                        let app_cloned = app_handle.clone();
                                        let win_cloned = window.clone();
                                        std::thread::spawn(move || {
                                            std::thread::sleep(std::time::Duration::from_millis(1500));
                                            let Some(st_bg) = app_cloned.try_state::<AppState>() else {
                                                return;
                                            };
                                            if st_bg.minimize_trim_seq.load(Ordering::SeqCst) == seq {
                                                let still_min = win_cloned.is_minimized().unwrap_or(false)
                                                    || st_bg.minimized_to_tray.load(Ordering::Relaxed);
                                                if still_min {
                                                    let trimmed = huawei_e173_studio::platform::trim_process_working_set();
                                                    if let Ok(mut g) = st_bg.inner.lock() {
                                                        g.activity.record(
                                                            "DIAG",
                                                            "Memory",
                                                            "",
                                                            "",
                                                            &format!(
                                                                "MEM_TRIM: окно свёрнуто в панель задач, память сжата ({trimmed} процессов: Rust + WebView2)"
                                                            ),
                                                            None,
                                                            Some("MEM_TRIM".into()),
                                                        );
                                                    }
                                                }
                                            }
                                        });
                                    }
                                } else {
                                    st.minimize_trim_seq.fetch_add(1, Ordering::SeqCst);
                                    let maximized = window.is_maximized().unwrap_or(false);
                                    // Never block the Windows WM_SIZE UI thread on `inner.lock()`.
                                    if let Ok(mut g) = st.inner.try_lock() {
                                        if g.settings.remember_window_state {
                                            let mut geo = g.settings.main_window_geo.clone().unwrap_or(
                                                huawei_e173_studio::core::storage::WindowGeometry {
                                                    width: 1280,
                                                    height: 820,
                                                    x: None,
                                                    y: None,
                                                    maximized: false,
                                                },
                                            );
                                            geo.maximized = maximized;
                                            if !maximized && new_size.width >= 360 && new_size.height >= 540 {
                                                geo.width = new_size.width;
                                                geo.height = new_size.height;
                                            }
                                            g.settings.main_window_geo = Some(geo);
                                        }
                                    }
                                }
                            }
                        }
                    }
                    tauri::WindowEvent::Moved(new_pos) => {
                        if let Some(st) = app_handle.try_state::<AppState>() {
                            let in_tray = st.minimized_to_tray.load(Ordering::Relaxed);
                            if !in_tray {
                                let is_min = window.is_minimized().unwrap_or(false);
                                let maximized = window.is_maximized().unwrap_or(false);
                                if !is_min && !maximized {
                                    // Never block the Windows WM_MOVE UI thread on `inner.lock()`.
                                    if let Ok(mut g) = st.inner.try_lock() {
                                        if g.settings.remember_window_state {
                                            let mut geo = g.settings.main_window_geo.clone().unwrap_or(
                                                huawei_e173_studio::core::storage::WindowGeometry {
                                                    width: 1280,
                                                    height: 820,
                                                    x: None,
                                                    y: None,
                                                    maximized: false,
                                                },
                                            );
                                            geo.x = Some(new_pos.x);
                                            geo.y = Some(new_pos.y);
                                            g.settings.main_window_geo = Some(geo);
                                        }
                                    }
                                }
                            }
                        }
                    }
                    tauri::WindowEvent::CloseRequested { api, .. } => {
                        if let Some(st) = app_handle.try_state::<AppState>() {
                            let (hide_to_tray, trim_mem) = st
                                .inner
                                .lock()
                                .map(|g| {
                                    let _ = state::save_settings_checked(&g.storage, &g.settings);
                                    (g.settings.minimize_to_tray, g.settings.trim_memory_on_minimize)
                                })
                                .unwrap_or((true, true));
                            if hide_to_tray {
                                api.prevent_close();
                                let _ = window.hide();
                                st.minimized_to_tray.store(true, Ordering::Relaxed);
                                st.minimize_trim_seq.fetch_add(1, Ordering::SeqCst);
                                let trimmed = if trim_mem {
                                    huawei_e173_studio::platform::trim_process_working_set()
                                } else {
                                    0
                                };
                                if let Ok(mut g) = st.inner.lock() {
                                    let trim_note = if trim_mem {
                                        format!(", Working Set сброшен ({trimmed} процессов: Rust + WebView2)")
                                    } else {
                                        String::new()
                                    };
                                    g.activity.record(
                                        "INFO",
                                        "Tray",
                                        "",
                                        "",
                                        &format!("Окно свернуто в системный трей по нажатию [X]{trim_note}"),
                                        None,
                                        Some("TRAY_HIDE".into()),
                                    );
                                }
                                tray::update_tray_summary(app_handle);
                            }
                        }
                    }
                    _ => {}
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::modem::app_bootstrap,
            commands::modem::modem_scan_ports,
            commands::modem::modem_set_active,
            commands::modem::modem_set_net_mode,
            commands::modem::modem_set_usb_comp,
            commands::modem::modem_send_nck,
            commands::modem::modem_unlock_sim,
            commands::modem::modem_power_action,
            commands::modem::modem_toggle_ras,
            commands::modem::multimodem_rename,
            commands::modem::multimodem_run_batch,
            commands::sms_ussd::sms_check_sim,
            commands::sms_ussd::sms_sync_all,
            commands::sms_ussd::sms_send,
            commands::sms_ussd::sms_mark_read,
            commands::sms_ussd::sms_move_trash,
            commands::sms_ussd::sms_save_draft,
            commands::sms_ussd::sms_delete_selected,
            commands::sms_ussd::sms_clear_sim,
            commands::sms_ussd::ussd_send,
            commands::sms_ussd::ussd_save_preset,
            commands::sms_ussd::ussd_toggle_preset,
            commands::sms_ussd::ussd_delete_preset,
            commands::sms_ussd::ussd_clear_history,
            commands::calls::call_dial,
            commands::calls::call_answer,
            commands::calls::call_hangup,
            commands::calls::call_poll_state,
            commands::calls::call_dtmf,
            commands::calls::call_check_cvoice,
            commands::calls::call_set_cvoice_zero,
            commands::calls::call_list_audio_devices,
            commands::calls::call_set_audio_device,
            commands::calls::call_wav_list,
            commands::calls::call_wav_import,
            commands::calls::call_wav_record,
            commands::calls::call_wav_record_start,
            commands::calls::call_wav_record_stop,
            commands::calls::call_wav_play,
            commands::calls::call_wav_inject,
            commands::calls::call_run_voice_preset,
            commands::calls::call_wav_delete,
            commands::calls::call_delete,
            commands::calls::call_clear_all,
            commands::scenarios_excel::scenario_select,
            commands::scenarios_excel::scenario_create,
            commands::scenarios_excel::scenario_duplicate,
            commands::scenarios_excel::scenario_move,
            commands::scenarios_excel::scenario_delete,
            commands::scenarios_excel::scenario_stop,
            commands::scenarios_excel::scenario_save_header,
            commands::scenarios_excel::scenario_save_steps,
            commands::scenarios_excel::scenario_run,
            commands::scenarios_excel::excel_save_columns,
            commands::scenarios_excel::excel_rebuild,
            commands::contacts_at::contacts_add,
            commands::contacts_at::contacts_update,
            commands::contacts_at::contacts_delete,
            commands::contacts_at::at_send_command,
            commands::contacts_at::at_clear_history,
            commands::debug_webdav::activity_record,
            commands::debug_webdav::activity_query,
            commands::debug_webdav::activity_clear_session,
            commands::debug_webdav::debug_get_telemetry,
            commands::debug_webdav::debug_run_full_diag,
            commands::debug_webdav::debug_capture_screenshot,
            commands::debug_webdav::debug_mark_f8,
            commands::debug_webdav::debug_build_session_report,
            commands::debug_webdav::debug_export_unified_bundle,
            commands::debug_webdav::webdav_save_config,
            commands::debug_webdav::webdav_action,
            commands::settings_backup::settings_save,
            commands::settings_backup::settings_repair_autostart,
            commands::settings_backup::settings_set_master_password,
            commands::settings_backup::settings_save_pin,
            commands::settings_backup::backup_create_now,
            commands::settings_backup::updater_check_releases,
            commands::settings_backup::constructor_save_state,
            commands::settings_backup::task_presets_save,
            commands::settings_backup::app_restart,
            commands::settings_backup::popup_push,
            commands::settings_backup::popup_dismiss,
            commands::settings_backup::popup_get_all,
            commands::settings_backup::popup_get_theme,
            commands::settings_backup::popup_resize,
            commands::settings_backup::popup_action,
            commands::settings_backup::test_alert_sound,
            commands::settings_backup::window_save_active_tab,
            commands::settings_backup::window_mark_ready,
            commands::settings_backup::clipboard_copy_text,
            commands::backups_secrets::settings_migrate_secrets_to_argon2,
            commands::backups_secrets::backup_list,
            commands::backups_secrets::backup_restore,
            commands::automation::automation_get_config,
            commands::automation::automation_save_config,
            commands::automation::automation_test_send,
            commands::automation::automation_detect_telegram_chat_id,
            commands::automation::scheduler_save_config,
            commands::automation::sms_forward_get_config,
            commands::automation::sms_forward_save_config,
            commands::automation::sms_forward_test,
            commands::updater::check_app_update,
            commands::updater::download_and_install_app_update,
            commands::updater::open_updates_folder,
            commands::updater::get_about_bundle,
        ]);

    let app = match builder.build(tauri::generate_context!()) {
        Ok(a) => a,
        Err(err) => {
            eprintln!("Failed to build Huawei E173 Studio (Tauri v2): {err}");
            return;
        }
    };

    app.run(|handle, event| {
        if matches!(event, tauri::RunEvent::Exit) {
            if let Some(st) = handle.try_state::<AppState>() {
                st.checkpoint_on_exit();
            }
        }
    });
}
