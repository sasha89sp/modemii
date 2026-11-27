use crate::core::db::Database;
use crate::core::events::ModemSnapshot;
use crate::core::profiler::Profiler;
use crate::core::serial_session::SerialSession;
use crate::core::storage::{
    decode_secret, AppSettings, BuilderModuleConfig, PortableStorage,
};
use crate::core::voice_service::VoiceService;
use crate::{
    BuilderItemData, CallRowData, ContactRowData, ExcelColRowData, MainWindow, ModemRowData,
    PopupWindow, SavedUssdRowData, ScenarioRunRowData, SmsRowData,
};
use anyhow::{anyhow, Result};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use std::cell::RefCell;
use std::sync::atomic::AtomicBool;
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
    pub voice: VoiceService,
    pub rt: Arc<tokio::runtime::Runtime>,
    pub ussd_batch_stop: Arc<AtomicBool>,
    pub modem_batch_stop: Arc<AtomicBool>,
    pub rescan_flag: Arc<AtomicBool>,
    pub active_call_start: Arc<Mutex<Option<(Instant, String)>>>,
    pub builder_items: Arc<Mutex<Vec<BuilderModuleConfig>>>,
}

impl AppRuntime {
    pub fn new(storage: PortableStorage, settings: AppSettings, db: Arc<Database>) -> Result<Self> {
        let initial_builder = settings
            .builder_presets
            .first()
            .map(|p| p.modules.clone())
            .unwrap_or_else(default_builder_items);

        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()?;

        let profiler = Arc::new(Profiler::default());
        profiler.set_enabled(settings.profiler_enabled);

        Ok(Self {
            storage: Arc::new(storage),
            db,
            profiler,
            settings: Arc::new(Mutex::new(settings)),
            modems: Arc::new(Mutex::new(Vec::new())),
            active_modem_id: Arc::new(Mutex::new(None)),
            voice: VoiceService::default(),
            rt: Arc::new(rt),
            ussd_batch_stop: Arc::new(AtomicBool::new(false)),
            modem_batch_stop: Arc::new(AtomicBool::new(false)),
            rescan_flag: Arc::new(AtomicBool::new(true)),
            active_call_start: Arc::new(Mutex::new(None)),
            builder_items: Arc::new(Mutex::new(initial_builder)),
        })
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

    pub fn rescan_hardware_modems(&self) -> Vec<ModemSnapshot> {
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

        if let Ok(s) = self.settings.lock() {
            let pref = s.preferred_at_port.trim().to_string();
            if !pref.is_empty() && !discovered.iter().any(|d| d.pc_ui_port.as_deref() == Some(pref.as_str())) {
                discovered.insert(
                    0,
                    crate::platform::DiscoveredModemPorts {
                        parent_id: format!("MANUAL_{pref}"),
                        pc_ui_port: Some(pref),
                        voice_app_port: None,
                        modem_ras_port: None,
                    },
                );
            }
        }

        let mut snapshots = Vec::new();
        for (idx, group) in discovered.into_iter().enumerate() {
            if let Some(at_port) = group.pc_ui_port {
                if let Ok(mut sess) = SerialSession::open(&at_port, baud) {
                    if let Ok(snap) = sess.probe_snapshot(group.voice_app_port, group.modem_ras_port, idx + 1) {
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

    pub fn apply_settings_to_ui(&self, w: &MainWindow) {
        if let Ok(s) = self.settings.lock() {
            w.set_dark_theme(s.dark_theme);
            w.set_minimize_to_tray(s.minimize_to_tray);
            w.set_auto_connect(s.auto_connect);
            w.set_baud_rate_text(s.baud_rate.to_string().into());
            w.set_preferred_port(s.preferred_at_port.clone().into());
            w.set_ras_apn(s.ras_apn.clone().into());
            w.set_ras_dial(s.ras_dial.clone().into());
            w.set_sms_sound(s.sms_sound_enabled);
            w.set_sms_popup(s.sms_popup_enabled);
            w.set_delete_sms_from_modem(s.delete_sms_from_modem);
            w.set_call_ringtone(s.call_ringtone_enabled);
            w.set_profiler_enabled(s.profiler_enabled);
            w.set_webdav_url(s.webdav_url.clone().into());
            w.set_webdav_dir(s.webdav_remote_dir.clone().into());
            w.set_webdav_user(s.webdav_user.clone().into());
            w.set_webdav_pass(decode_secret(&s.webdav_pass_obf).into());
            w.set_webdav_include_db(s.webdav_include_db);
            w.set_webdav_auto_sync(s.webdav_auto_sync);

            let ussd_rows: Vec<SavedUssdRowData> = s
                .saved_ussd
                .iter()
                .map(|u| SavedUssdRowData {
                    name: u.name.clone().into(),
                    code: u.code.clone().into(),
                    dcs: u.dcs as i32,
                })
                .collect();
            w.set_saved_ussd_model(ModelRc::new(VecModel::from(ussd_rows)));

            let col_rows: Vec<ExcelColRowData> = s
                .excel_columns
                .iter()
                .map(|c| ExcelColRowData {
                    key: c.key.clone().into(),
                    header: c.header.clone().into(),
                    enabled: c.enabled,
                })
                .collect();
            w.set_excel_cols_model(ModelRc::new(VecModel::from(col_rows)));

            let preset_names: Vec<SharedString> =
                s.builder_presets.iter().map(|p| p.name.clone().into()).collect();
            w.set_builder_presets_model(ModelRc::new(VecModel::from(preset_names)));
        }
        self.refresh_builder_ui(w);
    }

    pub fn refresh_builder_ui(&self, w: &MainWindow) {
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
            w.set_builder_items_model(ModelRc::new(VecModel::from(rows)));
        }
    }

    pub fn refresh_modems_ui(&self, w: &MainWindow) {
        let list = self.modems.lock().map(|g| g.clone()).unwrap_or_default();
        w.set_connected_modem_count(list.len() as i32);

        let rows: Vec<ModemRowData> = list
            .iter()
            .map(|m| ModemRowData {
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
                status: if m.sim_ready {
                    "Готов".into()
                } else {
                    "Нет SIM (опрос 60с)".into()
                },
                progress: 0,
            })
            .collect();
        w.set_modems_model(ModelRc::new(VecModel::from(rows)));

        if let Some(m) = self.active_modem() {
            w.set_active_modem_id(m.modem_id.clone().into());
            w.set_active_modem_label(m.label.clone().into());
            w.set_active_operator(m.operator_name.clone().into());
            w.set_active_net_type(m.network_type.clone().into());
            w.set_active_signal(m.signal_percent as i32);
            w.set_active_dbm(m.signal_dbm as i32);
            w.set_active_balance(m.balance.clone().unwrap_or_else(|| "—".into()).into());
            w.set_active_sim_ready(m.sim_ready);
            w.set_active_imei(m.imei.clone().into());
            w.set_active_imsi(m.imsi.clone().into());
            w.set_active_firmware(m.firmware.clone().into());
            w.set_active_ports_summary(
                format!(
                    "PC UI: {} · Voice: {} · RAS: {}",
                    m.port_at,
                    m.port_audio.as_deref().unwrap_or("—"),
                    m.port_ras.as_deref().unwrap_or("—")
                )
                .into(),
            );
        } else {
            w.set_active_modem_label("USB-модем не найден".into());
            w.set_active_operator("Подключите Huawei E173".into());
            w.set_active_net_type("—".into());
            w.set_active_signal(0);
            w.set_active_dbm(-113);
            w.set_active_sim_ready(false);
            w.set_active_ports_summary("COM-порты не обнаружены".into());
        }
    }

    pub fn refresh_sms_ui(&self, w: &MainWindow) {
        let folder = w.get_sms_folder().to_string();
        let list = self.db.list_sms(&folder).unwrap_or_default();
        let rows: Vec<SmsRowData> = list
            .into_iter()
            .map(|r| SmsRowData {
                id: r.id as i32,
                sender: r.sender.into(),
                body: r.body.into(),
                timestamp: r.timestamp.into(),
                unread: r.unread,
                pdu_hash: r.pdu_hash.into(),
            })
            .collect();
        w.set_sms_model(ModelRc::new(VecModel::from(rows)));
        w.set_sms_tombstone_count(self.db.tombstone_count() as i32);
    }

    pub fn refresh_calls_and_wavs_ui(&self, w: &MainWindow) {
        let calls = self.db.list_calls().unwrap_or_default();
        let rows: Vec<CallRowData> = calls
            .into_iter()
            .map(|c| CallRowData {
                number: c.number.into(),
                contact_name: c.contact_name.into(),
                direction: c.direction.into(),
                duration_text: format!("{:02}:{:02}", c.duration_sec / 60, c.duration_sec % 60).into(),
                timestamp: c.timestamp.into(),
            })
            .collect();
        w.set_calls_model(ModelRc::new(VecModel::from(rows)));

        let wavs: Vec<SharedString> = VoiceService::list_wav_files(&self.storage.sounds_dir())
            .into_iter()
            .map(Into::into)
            .collect();
        w.set_wav_files_model(ModelRc::new(VecModel::from(wavs)));
    }

    pub fn refresh_scenarios_ui(&self, w: &MainWindow) {
        let runs = self.db.list_scenario_runs().unwrap_or_default();
        let rows: Vec<ScenarioRunRowData> = runs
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
        w.set_scenario_runs_model(ModelRc::new(VecModel::from(rows)));
    }

    pub fn refresh_contacts_ui(&self, w: &MainWindow) {
        let contacts = self.db.list_contacts().unwrap_or_default();
        let rows: Vec<ContactRowData> = contacts
            .into_iter()
            .map(|c| ContactRowData {
                id: c.id as i32,
                name: c.name.into(),
                number: c.number.into(),
                storage: c.storage.into(),
            })
            .collect();
        w.set_contacts_model(ModelRc::new(VecModel::from(rows)));
    }

    pub fn refresh_syslog_ui(&self, w: &MainWindow, level: &str) {
        let rows = self.db.list_system_log(level).unwrap_or_default();
        let text: String = rows
            .into_iter()
            .map(|r| format!("[{}] [{}] [{}] {}", r.timestamp, r.level, r.modem_label, r.message))
            .collect::<Vec<_>>()
            .join("\n");
        w.set_syslog_output(text.into());
    }

    pub fn refresh_all_ui(&self, w: &MainWindow) {
        self.apply_settings_to_ui(w);
        self.refresh_modems_ui(w);
        self.refresh_sms_ui(w);
        self.refresh_calls_and_wavs_ui(w);
        self.refresh_scenarios_ui(w);
        self.refresh_contacts_ui(w);
        self.refresh_syslog_ui(w, "ALL");
    }

    pub fn show_popup(
        &self,
        weak_main: slint::Weak<MainWindow>,
        kind: &str,
        headline: &str,
        sender: &str,
        body: &str,
        modem_label: &str,
    ) {
        let play_sound = self
            .settings
            .lock()
            .map(|s| if kind == "call" { s.call_ringtone_enabled } else { s.sms_sound_enabled })
            .unwrap_or(true);
        if play_sound {
            crate::platform::play_alert_beep();
        }

        let Ok(popup) = PopupWindow::new() else { return };
        popup.set_kind(kind.into());
        popup.set_headline(headline.into());
        popup.set_sender_text(sender.into());
        popup.set_body_text(body.into());
        popup.set_modem_label(modem_label.into());

        let wp_acc = popup.as_weak();
        let st_acc = self.clone();
        let wm_acc = weak_main.clone();
        popup.on_accept_call(move || {
            let _ = st_acc.send_at_active("ATA");
            let _ = st_acc.send_at_active("AT^DDSETEX=2");
            let audio_port = st_acc.active_modem().and_then(|m| m.port_audio);
            st_acc.voice.start_bridge(audio_port, st_acc.baud_rate());
            if let Some(w) = wm_acc.upgrade() {
                w.set_call_active(true);
                w.set_active_tab("calls".into());
                let _ = w.show();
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
        let wm_open = weak_main.clone();
        let target_tab = if kind == "call" { "calls" } else { "sms" }.to_string();
        popup.on_open_app(move || {
            if let Some(w) = wm_open.upgrade() {
                w.set_active_tab(target_tab.clone().into());
                let _ = w.show();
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
    ]
}
