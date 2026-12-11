use super::{module_title, pack_builder_rows, AppRuntime};
use crate::platform::AutostartMode;
use crate::{
    AppStore, BuilderItemData, ExcelColRowData, ModemRowData, SavedUssdRowData,
};
use slint::{ModelRc, SharedString, VecModel};
use std::sync::atomic::Ordering;

impl AppRuntime {
    pub fn sync_settings_to_store(&self, s_ui: &AppStore<'_>) {
        s_ui.set_app_version(env!("CARGO_PKG_VERSION").into());
        s_ui.set_app_build_date(env!("BUILD_DATE").into());
        s_ui.set_user_data_path(self.storage.root_dir().display().to_string().into());
        s_ui.set_storage_warning_banner(self.storage.warning_banner().unwrap_or_default().into());
        s_ui.set_crash_log_notice(
            crate::core::logging::crash_log_notice(&self.storage.crash_log_path())
                .unwrap_or_default()
                .into(),
        );
        s_ui.set_changelog_text(include_str!("../../CHANGELOG.md").into());

        let effective_dark = self.effective_dark_theme();
        let (auto_mode, auto_repair, auto_detail) = crate::platform::inspect_autostart_status();
        let auto_mode_str = match auto_mode {
            AutostartMode::Disabled => "disabled",
            AutostartMode::RegistryRun => "registry",
            AutostartMode::StartupShortcut => "shortcut",
        };
        s_ui.set_autostart_mode(auto_mode_str.into());
        s_ui.set_autostart_needs_repair(auto_repair);
        s_ui.set_autostart_status(auto_detail.into());

        let snap_opt = self.settings.lock().ok().map(|s| s.clone());
        if let Some(s) = snap_opt {
            let ras_plain = self.unprotect_setting_secret(&s.ras_password_obf);
            let webdav_plain = self.unprotect_setting_secret(&s.webdav_pass_obf);
            let has_mp = self
                .master_password
                .lock()
                .ok()
                .and_then(|g| g.clone())
                .map(|p| !p.trim().is_empty())
                .unwrap_or(false);
            let sec_status = if s.secret_mode == "master_password" {
                if has_mp {
                    "Argon2id + ChaCha20Poly1305: разблокировано (портативно между ПК)"
                } else {
                    "Argon2id + ChaCha20Poly1305: введите мастер-пароль для расшифровки"
                }
            } else {
                "Windows DPAPI: ключи привязаны к текущему пользователю Windows"
            };

            s_ui.set_dark_theme(effective_dark);
            s_ui.set_theme_mode(s.theme_mode.clone().into());
            s_ui.set_sidebar_mode(s.sidebar_mode.clone().into());
            s_ui.set_mobile_bottom_bar(s.mobile_bottom_bar);
            s_ui.set_mobile_status_bar_pos(s.mobile_status_bar_pos.clone().into());
            s_ui.set_app_language(s.language.clone().into());
            s_ui.set_log_level(s.log_level.clone().into());
            s_ui.set_secret_mode(s.secret_mode.clone().into());
            s_ui.set_secret_status(sec_status.into());
            s_ui.set_check_updates_enabled(s.check_updates_enabled);
            s_ui.set_github_repo(s.github_repo.clone().into());
            s_ui.set_scheduled_backup_enabled(s.scheduled_backup_enabled);
            s_ui.set_scheduled_backup_interval_hours_text(
                s.scheduled_backup_interval_hours.max(1).to_string().into(),
            );
            s_ui.set_scheduled_backup_upload_webdav(s.scheduled_backup_upload_webdav);
            s_ui.set_settings_revision_text(s.settings_revision.to_string().into());
            let backup_note = if !s.scheduled_backup_enabled && s.last_scheduled_backup_epoch == 0 {
                "Автобэкап отключён".to_string()
            } else if s.last_scheduled_backup_epoch > 0 {
                let ts = chrono::DateTime::from_timestamp(s.last_scheduled_backup_epoch, 0)
                    .map(|dt| dt.with_timezone(&chrono::Local).format("%d.%m %H:%M").to_string())
                    .unwrap_or_else(|| "—".into());
                format!(
                    "{} · посл.: {ts}",
                    if s.scheduled_backup_enabled { "Вкл" } else { "Выкл" }
                )
            } else {
                format!("Автобэкап включён (каждые {} ч)", s.scheduled_backup_interval_hours.max(1))
            };
            s_ui.set_scheduled_backup_status(backup_note.into());
            s_ui.set_minimize_to_tray(s.minimize_to_tray);
            s_ui.set_auto_connect(s.auto_connect);
            s_ui.set_baud_rate_text(s.baud_rate.to_string().into());
            s_ui.set_preferred_port(s.preferred_at_port.clone().into());
            s_ui.set_ras_apn(s.ras_apn.clone().into());
            s_ui.set_ras_dial(s.ras_dial.clone().into());
            s_ui.set_ras_user(s.ras_username.clone().into());
            s_ui.set_ras_pass(ras_plain.into());
            s_ui.set_sms_sound(s.sms_sound_enabled);
            s_ui.set_sms_sound_volume_text(s.sms_sound_volume.to_string().into());
            s_ui.set_sms_sound_file(s.sms_sound_file.clone().into());
            s_ui.set_sms_popup(s.sms_popup_enabled);
            s_ui.set_auto_sync_sms_on_attach(s.auto_sync_sms_on_attach);
            s_ui.set_delete_sms_from_modem(s.delete_sms_from_modem);
            s_ui.set_auto_unlock_sim_pin(s.auto_unlock_sim_pin);
            s_ui.set_sim_pin(self.unprotect_setting_secret(&s.sim_pin_obf).into());
            s_ui.set_call_ringtone(s.call_ringtone_enabled);
            s_ui.set_call_ringtone_volume_text(s.call_ringtone_volume.to_string().into());
            s_ui.set_call_ringtone_file(s.call_ringtone_file.clone().into());
            s_ui.set_poll_active_sec_text(s.poll_active_sec.to_string().into());
            s_ui.set_poll_idle_sec_text(s.poll_idle_sec.to_string().into());
            s_ui.set_poll_tray_sec_text(s.poll_tray_sec.to_string().into());
            s_ui.set_poll_no_sim_sec_text(s.poll_no_sim_sec.to_string().into());
            s_ui.set_selected_mic_device(
                if s.audio_input_device.trim().is_empty() {
                    "По умолчанию".into()
                } else {
                    s.audio_input_device.clone().into()
                },
            );
            s_ui.set_selected_spk_device(
                if s.audio_output_device.trim().is_empty() {
                    "По умолчанию".into()
                } else {
                    s.audio_output_device.clone().into()
                },
            );
            s_ui.set_call_speaker_gain_pct(s.call_speaker_gain_pct.clamp(25, 300) as i32);
            s_ui.set_call_mic_gain_pct(s.call_mic_gain_pct.clamp(25, 250) as i32);
            s_ui.set_profiler_enabled(s.profiler_enabled);
            s_ui.set_webdav_url(s.webdav_url.clone().into());
            s_ui.set_webdav_dir(s.webdav_remote_dir.clone().into());
            s_ui.set_webdav_user(s.webdav_user.clone().into());
            s_ui.set_webdav_pass(webdav_plain.into());
            s_ui.set_webdav_include_db(s.webdav_include_db);
            s_ui.set_webdav_auto_sync(s.webdav_auto_sync);

            let is_configured = !s.webdav_url.trim().is_empty() && !s.webdav_user.trim().is_empty();
            if let Ok(mut wd) = self.webdav_state.lock() {
                if !is_configured {
                    *wd = ("unconfigured".into(), "WebDAV: не настроен".into());
                } else if wd.0 == "unconfigured" {
                    *wd = ("configured".into(), "WebDAV: настроен".into());
                }
                s_ui.set_webdav_state(wd.0.clone().into());
                s_ui.set_webdav_status(wd.1.clone().into());
            }

            let ussd_rows: Vec<SavedUssdRowData> = s
                .saved_ussd
                .iter()
                .map(|u| SavedUssdRowData {
                    name: u.name.clone().into(),
                    code: u.code.clone().into(),
                    dcs: u.dcs as i32,
                    enabled: u.enabled,
                })
                .collect();
            s_ui.set_saved_ussd_model(ModelRc::new(VecModel::from(ussd_rows)));

            let col_rows: Vec<ExcelColRowData> = s
                .excel_columns
                .iter()
                .map(|c| ExcelColRowData {
                    key: c.key.clone().into(),
                    header: c.header.clone().into(),
                    enabled: c.enabled,
                })
                .collect();
            s_ui.set_excel_cols_model(ModelRc::new(VecModel::from(col_rows)));

            let excel_preset_names: Vec<SharedString> =
                s.excel_presets.iter().map(|p| p.name.clone().into()).collect();
            s_ui.set_excel_presets_model(ModelRc::new(VecModel::from(excel_preset_names)));

            let preset_names: Vec<SharedString> =
                s.builder_presets.iter().map(|p| p.name.clone().into()).collect();
            s_ui.set_builder_presets_model(ModelRc::new(VecModel::from(preset_names)));
        }
        s_ui.set_ras_connected(self.ras_connected_state.load(Ordering::Relaxed));
        s_ui.set_call_active(self.call_active_state.load(Ordering::Relaxed));
        if let Ok(t) = self.terminal_log_state.lock() {
            s_ui.set_terminal_log(t.clone().into());
        }
        if let Ok(u) = self.ussd_log_state.lock() {
            s_ui.set_ussd_log(u.clone().into());
        }
        if let Ok(d) = self.sms_diag_state.lock() {
            s_ui.set_sms_diag_cnmi(d.0.clone().into());
            s_ui.set_sms_diag_cpms(d.1.clone().into());
            s_ui.set_sms_diag_cds(d.2.clone().into());
        }
    }

    pub fn sync_builder_to_store(&self, s_ui: &AppStore<'_>) {
        let single_col = self.builder_single_column.load(Ordering::Relaxed);
        s_ui.set_builder_single_column(single_col);
        if let Ok(p) = self.builder_active_preset.lock() {
            s_ui.set_builder_active_preset(p.clone().into());
        }
        if let Ok(items) = self.builder_items.lock() {
            let map_item = |it: &crate::core::storage::BuilderModuleConfig| BuilderItemData {
                id: it.id.clone().into(),
                title: module_title(&it.id).into(),
                enabled: it.enabled,
                span: it.span as i32,
                x: it.x,
                y: it.y,
                width: it.width.max(320),
                height: it.height.max(240),
                minimized: it.minimized,
                z_order: it.z_order,
            };
            let rows: Vec<BuilderItemData> = items.iter().map(map_item).collect();
            let mut windows: Vec<BuilderItemData> =
                items.iter().filter(|it| it.enabled).map(map_item).collect();
            windows.sort_by_key(|w| w.z_order);
            let canvas_h = windows
                .iter()
                .map(|w| w.y + if w.minimized { 44 } else { w.height })
                .max()
                .unwrap_or(600)
                .saturating_add(48)
                .clamp(560, 4000);

            s_ui.set_builder_items_model(ModelRc::new(VecModel::from(rows)));
            s_ui.set_builder_windows_model(ModelRc::new(VecModel::from(windows)));
            s_ui.set_builder_canvas_height(canvas_h);
            let packed = pack_builder_rows(&items, single_col);
            s_ui.set_builder_rows_model(ModelRc::new(VecModel::from(packed)));
        }
    }

    pub fn sync_modems_to_store(&self, s_ui: &AppStore<'_>) {
        let list = self.modems.lock().map(|g| g.clone()).unwrap_or_default();
        let selected = self
            .selected_modem_ids
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default();
        let progress_map = self
            .modem_progress
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default();

        s_ui.set_connected_modem_count(list.len() as i32);

        let rows: Vec<ModemRowData> = list
            .iter()
            .map(|m| {
                let (pct, live_status) = progress_map
                    .get(&m.modem_id)
                    .cloned()
                    .unwrap_or_else(|| {
                        (
                            0,
                            if m.sim_ready {
                                "Готов".into()
                            } else {
                                "Нет SIM (опрос 60с)".into()
                            },
                        )
                    });
                ModemRowData {
                    id: m.modem_id.clone().into(),
                    label: m.label.clone().into(),
                    ports: format!(
                        "{}{}",
                        m.port_at,
                        m.port_audio
                            .as_deref()
                            .map(|p| format!(" / {p}"))
                            .unwrap_or_default()
                    )
                    .into(),
                    operator: m.operator_name.clone().into(),
                    net_type: m.network_type.clone().into(),
                    signal: m.signal_percent as i32,
                    balance: m.balance.clone().unwrap_or_else(|| "—".into()).into(),
                    own_number: if m.own_number.is_empty() { "—".into() } else { m.own_number.clone().into() },
                    sim_ok: m.sim_ready,
                    status: live_status.into(),
                    progress: pct as i32,
                    selected: selected.contains(&m.modem_id),
                }
            })
            .collect();
        s_ui.set_modems_model(ModelRc::new(VecModel::from(rows)));

        if let Some(m) = self.active_modem() {
            s_ui.set_active_modem_id(m.modem_id.clone().into());
            s_ui.set_active_modem_label(m.label.clone().into());
            s_ui.set_active_operator(m.operator_name.clone().into());
            s_ui.set_active_net_type(m.network_type.clone().into());
            s_ui.set_active_signal(m.signal_percent as i32);
            s_ui.set_active_dbm(m.signal_dbm as i32);
            s_ui.set_active_balance(m.balance.clone().unwrap_or_else(|| "—".into()).into());
            s_ui.set_active_own_number(
                if m.own_number.is_empty() { "—".into() } else { m.own_number.clone().into() },
            );
            s_ui.set_active_sim_ready(m.sim_ready);
            s_ui.set_active_imei(m.imei.clone().into());
            s_ui.set_active_imsi(m.imsi.clone().into());
            s_ui.set_active_firmware(m.firmware.clone().into());
            s_ui.set_active_cardlock(
                if m.cardlock.is_empty() { "—".into() } else { m.cardlock.clone().into() },
            );
            s_ui.set_active_cvoice_status(
                if m.cvoice_status.is_empty() { "—".into() } else { m.cvoice_status.clone().into() },
            );
            s_ui.set_active_ports_summary(
                format!(
                    "PC UI: {} · Voice: {} · RAS: {}",
                    m.port_at,
                    m.port_audio.as_deref().unwrap_or("—"),
                    m.port_ras.as_deref().unwrap_or("—")
                )
                .into(),
            );
        } else {
            s_ui.set_active_modem_id("".into());
            s_ui.set_active_modem_label("USB-модем не найден".into());
            s_ui.set_active_operator("Подключите Huawei E173".into());
            s_ui.set_active_net_type("—".into());
            s_ui.set_active_signal(0);
            s_ui.set_active_dbm(-113);
            s_ui.set_active_own_number("—".into());
            s_ui.set_active_sim_ready(false);
            s_ui.set_active_cardlock("—".into());
            s_ui.set_active_cvoice_status("—".into());
            s_ui.set_active_ports_summary("COM-порты не обнаружены".into());
        }
    }

    pub fn sync_store(&self, s_ui: &AppStore<'_>) {
        self.sync_settings_to_store(s_ui);
        self.sync_builder_to_store(s_ui);
        self.sync_modems_to_store(s_ui);
        self.sync_sms_to_store(s_ui);
        self.sync_calls_and_wavs_to_store(s_ui);
        self.sync_scenarios_to_store(s_ui);
        self.sync_contacts_to_store(s_ui);
        let filter = self
            .debug_filter_state
            .lock()
            .map(|g| g.clone())
            .unwrap_or_else(|_| "ALL".into());
        self.sync_syslog_to_store(s_ui, &filter);
    }

    pub fn sync_all_stores(&self) {
        self.for_each_store(|s| self.sync_store(&s));
    }

    pub fn apply_settings_all(&self) {
        self.for_each_store(|s| self.sync_settings_to_store(&s));
    }

    pub fn refresh_builder_all(&self) {
        self.for_each_store(|s| self.sync_builder_to_store(&s));
    }

    pub fn refresh_modems_all(&self) {
        self.for_each_store(|s| self.sync_modems_to_store(&s));
    }

    pub fn refresh_sms_all(&self) {
        self.for_each_store(|s| self.sync_sms_to_store(&s));
    }

    pub fn refresh_calls_and_wavs_all(&self) {
        self.for_each_store(|s| self.sync_calls_and_wavs_to_store(&s));
    }

    pub fn refresh_scenarios_all(&self) {
        self.for_each_store(|s| self.sync_scenarios_to_store(&s));
    }

    pub fn refresh_contacts_all(&self) {
        self.for_each_store(|s| self.sync_contacts_to_store(&s));
    }

    pub fn refresh_syslog_all(&self, level: &str) {
        self.for_each_store(|s| self.sync_syslog_to_store(&s, level));
    }

    pub fn refresh_debug_all(&self) {
        let filter = self
            .debug_filter_state
            .lock()
            .map(|g| g.clone())
            .unwrap_or_else(|_| "ALL".into());
        self.refresh_syslog_all(&filter);
    }
}
