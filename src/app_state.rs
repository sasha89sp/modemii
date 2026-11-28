use crate::core::db::Database;
use crate::core::events::ModemSnapshot;
use crate::core::profiler::Profiler;
use crate::core::scenario_runner::describe_step;
use crate::core::scenarios::{AutoRunGuard, ErrorPolicy};
use crate::core::serial_session::SerialSession;
use crate::core::storage::{
    decode_secret, AppSettings, BuilderModuleConfig, PortableStorage,
};
use crate::core::voice_service::VoiceService;
use crate::core::webdav::{SyncMode, WebDavClient, WebDavConfig};
use crate::{
    AppStore, BuilderItemData, BuilderRowData, CallRowData, ContactRowData, DetachedWindow,
    ExcelColRowData, MainWindow, ModemRowData, PopupWindow, SavedUssdRowData,
    ScenarioListItemData, ScenarioRunRowData, ScenarioStepRowData, SmsRowData,
};
use anyhow::{anyhow, Result};
use chrono::Local;
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

thread_local! {
    static ACTIVE_POPUP: RefCell<Option<PopupWindow>> = const { RefCell::new(None) };
}

#[derive(Clone)]
pub struct AppRuntime {
    pub storage: Arc<PortableStorage>,
    pub db: Arc<Database>,
    pub profiler: Arc<Profiler>,
    pub settings: Arc<Mutex<AppSettings>>,
    pub modems: Arc<Mutex<Vec<ModemSnapshot>>>,
    pub active_modem_id: Arc<Mutex<Option<String>>>,
    pub selected_modem_ids: Arc<Mutex<HashSet<String>>>,
    pub known_modem_ids: Arc<Mutex<HashSet<String>>>,
    pub modem_progress: Arc<Mutex<HashMap<String, (u8, String)>>>,
    pub selected_sms_ids: Arc<Mutex<HashSet<i64>>>,
    pub sms_folder_state: Arc<Mutex<String>>,
    pub sms_search_state: Arc<Mutex<String>>,
    pub sms_cmti_count: Arc<AtomicU32>,
    pub sms_diag_state: Arc<Mutex<(String, String, String)>>,
    pub contacts_search_state: Arc<Mutex<String>>,
    pub audio_inputs: Arc<Mutex<Vec<String>>>,
    pub audio_outputs: Arc<Mutex<Vec<String>>>,
    pub terminal_log_state: Arc<Mutex<String>>,
    pub ussd_log_state: Arc<Mutex<String>>,
    pub active_scenario_idx: Arc<Mutex<usize>>,
    pub auto_run_guard: Arc<Mutex<AutoRunGuard>>,
    pub voice: VoiceService,
    pub rt: Arc<tokio::runtime::Runtime>,
    pub ussd_batch_stop: Arc<AtomicBool>,
    pub modem_batch_stop: Arc<AtomicBool>,
    pub rescan_flag: Arc<AtomicBool>,
    pub ras_connected_state: Arc<AtomicBool>,
    pub call_active_state: Arc<AtomicBool>,
    pub call_answered_state: Arc<AtomicBool>,
    pub active_call_start: Arc<Mutex<Option<(Instant, String)>>>,
    pub builder_items: Arc<Mutex<Vec<BuilderModuleConfig>>>,
    pub builder_active_preset: Arc<Mutex<String>>,
    pub com_lock: Arc<Mutex<()>>,
    pub debug_filter_state: Arc<Mutex<String>>,
    pub main_weak: Arc<Mutex<Option<slint::Weak<MainWindow>>>>,
    pub detached_weaks: Arc<Mutex<Vec<slint::Weak<DetachedWindow>>>>,
}

impl AppRuntime {
    pub fn new(storage: PortableStorage, settings: AppSettings, db: Arc<Database>) -> Result<Self> {
        let initial_preset_name = settings
            .builder_presets
            .first()
            .map(|p| p.name.clone())
            .unwrap_or_else(|| "Оператор".into());
        let initial_builder = merge_builder_with_defaults(
            settings
                .builder_presets
                .first()
                .map(|p| p.modules.as_slice())
                .unwrap_or(&[]),
        );

        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()?;

        let profiler = Arc::new(Profiler::default());
        profiler.set_enabled(settings.profiler_enabled);

        let voice = VoiceService::default();
        voice.set_input_device(&settings.audio_input_device);
        voice.set_output_device(&settings.audio_output_device);
        let (in_devs, out_devs) = VoiceService::list_audio_devices();

        Ok(Self {
            storage: Arc::new(storage),
            db,
            profiler,
            settings: Arc::new(Mutex::new(settings)),
            modems: Arc::new(Mutex::new(Vec::new())),
            active_modem_id: Arc::new(Mutex::new(None)),
            selected_modem_ids: Arc::new(Mutex::new(HashSet::new())),
            known_modem_ids: Arc::new(Mutex::new(HashSet::new())),
            modem_progress: Arc::new(Mutex::new(HashMap::new())),
            selected_sms_ids: Arc::new(Mutex::new(HashSet::new())),
            sms_folder_state: Arc::new(Mutex::new("inbox".into())),
            sms_search_state: Arc::new(Mutex::new(String::new())),
            sms_cmti_count: Arc::new(AtomicU32::new(0)),
            sms_diag_state: Arc::new(Mutex::new((
                "+CNMI: —".into(),
                "+CPMS: —".into(),
                "Отчёты +CDS: ожидание".into(),
            ))),
            contacts_search_state: Arc::new(Mutex::new(String::new())),
            audio_inputs: Arc::new(Mutex::new(in_devs)),
            audio_outputs: Arc::new(Mutex::new(out_devs)),
            terminal_log_state: Arc::new(Mutex::new(String::new())),
            ussd_log_state: Arc::new(Mutex::new(
                "Готов к отправке USSD-запросов (DCS 15 / 72).".into(),
            )),
            active_scenario_idx: Arc::new(Mutex::new(0)),
            auto_run_guard: Arc::new(Mutex::new(AutoRunGuard::default())),
            voice,
            rt: Arc::new(rt),
            ussd_batch_stop: Arc::new(AtomicBool::new(false)),
            modem_batch_stop: Arc::new(AtomicBool::new(false)),
            rescan_flag: Arc::new(AtomicBool::new(true)),
            ras_connected_state: Arc::new(AtomicBool::new(false)),
            call_active_state: Arc::new(AtomicBool::new(false)),
            call_answered_state: Arc::new(AtomicBool::new(false)),
            active_call_start: Arc::new(Mutex::new(None)),
            builder_items: Arc::new(Mutex::new(initial_builder)),
            builder_active_preset: Arc::new(Mutex::new(initial_preset_name)),
            com_lock: Arc::new(Mutex::new(())),
            debug_filter_state: Arc::new(Mutex::new("ALL".into())),
            main_weak: Arc::new(Mutex::new(None)),
            detached_weaks: Arc::new(Mutex::new(Vec::new())),
        })
    }

    pub fn register_main_window(&self, w: &MainWindow) {
        if let Ok(mut guard) = self.main_weak.lock() {
            *guard = Some(w.as_weak());
        }
    }

    pub fn register_detached_window(&self, w: &DetachedWindow) {
        if let Ok(mut guard) = self.detached_weaks.lock() {
            guard.retain(|weak| weak.upgrade().is_some());
            guard.push(w.as_weak());
        }
    }

    /// Executes a UI update closure against MainWindow's AppStore AND every live DetachedWindow's AppStore.
    pub fn for_each_store<F: Fn(AppStore<'_>)>(&self, f: F) {
        let main_opt = self.main_weak.lock().ok().and_then(|g| g.clone());
        if let Some(mw) = main_opt.and_then(|w| w.upgrade()) {
            f(mw.global::<AppStore>());
        }

        let detached_list = self
            .detached_weaks
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default();
        let mut any_dead = false;
        for dw in detached_list {
            if let Some(win) = dw.upgrade() {
                f(win.global::<AppStore>());
            } else {
                any_dead = true;
            }
        }
        if any_dead {
            if let Ok(mut guard) = self.detached_weaks.lock() {
                guard.retain(|w| w.upgrade().is_some());
            }
        }
    }

    pub fn set_all_dark_theme(&self, dark: bool) {
        let main_opt = self.main_weak.lock().ok().and_then(|g| g.clone());
        if let Some(mw) = main_opt.and_then(|w| w.upgrade()) {
            mw.set_dark_theme(dark);
            mw.global::<AppStore>().set_dark_theme(dark);
        }
        let detached_list = self
            .detached_weaks
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default();
        for dw in detached_list {
            if let Some(win) = dw.upgrade() {
                win.set_dark_theme(dark);
                win.global::<AppStore>().set_dark_theme(dark);
            }
        }
    }

    pub fn baud_rate(&self) -> u32 {
        self.settings
            .lock()
            .map(|s| s.baud_rate.max(9600))
            .unwrap_or(115200)
    }

    pub fn save_settings_now(&self) -> Result<()> {
        let snap = self
            .settings
            .lock()
            .map_err(|_| anyhow!("settings lock poisoned"))?
            .clone();
        self.storage.save_settings(&snap)
    }

    pub fn active_modem(&self) -> Option<ModemSnapshot> {
        let id = self.active_modem_id.lock().ok()?.clone();
        let list = self.modems.lock().ok()?;
        if let Some(ref target) = id {
            if let Some(found) = list.iter().find(|m| &m.modem_id == target) {
                return Some(found.clone());
            }
        }
        list.first().cloned()
    }

    pub fn send_at_active(&self, cmd: &str) -> Result<String> {
        let t0 = Instant::now();
        let port = self
            .active_modem()
            .map(|m| m.port_at)
            .or_else(|| {
                self.settings
                    .lock()
                    .ok()
                    .map(|s| s.preferred_at_port.trim().to_string())
                    .filter(|p| !p.is_empty())
            })
            .ok_or_else(|| anyhow!("Активный COM-порт модема не подключён"))?;

        let label = self
            .active_modem()
            .map(|m| m.label)
            .unwrap_or_else(|| port.clone());
        self.db.log_system("TX", &label, cmd);

        let _com = self.com_lock.lock();
        let mut sess = SerialSession::open(&port, self.baud_rate())?;
        let res = sess.send_at(cmd, Duration::from_secs(3));
        self.profiler.record("AT", t0.elapsed(), res.is_err());

        match res {
            Ok(reply) => {
                self.db.log_system("RX", &label, reply.trim());
                Ok(reply)
            }
            Err(e) => {
                self.db.log_system("ERR", &label, &e.to_string());
                Err(e)
            }
        }
    }

    pub fn append_terminal(&self, cmd: &str, reply: &str) {
        let now = Local::now().format("%H:%M:%S");
        let next = if let Ok(mut log) = self.terminal_log_state.lock() {
            let entry = format!("[{now}] TX: {cmd}\n[{now}] RX: {}", reply.trim());
            if log.is_empty() {
                *log = entry;
            } else {
                log.push('\n');
                log.push_str(&entry);
            }
            log.clone()
        } else {
            return;
        };
        self.for_each_store(|s| s.set_terminal_log(next.clone().into()));
    }

    pub fn append_ussd_log(&self, line: &str) {
        let next = if let Ok(mut log) = self.ussd_log_state.lock() {
            if log.is_empty() {
                *log = line.to_string();
            } else {
                log.push('\n');
                log.push_str(line);
            }
            log.clone()
        } else {
            return;
        };
        self.for_each_store(|s| s.set_ussd_log(next.clone().into()));
    }

    pub fn rescan_hardware_modems(&self) -> Vec<ModemSnapshot> {
        let _com = self.com_lock.lock();
        self.rescan_hardware_modems_inner()
    }

    pub fn try_rescan_hardware_modems(&self) -> Option<Vec<ModemSnapshot>> {
        let _com = self.com_lock.try_lock().ok()?;
        Some(self.rescan_hardware_modems_inner())
    }

    fn rescan_hardware_modems_inner(&self) -> Vec<ModemSnapshot> {
        let t0 = Instant::now();
        let baud = self.baud_rate();
        #[cfg(target_os = "windows")]
        let mut discovered = {
            use crate::platform::PlatformBackend;
            let win = crate::platform::windows::WindowsPlatform;
            win.discover_huawei_modems()
        };
        #[cfg(not(target_os = "windows"))]
        let mut discovered = Vec::new();

        let (pref_port, custom_labels) = self
            .settings
            .lock()
            .map(|s| (s.preferred_at_port.trim().to_string(), s.modem_labels.clone()))
            .unwrap_or_default();

        let prev_balances: HashMap<String, Option<String>> = self
            .modems
            .lock()
            .map(|list| {
                list.iter()
                    .map(|m| (m.modem_id.clone(), m.balance.clone()))
                    .collect()
            })
            .unwrap_or_default();

        if !pref_port.is_empty()
            && !discovered
                .iter()
                .any(|d| d.pc_ui_port.as_deref() == Some(pref_port.as_str()))
        {
            discovered.insert(
                0,
                crate::platform::DiscoveredModemPorts {
                    parent_id: format!("MANUAL_{pref_port}"),
                    pc_ui_port: Some(pref_port),
                    voice_app_port: None,
                    modem_ras_port: None,
                },
            );
        }

        let mut snapshots = Vec::new();
        for (idx, group) in discovered.into_iter().enumerate() {
            if let Some(at_port) = group.pc_ui_port {
                if let Ok(mut sess) = SerialSession::open(&at_port, baud) {
                    if let Ok(mut snap) =
                        sess.probe_snapshot(group.voice_app_port, group.modem_ras_port, idx + 1)
                    {
                        if let Some(custom) = custom_labels
                            .get(&snap.imei)
                            .or_else(|| custom_labels.get(&snap.modem_id))
                        {
                            if !custom.trim().is_empty() {
                                snap.label = custom.clone();
                            }
                        }
                        if snap.balance.is_none() {
                            if let Some(prev_bal) = prev_balances.get(&snap.modem_id).cloned().flatten() {
                                snap.balance = Some(prev_bal);
                            }
                        }
                        if let (Ok(mut known), Ok(mut sel)) =
                            (self.known_modem_ids.lock(), self.selected_modem_ids.lock())
                        {
                            if known.insert(snap.modem_id.clone()) {
                                sel.insert(snap.modem_id.clone());
                            }
                        }
                        snapshots.push(snap);
                    }
                }
            }
        }

        if let Ok(mut guard) = self.modems.lock() {
            *guard = snapshots.clone();
        }
        if let Ok(mut active) = self.active_modem_id.lock() {
            if active.is_none() || !snapshots.iter().any(|m| Some(&m.modem_id) == active.as_ref()) {
                *active = snapshots.first().map(|m| m.modem_id.clone());
            }
        }
        self.profiler.record("COM_SCAN", t0.elapsed(), false);
        snapshots
    }

    pub fn sync_settings_to_store(&self, s_ui: &AppStore<'_>) {
        s_ui.set_app_version(env!("CARGO_PKG_VERSION").into());
        s_ui.set_app_build_date(env!("BUILD_DATE").into());
        s_ui.set_user_data_path(self.storage.root_dir().display().to_string().into());
        s_ui.set_changelog_text(include_str!("../CHANGELOG.md").into());
        if let Ok(s) = self.settings.lock() {
            s_ui.set_dark_theme(s.dark_theme);
            s_ui.set_minimize_to_tray(s.minimize_to_tray);
            s_ui.set_auto_connect(s.auto_connect);
            s_ui.set_baud_rate_text(s.baud_rate.to_string().into());
            s_ui.set_preferred_port(s.preferred_at_port.clone().into());
            s_ui.set_ras_apn(s.ras_apn.clone().into());
            s_ui.set_ras_dial(s.ras_dial.clone().into());
            s_ui.set_ras_user(s.ras_username.clone().into());
            s_ui.set_ras_pass(decode_secret(&s.ras_password_obf).into());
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
            s_ui.set_webdav_pass(decode_secret(&s.webdav_pass_obf).into());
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
            s_ui.set_scenario_steps_model(ModelRc::new(VecModel::from(Vec::<ScenarioStepRowData>::new())));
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

    pub fn sync_syslog_to_store(&self, s_ui: &AppStore<'_>, level: &str) {
        let rows = self.db.list_system_log(level).unwrap_or_default();
        let text: String = rows
            .into_iter()
            .map(|r| format!("[{}] [{}] [{}] {}", r.timestamp, r.level, r.modem_label, r.message))
            .collect::<Vec<_>>()
            .join("\n");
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

    pub fn trigger_webdav_auto_sync(&self) {
        let cfg_opt = self.settings.lock().ok().and_then(|s| {
            if s.webdav_auto_sync
                && !s.webdav_url.trim().is_empty()
                && !s.webdav_user.trim().is_empty()
            {
                Some((
                    WebDavConfig {
                        base_url: s.webdav_url.clone(),
                        remote_dir: s.webdav_remote_dir.clone(),
                        username: s.webdav_user.clone(),
                        app_password: decode_secret(&s.webdav_pass_obf),
                    },
                    s.webdav_include_db,
                ))
            } else {
                None
            }
        });
        let Some((cfg, inc_db)) = cfg_opt else { return };
        let st_bg = self.clone();
        self.rt.spawn(async move {
            let client = WebDavClient::new(cfg);
            let msg = match client.sync_bundle(&st_bg.storage, inc_db, SyncMode::Upload).await {
                Ok(ok) => format!("Авто-WebDAV: {ok}"),
                Err(e) => format!("Авто-WebDAV ошибка: {e}"),
            };
            let _ = slint::invoke_from_event_loop(move || {
                st_bg.for_each_store(|s| s.set_webdav_status(msg.clone().into()));
            });
        });
    }

    /// Plays configured custom WAV alert (scaled by 0..100% volume) or falls back to Windows beep.
    pub fn play_notification_sound(&self, is_call: bool, ignore_enabled_flag: bool) {
        let (enabled, file, volume, out_dev) = self
            .settings
            .lock()
            .map(|s| {
                if is_call {
                    (
                        s.call_ringtone_enabled,
                        s.call_ringtone_file.clone(),
                        s.call_ringtone_volume,
                        s.audio_output_device.clone(),
                    )
                } else {
                    (
                        s.sms_sound_enabled,
                        s.sms_sound_file.clone(),
                        s.sms_sound_volume,
                        s.audio_output_device.clone(),
                    )
                }
            })
            .unwrap_or((true, String::new(), 80, String::new()));

        if !ignore_enabled_flag && !enabled {
            return;
        }
        if !file.trim().is_empty() {
            if VoiceService::play_wav_on_speaker(
                &self.storage.sounds_dir(),
                file.trim(),
                volume,
                &out_dev,
            )
            .is_ok()
            {
                return;
            }
        }
        crate::platform::play_alert_beep();
    }

    pub fn show_popup(
        &self,
        kind: &str,
        headline: &str,
        sender: &str,
        body: &str,
        modem_label: &str,
    ) {
        self.play_notification_sound(kind == "call", false);

        let Ok(popup) = PopupWindow::new() else { return };
        popup.set_kind(kind.into());
        popup.set_headline(headline.into());
        popup.set_sender_text(sender.into());
        popup.set_body_text(body.into());
        popup.set_modem_label(modem_label.into());

        let wp_acc = popup.as_weak();
        let st_acc = self.clone();
        popup.on_accept_call(move || {
            let _ = st_acc.send_at_active("ATA");
            let _ = st_acc.send_at_active("AT^DDSETEX=2");
            let audio_port = st_acc.active_modem().and_then(|m| m.port_audio);
            st_acc.voice.start_bridge(audio_port, st_acc.baud_rate());
            st_acc.call_active_state.store(true, Ordering::Relaxed);
            st_acc.for_each_store(|s| s.set_call_active(true));
            if let Some(mw) = st_acc.main_weak.lock().ok().and_then(|g| g.clone()).and_then(|w| w.upgrade()) {
                mw.set_active_tab("calls".into());
                let _ = mw.show();
            }
            if let Some(p) = wp_acc.upgrade() {
                let _ = p.hide();
            }
        });

        let wp_rej = popup.as_weak();
        let st_rej = self.clone();
        popup.on_reject_call(move || {
            let _ = st_rej.send_at_active("AT+CHUP");
            st_rej.voice.stop_bridge();
            st_rej.call_active_state.store(false, Ordering::Relaxed);
            st_rej.for_each_store(|s| s.set_call_active(false));
            if let Some(p) = wp_rej.upgrade() {
                let _ = p.hide();
            }
        });

        let wp_sil = popup.as_weak();
        popup.on_silence_call(move || {
            if let Some(p) = wp_sil.upgrade() {
                let _ = p.hide();
            }
        });

        let wp_open = popup.as_weak();
        let st_open = self.clone();
        let target_tab = if kind == "call" { "calls" } else { "sms" }.to_string();
        popup.on_open_app(move || {
            if let Some(mw) = st_open.main_weak.lock().ok().and_then(|g| g.clone()).and_then(|w| w.upgrade()) {
                mw.set_active_tab(target_tab.clone().into());
                let _ = mw.show();
            }
            if let Some(p) = wp_open.upgrade() {
                let _ = p.hide();
            }
        });

        let wp_mr = popup.as_weak();
        popup.on_mark_read(move || {
            if let Some(p) = wp_mr.upgrade() {
                let _ = p.hide();
            }
        });

        let wp_dis = popup.as_weak();
        popup.on_dismiss(move || {
            if let Some(p) = wp_dis.upgrade() {
                let _ = p.hide();
            }
        });

        let _ = popup.show();
        ACTIVE_POPUP.with(|cell| {
            *cell.borrow_mut() = Some(popup);
        });
    }
}

pub fn module_title(id: &str) -> &'static str {
    match id {
        "network" => "Модем и сеть",
        "multimodem" => "Мультимодем",
        "sms" => "SMS",
        "ussd" => "USSD",
        "calls" => "Звонки",
        "scenarios" => "Сценарии и Excel",
        "contacts" => "Контакты",
        "terminal" => "AT-терминал",
        "debug" => "Отладка",
        "profiler" => "Профилировщик",
        "webdav" => "WebDAV",
        "settings" => "Настройки",
        "builder" => "Конструктор рабочего стола",
        _ => "Модуль",
    }
}

pub fn default_builder_items() -> Vec<BuilderModuleConfig> {
    vec![
        BuilderModuleConfig { id: "network".into(), enabled: true, span: 3 },
        BuilderModuleConfig { id: "ussd".into(), enabled: true, span: 1 },
        BuilderModuleConfig { id: "sms".into(), enabled: true, span: 2 },
        BuilderModuleConfig { id: "calls".into(), enabled: true, span: 3 },
        BuilderModuleConfig { id: "multimodem".into(), enabled: false, span: 3 },
        BuilderModuleConfig { id: "scenarios".into(), enabled: false, span: 2 },
        BuilderModuleConfig { id: "contacts".into(), enabled: false, span: 1 },
        BuilderModuleConfig { id: "terminal".into(), enabled: false, span: 2 },
        BuilderModuleConfig { id: "debug".into(), enabled: false, span: 2 },
    ]
}

pub fn merge_builder_with_defaults(saved: &[BuilderModuleConfig]) -> Vec<BuilderModuleConfig> {
    if saved.is_empty() {
        return default_builder_items();
    }
    let mut out = Vec::new();
    for s in saved {
        out.push(s.clone());
    }
    for def in default_builder_items() {
        if !out.iter().any(|x| x.id == def.id) {
            out.push(BuilderModuleConfig {
                id: def.id,
                enabled: false,
                span: def.span,
            });
        }
    }
    out
}

/// Packs enabled builder modules into true 1/2/3-column horizontal grid rows (sum of spans <= 3).
pub fn pack_builder_rows(items: &[BuilderModuleConfig]) -> Vec<BuilderRowData> {
    let mut rows = Vec::new();
    let mut cur: Vec<(String, i32)> = Vec::new();
    let mut cur_span = 0i32;

    let flush = |cur: &mut Vec<(String, i32)>, rows: &mut Vec<BuilderRowData>| {
        if cur.is_empty() {
            return;
        }
        let get = |i: usize| -> (SharedString, i32) {
            cur.get(i)
                .map(|(id, sp)| (id.clone().into(), *sp))
                .unwrap_or_else(|| (SharedString::new(), 0))
        };
        let (c1_id, c1_sp) = get(0);
        let (c2_id, c2_sp) = get(1);
        let (c3_id, c3_sp) = get(2);
        rows.push(BuilderRowData {
            col1_id: c1_id,
            col1_span: c1_sp,
            col2_id: c2_id,
            col2_span: c2_sp,
            col3_id: c3_id,
            col3_span: c3_sp,
        });
        cur.clear();
    };

    for it in items.iter().filter(|m| m.enabled) {
        let sp = (it.span as i32).clamp(1, 3);
        if !cur.is_empty() && (cur_span + sp > 3 || cur.len() >= 3) {
            flush(&mut cur, &mut rows);
            cur_span = 0;
        }
        cur.push((it.id.clone(), sp));
        cur_span += sp;
    }
    flush(&mut cur, &mut rows);
    rows
}
