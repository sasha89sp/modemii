use super::{module_title, pack_builder_rows, AppRuntime};
use crate::core::scenario_runner::describe_step;
use crate::core::scenarios::ErrorPolicy;
use crate::core::voice_service::VoiceService;
use crate::platform::AutostartMode;
use crate::{
    AppStore, BuilderItemData, CallRowData, ContactRowData, ExcelColRowData, ModemRowData,
    SavedUssdRowData, ScenarioListItemData, ScenarioRunRowData, ScenarioStepRowData, SmsRowData,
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
            s_ui.set_app_language(s.language.clone().into());
            s_ui.set_log_level(s.log_level.clone().into());
            s_ui.set_secret_mode(s.secret_mode.clone().into());
            s_ui.set_secret_status(sec_status.into());
            s_ui.set_check_updates_enabled(s.check_updates_enabled);
            s_ui.set_github_repo(s.github_repo.clone().into());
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
            s_ui.set_delete_sms_from_modem(s.delete_sms_from_modem);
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
            s_ui.set_profiler_enabled(s.profiler_enabled);
            s_ui.set_webdav_url(s.webdav_url.clone().into());
            s_ui.set_webdav_dir(s.webdav_remote_dir.clone().into());
            s_ui.set_webdav_user(s.webdav_user.clone().into());
            s_ui.set_webdav_pass(webdav_plain.into());
            s_ui.set_webdav_include_db(s.webdav_include_db);
            s_ui.set_webdav_auto_sync(s.webdav_auto_sync);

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
        if let Ok(p) = self.builder_active_preset.lock() {
            s_ui.set_builder_active_preset(p.clone().into());
        }
        if let Ok(items) = self.builder_items.lock() {
            let rows: Vec<BuilderItemData> = items
                .iter()
                .map(|it| BuilderItemData {
                    id: it.id.clone().into(),
                    title: module_title(&it.id).into(),
                    enabled: it.enabled,
                    span: it.span as i32,
                })
                .collect();
            s_ui.set_builder_items_model(ModelRc::new(VecModel::from(rows)));
            let packed = pack_builder_rows(&items);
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
            s_ui.set_active_sim_ready(false);
            s_ui.set_active_cardlock("—".into());
            s_ui.set_active_cvoice_status("—".into());
            s_ui.set_active_ports_summary("COM-порты не обнаружены".into());
        }
    }

    pub fn filtered_sms_rows(&self) -> Vec<crate::core::db::SmsRecord> {
        let folder = self
            .sms_folder_state
            .lock()
            .map(|g| g.clone())
            .unwrap_or_else(|_| "inbox".into());
        let query = self
            .sms_search_state
            .lock()
            .map(|g| g.trim().to_lowercase())
            .unwrap_or_default();
        let list = self.db.list_sms(&folder).unwrap_or_default();
        if query.is_empty() {
            list
        } else {
            list.into_iter()
                .filter(|r| {
                    let contact = self
                        .db
                        .lookup_contact_name(&r.sender)
                        .unwrap_or_default()
                        .to_lowercase();
                    r.sender.to_lowercase().contains(&query)
                        || contact.contains(&query)
                        || r.body.to_lowercase().contains(&query)
                })
                .collect()
        }
    }

    pub fn sync_sms_to_store(&self, s_ui: &AppStore<'_>) {
        let folder = self
            .sms_folder_state
            .lock()
            .map(|g| g.clone())
            .unwrap_or_else(|_| "inbox".into());
        let query = self
            .sms_search_state
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default();
        let selected = self
            .selected_sms_ids
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default();

        s_ui.set_sms_folder(folder.into());
        s_ui.set_sms_search(query.into());
        s_ui.set_sms_cmti_count(self.sms_cmti_count.load(Ordering::Relaxed) as i32);
        s_ui.set_sms_tombstone_count(self.db.tombstone_count() as i32);
        s_ui.set_unread_sms_count(self.db.unread_sms_count() as i32);

        let rows: Vec<SmsRowData> = self
            .filtered_sms_rows()
            .into_iter()
            .map(|r| {
                let display_sender = match self.db.lookup_contact_name(&r.sender) {
                    Some(name) if !name.trim().is_empty() => format!("{name} ({})", r.sender),
                    _ => r.sender,
                };
                SmsRowData {
                    id: r.id as i32,
                    sender: display_sender.into(),
                    body: r.body.into(),
                    timestamp: r.timestamp.into(),
                    unread: r.unread,
                    pdu_hash: r.pdu_hash.into(),
                    selected: selected.contains(&r.id),
                }
            })
            .collect();
        s_ui.set_sms_model(ModelRc::new(VecModel::from(rows)));
    }

    pub fn sync_calls_and_wavs_to_store(&self, s_ui: &AppStore<'_>) {
        let calls = self.db.list_calls().unwrap_or_default();
        let rows: Vec<CallRowData> = calls
            .into_iter()
            .map(|c| CallRowData {
                number: c.number.into(),
                contact_name: c.contact_name.into(),
                direction: c.direction.into(),
                duration_text: format!("{:02}:{:02}", c.duration_sec / 60, c.duration_sec % 60)
                    .into(),
                timestamp: c.timestamp.into(),
            })
            .collect();
        s_ui.set_calls_model(ModelRc::new(VecModel::from(rows)));

        let wavs: Vec<SharedString> = VoiceService::list_wav_files(&self.storage.sounds_dir())
            .into_iter()
            .map(Into::into)
            .collect();
        s_ui.set_wav_files_model(ModelRc::new(VecModel::from(wavs)));
    }

    pub fn sync_scenarios_to_store(&self, s_ui: &AppStore<'_>) {
        let scenarios = self
            .settings
            .lock()
            .map(|s| s.scenarios.clone())
            .unwrap_or_default();

        let idx = {
            let mut cur = self.active_scenario_idx.lock().unwrap();
            if scenarios.is_empty() {
                *cur = 0;
            } else if *cur >= scenarios.len() {
                *cur = scenarios.len() - 1;
            }
            *cur
        };

        let list_rows: Vec<ScenarioListItemData> = scenarios
            .iter()
            .map(|sc| ScenarioListItemData {
                id: sc.id.clone().into(),
                name: sc.name.clone().into(),
                operator_filter: sc.operator_filter.clone().unwrap_or_default().into(),
                auto_run: sc.auto_run_on_register,
                step_count: sc.steps.len() as i32,
            })
            .collect();
        s_ui.set_scenarios_list_model(ModelRc::new(VecModel::from(list_rows)));
        s_ui.set_active_scenario_idx(idx as i32);

        if let Some(sc) = scenarios.get(idx) {
            s_ui.set_edit_scenario_name(sc.name.clone().into());
            s_ui.set_edit_scenario_op(sc.operator_filter.clone().unwrap_or_default().into());
            s_ui.set_edit_scenario_autorun(sc.auto_run_on_register);
            s_ui.set_edit_scenario_continue_err(matches!(
                sc.error_policy,
                ErrorPolicy::ContinueAndLog
            ));
            let step_rows: Vec<ScenarioStepRowData> = sc
                .steps
                .iter()
                .enumerate()
                .map(|(i, step)| ScenarioStepRowData {
                    index: i as i32,
                    summary: describe_step(step).into(),
                })
                .collect();
            s_ui.set_scenario_steps_model(ModelRc::new(VecModel::from(step_rows)));
        } else {
            s_ui.set_scenario_steps_model(ModelRc::new(VecModel::from(
                Vec::<ScenarioStepRowData>::new(),
            )));
        }

        let runs = self.db.list_scenario_runs().unwrap_or_default();
        let run_rows: Vec<ScenarioRunRowData> = runs
            .into_iter()
            .map(|r| ScenarioRunRowData {
                timestamp: r.timestamp.into(),
                modem_label: r.modem_label.into(),
                own_number: r.own_number.into(),
                balance_start: format!("{:.2} ₽", r.balance_start).into(),
                balance_end: format!("{:.2} ₽", r.balance_end).into(),
                status_text: if r.balance_matched {
                    "СОВПАЛ".into()
                } else {
                    format!("НЕ СОВПАЛ ({:+.2} ₽)", r.balance_diff).into()
                },
                matched: r.balance_matched,
            })
            .collect();
        s_ui.set_scenario_runs_model(ModelRc::new(VecModel::from(run_rows)));
    }

    pub fn sync_contacts_to_store(&self, s_ui: &AppStore<'_>) {
        let query = self
            .contacts_search_state
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default();
        let q_lower = query.trim().to_lowercase();
        s_ui.set_contacts_search(query.into());

        let contacts = self.db.list_contacts().unwrap_or_default();
        let rows: Vec<ContactRowData> = contacts
            .into_iter()
            .filter(|c| {
                q_lower.is_empty()
                    || c.name.to_lowercase().contains(&q_lower)
                    || c.number.to_lowercase().contains(&q_lower)
            })
            .map(|c| ContactRowData {
                id: c.id as i32,
                name: c.name.into(),
                number: c.number.into(),
                storage: c.storage.into(),
                sim_index: c.sim_index.unwrap_or(0) as i32,
            })
            .collect();
        s_ui.set_contacts_model(ModelRc::new(VecModel::from(rows)));
    }

    pub fn format_system_log(&self, level: &str) -> String {
        self.db
            .list_system_log(level)
            .unwrap_or_default()
            .into_iter()
            .map(|r| format!("[{}] [{}] [{}] {}", r.timestamp, r.level, r.modem_label, r.message))
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub fn sync_syslog_to_store(&self, s_ui: &AppStore<'_>, level: &str) {
        let text = self.format_system_log(level);
        s_ui.set_debug_log_filter(level.into());
        s_ui.set_syslog_output(text.into());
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
