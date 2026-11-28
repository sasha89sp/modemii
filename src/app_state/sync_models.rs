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
}
