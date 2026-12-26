pub mod activity;
pub mod commands;
pub mod core_bridge;
pub mod dto;
pub mod state;
pub mod updater;

use state::{resolve_portable_data_dir, AppState};
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let data_dir = resolve_portable_data_dir();
    let app_state = AppState::new(data_dir);
    if let Ok(g) = app_state.inner.lock() {
        updater::apply::cleanup_after_update(g.storage.root_dir());
    }

    let builder = tauri::Builder::default()
        .manage(app_state)
        .invoke_handler(tauri::generate_handler![
            commands::modem::app_bootstrap,
            commands::modem::modem_scan_ports,
            commands::modem::modem_set_active,
            commands::modem::modem_set_net_mode,
            commands::modem::modem_set_usb_comp,
            commands::modem::modem_send_nck,
            commands::modem::modem_power_action,
            commands::modem::modem_toggle_ras,
            commands::modem::multimodem_rename,
            commands::modem::multimodem_run_batch,
            commands::sms_ussd::sms_check_sim,
            commands::sms_ussd::sms_sync_all,
            commands::sms_ussd::sms_send,
            commands::sms_ussd::sms_mark_read,
            commands::sms_ussd::sms_move_trash,
            commands::sms_ussd::sms_delete_selected,
            commands::sms_ussd::sms_clear_sim,
            commands::sms_ussd::ussd_send,
            commands::sms_ussd::ussd_save_preset,
            commands::sms_ussd::ussd_delete_preset,
            commands::calls::call_dial,
            commands::calls::call_hangup,
            commands::calls::call_dtmf,
            commands::calls::call_check_cvoice,
            commands::calls::call_wav_record,
            commands::calls::call_wav_delete,
            commands::scenarios_excel::scenario_save_header,
            commands::scenarios_excel::scenario_save_steps,
            commands::scenarios_excel::scenario_run,
            commands::scenarios_excel::excel_save_columns,
            commands::scenarios_excel::excel_rebuild,
            commands::contacts_at::contacts_add,
            commands::contacts_at::contacts_delete,
            commands::contacts_at::at_send_command,
            commands::debug_webdav::activity_record,
            commands::debug_webdav::activity_query,
            commands::debug_webdav::activity_clear_session,
            commands::debug_webdav::debug_run_full_diag,
            commands::debug_webdav::debug_capture_screenshot,
            commands::debug_webdav::debug_export_unified_bundle,
            commands::debug_webdav::webdav_save_config,
            commands::debug_webdav::webdav_action,
            commands::settings_backup::settings_save,
            commands::settings_backup::settings_save_pin,
            commands::settings_backup::backup_create_now,
            commands::settings_backup::updater_check_releases,
            commands::settings_backup::constructor_save_state,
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
