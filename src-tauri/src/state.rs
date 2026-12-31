use crate::activity::ActivityMonitor;
use crate::com_guard::{ComOwnerSlot, PortLockRegistry};
use crate::core_bridge::{
    app_settings_to_dto, call_record_to_dto, constructor_state_from_settings,
    contact_record_to_dto, excel_cols_to_dto, sample_resources_and_subsystems, scan_wav_files,
    scenario_run_to_dto, scenario_steps_to_dto, sms_record_to_dto, ussd_presets_from_settings,
    webdav_dto_from_settings,
};
use crate::dto::{
    BootstrapSnapshotDto, CallHistoryDto, CrashLogInfoDto, DebugPortDiagnosticDto, ModemDto,
    PopupAlertDto, RasConfigDto, SmsCountersDto, SmsMessageDto, StateSyncEventDto, UssdLogDto,
    APP_VERSION,
};
use huawei_e173_studio::core::db::Database;
use huawei_e173_studio::core::events::EventBus;
use huawei_e173_studio::core::logging::{init_tracing, install_panic_hook};
use huawei_e173_studio::core::modem_manager::ModemManager;
use huawei_e173_studio::core::profiler::Profiler;
use huawei_e173_studio::core::storage::{parse_launch_args, AppSettings, PortableStorage};
use huawei_e173_studio::core::voice_service::VoiceService;
use huawei_e173_studio::platform::inspect_autostart_status;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

pub struct AppInnerState {
    pub storage: PortableStorage,
    pub db: Arc<Database>,
    pub settings: AppSettings,
    pub event_bus: Arc<EventBus>,
    pub modem_manager: Arc<ModemManager>,
    pub profiler: Arc<Profiler>,
    pub voice: VoiceService,
    pub activity: ActivityMonitor,
    pub read_only_warning: Option<String>,
    pub master_password: Option<String>,
    pub attempted_pin_imeis: HashSet<String>,
    pub auto_offloaded_sessions: HashSet<(String, String)>,
    pub offload_retry_state: HashMap<(String, String), (u32, std::time::Instant)>,
    pub forwarded_sms_hashes: HashSet<String>,
    pub active_modem_id: String,
    pub modems: Vec<ModemDto>,
    pub net_mode: String,
    pub usb_comp: String,
    pub ras_connected: bool,
    pub sms_hashes: HashMap<String, String>,
    pub sms_counters: SmsCountersDto,
    pub ussd_mode: String,
    pub ussd_dcs: String,
    pub ussd_log: Vec<UssdLogDto>,
    pub excel_preset: String,
    pub source_port_by_imei: HashMap<String, String>,
    pub active_scenario_idx: usize,
    pub webdav_status: String,
    pub last_scan_diagnostics: Vec<DebugPortDiagnosticDto>,
    pub last_scan_at: String,
    pub last_scan_ms: u64,
    pub tray_ready: bool,
    pub worker_running: bool,
    pub hotplug_active: bool,
    pub started_minimized: bool,
    pub boot_ui_ms: Option<u64>,
    pub launch_args: String,
    pub has_custom_data_dir: bool,
    pub popups: Vec<PopupAlertDto>,
    pub pending_incoming_call: Option<PendingIncomingCall>,
}

#[derive(Clone, Debug)]
pub struct PendingIncomingCall {
    pub started_at: std::time::Instant,
    pub imei: String,
    pub number: String,
    pub port: String,
    pub voice_port: Option<String>,
    pub answered: bool,
}

pub struct AppState {
    pub inner: Arc<Mutex<AppInnerState>>,
    pub com_mutex: Arc<Mutex<()>>,
    pub com_owner: ComOwnerSlot,
    pub port_locks: Arc<PortLockRegistry>,
    pub rescan_flag: Arc<AtomicBool>,
    pub scenario_stop_flag: Arc<AtomicBool>,
    pub minimized_to_tray: Arc<AtomicBool>,
    pub main_window_shown: Arc<AtomicBool>,
    pub minimize_trim_seq: Arc<std::sync::atomic::AtomicU64>,
    tokio_rt: OnceLock<Arc<tokio::runtime::Runtime>>,
}

pub fn resolve_portable_data_dir() -> Option<PathBuf> {
    #[cfg(target_os = "android")]
    {
        return Some(PathBuf::from("UserData"));
    }
    #[cfg(not(target_os = "android"))]
    {
        parse_launch_args(std::env::args()).custom_data_dir
    }
}

impl AppState {
    pub fn new(custom_dir: Option<PathBuf>) -> Self {
        let t_boot = std::time::Instant::now();
        let launch_opts = parse_launch_args(std::env::args());
        let has_custom_data_dir = launch_opts.custom_data_dir.is_some();
        let args_joined = std::env::args().skip(1).collect::<Vec<_>>().join(" ");
        let storage = match PortableStorage::initialize_with_dir(custom_dir) {
            Ok(s) => s,
            Err(_) => {
                let fallback = PathBuf::from("UserData");
                PortableStorage::initialize_with_dir(Some(fallback))
                    .unwrap_or_else(|_| panic!("Не удалось инициализировать каталог UserData"))
            }
        };

        install_panic_hook(storage.crash_log_path());
        let mut settings = storage.load_or_migrate_settings().unwrap_or_default();
        if crate::core_bridge::migrate_legacy_task_presets(&mut settings) > 0 && !storage.is_read_only() {
            let _ = save_settings_checked(&storage, &settings);
        }
        init_tracing(
            storage.logs_dir(),
            &settings.log_level,
            storage.is_read_only(),
        );

        let (db_raw, db_warning) = match Database::open_checked(&storage.db_path(), storage.is_read_only()) {
            Ok(pair) => pair,
            Err(e) => {
                storage.mark_read_only(format!("Ошибка открытия SQLite ({e}). Включён безопасный режим."));
                let fallback = Database::open_checked(&storage.db_path(), true)
                    .map(|(d, _)| d)
                    .unwrap_or_else(|_| {
                        Database::open_and_migrate(std::path::Path::new(":memory:"))
                            .unwrap_or_else(|_| panic!("SQLite unavailable"))
                    });
                (fallback, Some(format!("SQLite недоступна: {e}")))
            }
        };
        if let Some(w) = &db_warning {
            storage.mark_read_only(w.clone());
        }
        let db = Arc::new(db_raw);

        let event_bus = Arc::new(EventBus::new(256));
        let modem_manager = Arc::new(ModemManager::new(event_bus.clone(), db.clone()));
        let profiler = Arc::new(Profiler::default());
        profiler.set_enabled(settings.profiler_enabled);

        let voice = VoiceService::default();
        voice.set_input_device(&settings.audio_input_device);
        voice.set_output_device(&settings.audio_output_device);
        voice
            .state
            .speaker_gain_pct
            .store(settings.call_speaker_gain_pct.clamp(25, 300), Ordering::Relaxed);
        voice
            .state
            .mic_gain_pct
            .store(settings.call_mic_gain_pct.clamp(25, 300), Ordering::Relaxed);

        let mut activity = ActivityMonitor::new(storage.root_dir());
        let ro_warning = storage.warning_banner();
        let tombstones = db.tombstone_count().max(0) as u32;
        let mut sms_hashes = HashMap::new();
        let mut db_sms_count: u32 = 0;
        for folder in ["inbox", "sent", "drafts", "trash"] {
            if let Ok(rows) = db.list_sms(folder) {
                db_sms_count = db_sms_count.saturating_add(rows.len() as u32);
                for r in rows {
                    sms_hashes.insert(r.id.to_string(), r.pdu_hash);
                }
            }
        }
        let db_calls_count = db.list_calls().map(|v| v.len()).unwrap_or(0);
        let db_contacts_count = db.list_contacts().map(|v| v.len()).unwrap_or(0);
        let (autostart_mode, autostart_needs_repair, autostart_detail) = inspect_autostart_status();
        let boot_state_ms = t_boot.elapsed().as_millis() as u64;

        activity.record(
            "INFO",
            "Runtime",
            "",
            "",
            &format!(
                "Запуск Huawei E173 Studio v{APP_VERSION} ({}/{}) · UserData={} · read_only={} · args=[{}] · minimized={}",
                std::env::consts::OS,
                std::env::consts::ARCH,
                storage.root_dir().display(),
                storage.is_read_only(),
                if args_joined.is_empty() { "нет" } else { &args_joined },
                launch_opts.start_minimized,
            ),
            Some(boot_state_ms),
            None,
        );
        activity.record(
            "DIAG",
            "SQLite+Boot",
            "",
            "",
            &format!(
                "БД открыта за {boot_state_ms}мс: SMS={db_sms_count}, Звонки={db_calls_count}, Контакты={db_contacts_count}, Tombstones={tombstones} · Автозапуск={autostart_mode:?} ({autostart_detail}, repair={autostart_needs_repair})",
            ),
            Some(boot_state_ms),
            None,
        );
        if autostart_needs_repair {
            activity.record(
                "WARN",
                "Autostart",
                "",
                "",
                &format!("Обнаружен устаревший путь автозапуска: {autostart_detail}"),
                None,
                Some("AUTOSTART_NEEDS_REPAIR".into()),
            );
        }
        if let Some(w) = &ro_warning {
            activity.record("WARN", "Storage", "", "", w, None, Some("READ_ONLY".into()));
        }

        let webdav_status = if !settings.webdav_url.trim().is_empty()
            && !settings.webdav_user.trim().is_empty()
        {
            "настроен".to_string()
        } else {
            "не настроен".to_string()
        };

        let active_scenario_idx = settings
            .extra
            .get("activeScenarioIdx")
            .and_then(|v| v.as_u64())
            .map(|v| v as usize)
            .filter(|&i| i < settings.scenarios.len())
            .unwrap_or(0);

        Self {
            inner: Arc::new(Mutex::new(AppInnerState {
                storage,
                db,
                settings,
                event_bus,
                modem_manager,
                profiler,
                voice,
                activity,
                read_only_warning: ro_warning,
                master_password: None,
                attempted_pin_imeis: HashSet::new(),
                auto_offloaded_sessions: HashSet::new(),
                offload_retry_state: HashMap::new(),
                forwarded_sms_hashes: HashSet::new(),
                active_modem_id: String::new(),
                modems: Vec::new(),
                net_mode: "Авто 2G/3G CS+PS".into(),
                usb_comp: "Модем+SD (256)".into(),
                ras_connected: false,
                sms_hashes,
                sms_counters: SmsCountersDto {
                    sim_used: 0,
                    sim_total: 5,
                    modem_used: 0,
                    modem_total: 23,
                    db_total: db_sms_count,
                    cnmi: "—".into(),
                    cpms: "—".into(),
                    cds_status: "ожидание".into(),
                    cmti_count: 0,
                    tombstones_count: tombstones,
                    last_offload_summary: format!("В базе SQLite: {db_sms_count} SMS"),
                },
                ussd_mode: "Авто CS+PS".into(),
                ussd_dcs: "DCS 15".into(),
                ussd_log: db
                    .list_ussd_history(100)
                    .unwrap_or_default()
                    .into_iter()
                    .map(|r| UssdLogDto {
                        ts: r.ts,
                        cmd: r.cmd,
                        dcs: r.dcs,
                        resp: r.resp,
                        source_port: r.port,
                    })
                    .collect(),
                excel_preset: "Полный".into(),
                source_port_by_imei: HashMap::new(),
                active_scenario_idx,
                webdav_status,
                last_scan_diagnostics: Vec::new(),
                last_scan_at: "Ещё не выполнялось".into(),
                last_scan_ms: 0,
                tray_ready: false,
                worker_running: false,
                hotplug_active: false,
                started_minimized: launch_opts.start_minimized,
                boot_ui_ms: None,
                launch_args: args_joined,
                has_custom_data_dir,
                popups: Vec::new(),
                pending_incoming_call: None,
            })),
            com_mutex: Arc::new(Mutex::new(())),
            com_owner: Arc::new(Mutex::new(None)),
            port_locks: Arc::new(PortLockRegistry::new()),
            rescan_flag: Arc::new(AtomicBool::new(false)),
            scenario_stop_flag: Arc::new(AtomicBool::new(false)),
            minimized_to_tray: Arc::new(AtomicBool::new(launch_opts.start_minimized)),
            main_window_shown: Arc::new(AtomicBool::new(false)),
            minimize_trim_seq: Arc::new(std::sync::atomic::AtomicU64::new(0)),
            tokio_rt: OnceLock::new(),
        }
    }

    pub fn runtime(&self) -> Result<Arc<tokio::runtime::Runtime>, String> {
        if let Some(rt) = self.tokio_rt.get() {
            return Ok(rt.clone());
        }
        let rt = Arc::new(
            tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()
                .map_err(|e| format!("Не удалось запустить Tokio runtime: {e}"))?,
        );
        let _ = self.tokio_rt.set(rt);
        self.tokio_rt
            .get()
            .cloned()
            .ok_or_else(|| "Tokio runtime недоступен".to_string())
    }

    pub fn checkpoint_on_exit(&self) {
        if let Ok(mut g) = self.inner.lock() {
            let (total, errs, warns, uptime_sec) = g.activity.session_summary_counts();
            let marks = g.activity.visual_marks.len();
            let sid = g.activity.session_id.clone();
            let _ = save_settings_checked(&g.storage, &g.settings);
            g.activity.record(
                "INFO",
                "Runtime",
                "",
                "",
                &format!(
                    "Завершение сессии {sid}: uptime={uptime_sec}с, событий={total}, ERR={errs}, WARN={warns}, F8={marks} | SQLite WAL checkpoint(TRUNCATE)"
                ),
                None,
                None,
            );
            g.db.checkpoint_truncate();
        }
    }

    pub fn load_all_sms_dtos(g: &AppInnerState) -> Vec<SmsMessageDto> {
        let mut all = Vec::new();
        for folder in ["inbox", "sent", "drafts", "trash"] {
            if let Ok(rows) = g.db.list_sms(folder) {
                for rec in &rows {
                    all.push(sms_record_to_dto(
                        rec,
                        &g.settings.modem_labels,
                        &g.source_port_by_imei,
                    ));
                }
            }
        }
        all
    }

    pub fn load_all_calls_dtos(g: &AppInnerState) -> Vec<CallHistoryDto> {
        let contacts_raw = g.db.list_contacts().unwrap_or_default();
        let contact_digits: HashSet<String> = contacts_raw
            .iter()
            .map(|c| c.number.chars().filter(|ch| ch.is_ascii_digit()).collect::<String>())
            .filter(|s| !s.is_empty())
            .collect();
        g.db
            .list_calls()
            .unwrap_or_default()
            .iter()
            .map(|r| {
                let num_d: String = r.number.chars().filter(|ch| ch.is_ascii_digit()).collect();
                let in_c = !num_d.is_empty()
                    && contact_digits
                        .iter()
                        .any(|cd| cd.ends_with(&num_d) || num_d.ends_with(cd));
                call_record_to_dto(r, in_c)
            })
            .collect()
    }

    pub fn build_state_sync_event(g: &AppInnerState, reason: &str) -> StateSyncEventDto {
        let sms_messages = Self::load_all_sms_dtos(g);
        let mut counters = g.sms_counters.clone();
        counters.db_total = sms_messages.len() as u32;
        counters.tombstones_count = g.db.tombstone_count().max(0) as u32;
        let scenario_runs = g
            .db
            .list_scenario_runs()
            .unwrap_or_default()
            .iter()
            .map(scenario_run_to_dto)
            .collect();
        StateSyncEventDto {
            modems: g.modems.clone(),
            active_modem_id: g.active_modem_id.clone(),
            sms_messages,
            sms_counters: counters,
            call_history: Self::load_all_calls_dtos(g),
            scenario_runs,
            reason: reason.to_string(),
        }
    }

    pub fn build_bootstrap_snapshot(g: &AppInnerState) -> BootstrapSnapshotDto {
        let crash_path = g.storage.crash_log_path();
        let (crash_exists, crash_size) = match fs::metadata(&crash_path) {
            Ok(m) => (true, m.len()),
            Err(_) => (false, 0),
        };

        let sms_messages = Self::load_all_sms_dtos(g);
        let contacts_raw = g.db.list_contacts().unwrap_or_default();
        let call_history = Self::load_all_calls_dtos(g);
        let contacts = contacts_raw.iter().map(contact_record_to_dto).collect();
        let scenario_runs = g
            .db
            .list_scenario_runs()
            .unwrap_or_default()
            .iter()
            .map(scenario_run_to_dto)
            .collect();

        let sc = g
            .settings
            .scenarios
            .get(g.active_scenario_idx)
            .or_else(|| g.settings.scenarios.first());
        let (scenario_name, scenario_op, scenario_auto_start, scenario_continue_on_err, scenario_steps) =
            match sc {
                Some(s) => {
                    let mut st_dtos = scenario_steps_to_dto(&s.steps);
                    crate::core_bridge::apply_step_meta_to_steps(&g.settings.extra, &s.id, &mut st_dtos);
                    (
                        s.name.clone(),
                        s.operator_filter.clone().unwrap_or_default(),
                        s.auto_run_on_register,
                        !matches!(
                            s.error_policy,
                            huawei_e173_studio::core::scenarios::ErrorPolicy::Stop
                        ),
                        st_dtos,
                    )
                }
                None => (String::new(), String::new(), false, true, Vec::new()),
            };

        let excel_presets: Vec<String> = g
            .settings
            .excel_presets
            .iter()
            .map(|p| p.name.clone())
            .collect();
        let (autostart_mode, autostart_needs_repair, autostart_detail) = inspect_autostart_status();
        let (resources, subsystems) = sample_resources_and_subsystems(&g.profiler);
        let mut webdav = webdav_dto_from_settings(&g.settings);
        webdav.status = g.webdav_status.clone();

        let mut counters = g.sms_counters.clone();
        counters.db_total = sms_messages.len() as u32;
        counters.tombstones_count = g.db.tombstone_count().max(0) as u32;

        let task_presets = g
            .settings
            .extra
            .get("taskPresets")
            .cloned()
            .unwrap_or(serde_json::Value::Null);
        let excel_preset_cols = g
            .settings
            .excel_presets
            .iter()
            .map(|p| (p.name.clone(), excel_cols_to_dto(&p.columns)))
            .collect();
        let scenario_names = g
            .settings
            .scenarios
            .iter()
            .map(|s| s.name.clone())
            .collect();

        let mut scenarios = crate::core_bridge::scenarios_list_to_dto(&g.settings.scenarios);
        crate::core_bridge::apply_step_meta_to_scenarios(&g.settings.extra, &mut scenarios);
        let active_scenario_idx = if g.active_scenario_idx < scenarios.len() {
            g.active_scenario_idx
        } else {
            0
        };
        BootstrapSnapshotDto {
            version: APP_VERSION.to_string(),
            session_id: g.activity.session_id.clone(),
            platform: std::env::consts::OS.to_string(),
            changelog_md: include_str!("../../CHANGELOG.md").to_string(),
            active_modem_id: g.active_modem_id.clone(),
            modems: g.modems.clone(),
            net_mode: g.net_mode.clone(),
            usb_comp: g.usb_comp.clone(),
            ras: RasConfigDto {
                apn: g.settings.ras_apn.clone(),
                dial: g.settings.ras_dial.clone(),
                user: g.settings.ras_username.clone(),
                pass: String::new(),
                connected: g.ras_connected,
            },
            sms_messages,
            sms_counters: counters,
            ussd_mode: g.ussd_mode.clone(),
            ussd_dcs: g.ussd_dcs.clone(),
            ussd_log: g.ussd_log.clone(),
            ussd_presets: ussd_presets_from_settings(&g.settings),
            call_history,
            wav_files: scan_wav_files(&g.storage.sounds_dir()),
            scenario_name,
            scenario_op,
            scenario_auto_start,
            scenario_continue_on_err,
            scenario_steps,
            active_scenario_idx,
            scenarios,
            excel_preset: g.excel_preset.clone(),
            excel_presets,
            excel_cols: excel_cols_to_dto(&g.settings.excel_columns),
            excel_preset_cols,
            scenario_names,
            scenario_runs,
            contacts,
            webdav,
            settings: app_settings_to_dto(
                &g.settings,
                g.storage.root_dir(),
                autostart_mode,
                autostart_needs_repair,
                autostart_detail,
            ),
            constructor_state: constructor_state_from_settings(&g.settings),
            crash_log: CrashLogInfoDto {
                exists: crash_exists,
                path: crash_path.to_string_lossy().to_string(),
                size_bytes: crash_size,
            },
            resources,
            subsystems,
            read_only_warning: g.read_only_warning.clone(),
            task_presets,
            at_history: g
                .db
                .list_at_history(200)
                .unwrap_or_default()
                .into_iter()
                .rev()
                .map(|r| crate::dto::AtHistoryEntryDto {
                    ts: r.ts,
                    cmd: r.cmd,
                    response: r.response,
                    port: r.port,
                    is_error: r.is_error,
                })
                .collect(),
        }
    }

    pub fn snapshot(&self) -> Result<BootstrapSnapshotDto, String> {
        let g = self.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
        Ok(Self::build_bootstrap_snapshot(&g))
    }
}

pub fn save_settings_checked(storage: &PortableStorage, settings: &AppSettings) -> Result<(), String> {
    storage
        .save_settings(settings)
        .map_err(|e| format!("Ошибка сохранения настроек: {e}"))
}
