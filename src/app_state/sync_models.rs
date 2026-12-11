use super::AppRuntime;
use crate::core::scenario_runner::describe_step;
use crate::core::scenarios::ErrorPolicy;
use crate::core::voice_service::VoiceService;
use crate::{
    AppStore, CallRowData, ContactRowData, ScenarioListItemData, ScenarioRunRowData,
    ScenarioStepRowData, SmsRowData,
};
use slint::{ModelRc, SharedString, VecModel};
use std::sync::atomic::Ordering;

impl AppRuntime {
    fn resolve_modem_label(&self, imei: &str) -> String {
        if imei.trim().is_empty() || imei == "OFFLINE" {
            return "Локально".into();
        }
        if let Ok(list) = self.modems.lock() {
            if let Some(m) = list.iter().find(|m| m.imei == imei || m.modem_id == imei) {
                return m.label.clone();
            }
        }
        if let Ok(s) = self.settings.lock() {
            if let Some(custom) = s.modem_labels.get(imei) {
                if !custom.trim().is_empty() {
                    return custom.clone();
                }
            }
        }
        let tail = if imei.len() > 4 { &imei[imei.len() - 4..] } else { imei };
        format!("SIM •{tail}")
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
        let filter_active = self.sms_modem_filter_active.load(Ordering::Relaxed);
        let active_imei = self.active_modem().map(|m| m.imei).unwrap_or_default();

        let list = self.db.list_sms(&folder).unwrap_or_default();
        list.into_iter()
            .filter(|r| {
                if filter_active && !active_imei.is_empty() && r.modem_imei != active_imei {
                    return false;
                }
                if query.is_empty() {
                    return true;
                }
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
        let filter_active = self.sms_modem_filter_active.load(Ordering::Relaxed);

        s_ui.set_sms_folder(folder.into());
        s_ui.set_sms_search(query.into());
        s_ui.set_sms_modem_filter_active(filter_active);
        s_ui.set_sms_cmti_count(self.sms_cmti_count.load(Ordering::Relaxed) as i32);
        s_ui.set_sms_tombstone_count(self.db.tombstone_count() as i32);
        s_ui.set_unread_sms_count(self.db.unread_sms_count() as i32);

        let db_total = self.db.list_sms("inbox").map(|v| v.len()).unwrap_or(0)
            + self.db.list_sms("sent").map(|v| v.len()).unwrap_or(0);
        let (sm_u, me_u) = self
            .sms_storage_usage
            .lock()
            .map(|g| *g)
            .unwrap_or((None, None));
        let sim_part = match sm_u {
            Some((used, total)) => format!("На SIM-карте: {used} из {total} SMS"),
            None => "На SIM-карте: не проверено (нажмите «Синхр. SIM+Модем»)".into(),
        };
        let me_part = match me_u {
            Some((used, total)) => format!(" · В модеме: {used} из {total}"),
            None => String::new(),
        };
        s_ui.set_sms_memory_summary(
            format!("{sim_part}{me_part} · В базе (SQLite): {db_total}").into(),
        );
        let sim_warn = match sm_u {
            Some((used, total)) if total > 0 && used.saturating_mul(100) / total >= 80 => {
                format!("SIM-память SMS почти заполнена ({used} из {total}) — рекомендуется очистка SIM.")
            }
            _ => String::new(),
        };
        s_ui.set_sms_sim_warning(sim_warn.into());

        let mut selected_visible = 0i32;
        let rows: Vec<SmsRowData> = self
            .filtered_sms_rows()
            .into_iter()
            .map(|r| {
                let is_sel = selected.contains(&r.id);
                if is_sel {
                    selected_visible += 1;
                }
                let display_sender = match self.db.lookup_contact_name(&r.sender) {
                    Some(name) if !name.trim().is_empty() => format!("{name} ({})", r.sender),
                    _ => r.sender,
                };
                let m_lbl = self.resolve_modem_label(&r.modem_imei);
                SmsRowData {
                    id: r.id as i32,
                    sender: display_sender.into(),
                    body: r.body.into(),
                    timestamp: r.timestamp.into(),
                    unread: r.unread,
                    pdu_hash: r.pdu_hash.into(),
                    selected: is_sel,
                    modem_imei: r.modem_imei.into(),
                    modem_label: m_lbl.into(),
                }
            })
            .collect();
        s_ui.set_sms_selected_count(selected_visible);
        s_ui.set_sms_model(ModelRc::new(VecModel::from(rows)));
    }

    pub fn sync_calls_and_wavs_to_store(&self, s_ui: &AppStore<'_>) {
        let filter_active = self.calls_modem_filter_active.load(Ordering::Relaxed);
        let active_imei = self.active_modem().map(|m| m.imei).unwrap_or_default();
        s_ui.set_calls_modem_filter_active(filter_active);

        let calls = self.db.list_calls().unwrap_or_default();
        let rows: Vec<CallRowData> = calls
            .into_iter()
            .filter(|c| !filter_active || active_imei.is_empty() || c.modem_imei == active_imei)
            .map(|c| {
                let lbl = if c.modem_label.trim().is_empty() {
                    self.resolve_modem_label(&c.modem_imei)
                } else {
                    c.modem_label
                };
                CallRowData {
                    number: c.number.into(),
                    contact_name: c.contact_name.into(),
                    direction: c.direction.into(),
                    duration_text: format!("{:02}:{:02}", c.duration_sec / 60, c.duration_sec % 60)
                        .into(),
                    timestamp: c.timestamp.into(),
                    modem_imei: c.modem_imei.into(),
                    modem_label: lbl.into(),
                }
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
            let mut cur = self
                .active_scenario_idx
                .lock()
                .unwrap_or_else(|e| e.into_inner());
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
        let filter = self
            .contacts_filter_state
            .lock()
            .map(|g| g.clone())
            .unwrap_or_else(|_| "all".into());
        let q_lower = query.trim().to_lowercase();
        s_ui.set_contacts_search(query.into());
        s_ui.set_contacts_filter(filter.clone().into());

        let contacts = self.db.list_contacts().unwrap_or_default();
        let sim_in_db = contacts.iter().filter(|c| c.storage == "SIM").count();
        let local_in_db = contacts.iter().filter(|c| c.storage != "SIM").count();
        let sim_usage = self.sim_contacts_usage.lock().ok().and_then(|g| *g);
        let sim_txt = match sim_usage {
            Some((used, total)) => format!("На SIM-карте: {used} из {total}"),
            None => format!("На SIM-карте (в кэше): {sim_in_db}"),
        };
        let filter_txt = match filter.as_str() {
            "sim" => "Показаны: только SIM",
            "local" => "Показаны: только SQLite",
            _ => "Показаны: все (SIM + SQLite)",
        };
        s_ui.set_contacts_memory_summary(
            format!("{sim_txt} · Локально (SQLite): {local_in_db} · {filter_txt}").into(),
        );

        let rows: Vec<ContactRowData> = contacts
            .into_iter()
            .filter(|c| match filter.as_str() {
                "sim" => c.storage == "SIM",
                "local" => c.storage != "SIM",
                _ => true,
            })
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
            .take(200)
            .map(|r| format!("[{}] [{}] [{}] {}", r.timestamp, r.level, r.modem_label, r.message))
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub fn sync_syslog_to_store(&self, s_ui: &AppStore<'_>, level: &str) {
        let text = self.format_system_log(level);
        let (errs, warns) = self.db.count_system_log_issues();
        s_ui.set_debug_log_filter(level.into());
        s_ui.set_debug_error_count(errs as i32);
        s_ui.set_debug_warn_count(warns as i32);
        s_ui.set_syslog_output(text.into());
    }
}
