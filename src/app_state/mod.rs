mod popups;
mod sync;
mod sync_models;

pub use popups::{
    apply_system_accent_to_theme, merge_builder_with_defaults, module_title, pack_builder_rows,
};

use crate::core::db::Database;
use crate::core::events::{EventBus, ModemSnapshot};
use crate::core::modem_manager::{ModemManager, PowerState};
use crate::core::profiler::Profiler;
use crate::core::scenarios::AutoRunGuard;
use crate::core::serial_session::SerialSession;
use crate::core::storage::{AppSettings, BuilderModuleConfig, PortableStorage};
use crate::core::voice_service::VoiceService;
use crate::{AppStore, DetachedWindow, MainWindow};
use anyhow::{anyhow, Result};
use chrono::Local;
use slint::ComponentHandle;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

fn now_epoch_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[derive(Clone)]
pub struct AppRuntime {
    pub storage: Arc<PortableStorage>,
    pub db: Arc<Database>,
    pub event_bus: Arc<EventBus>,
    pub modem_manager: Arc<ModemManager>,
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
    pub in_tray: Arc<AtomicBool>,
    pub last_activity_epoch: Arc<AtomicU64>,
    pub active_call_start: Arc<Mutex<Option<(Instant, String)>>>,
    pub builder_items: Arc<Mutex<Vec<BuilderModuleConfig>>>,
    pub builder_active_preset: Arc<Mutex<String>>,
    pub builder_single_column: Arc<AtomicBool>,
    pub com_lock: Arc<Mutex<()>>,
    pub debug_filter_state: Arc<Mutex<String>>,
    pub master_password: Arc<Mutex<Option<String>>>,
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

        let event_bus = Arc::new(EventBus::new(128));
        let modem_manager = Arc::new(ModemManager::new(event_bus.clone(), db.clone()));

        let profiler = Arc::new(Profiler::default());
        profiler.set_enabled(settings.profiler_enabled);

        let voice = VoiceService::default();
        voice.set_input_device(&settings.audio_input_device);
        voice.set_output_device(&settings.audio_output_device);
        let (in_devs, out_devs) = VoiceService::list_audio_devices();

        Ok(Self {
            storage: Arc::new(storage),
            db,
            event_bus,
            modem_manager,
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
            in_tray: Arc::new(AtomicBool::new(false)),
            last_activity_epoch: Arc::new(AtomicU64::new(now_epoch_secs())),
            active_call_start: Arc::new(Mutex::new(None)),
            builder_items: Arc::new(Mutex::new(initial_builder)),
            builder_active_preset: Arc::new(Mutex::new(initial_preset_name)),
            builder_single_column: Arc::new(AtomicBool::new(false)),
            com_lock: Arc::new(Mutex::new(())),
            debug_filter_state: Arc::new(Mutex::new("ALL".into())),
            master_password: Arc::new(Mutex::new(None)),
            main_weak: Arc::new(Mutex::new(None)),
            detached_weaks: Arc::new(Mutex::new(Vec::new())),
        })
    }

    /// Marks recent user interaction so background polling stays in Active power tier.
    pub fn touch_activity(&self) {
        self.last_activity_epoch
            .store(now_epoch_secs(), Ordering::Relaxed);
    }

    /// Computes active / idle (>= 60s without user interaction) / minimized-to-tray power tier.
    pub fn current_power_state(&self) -> PowerState {
        if self.in_tray.load(Ordering::Relaxed) {
            return PowerState::MinimizedToTray;
        }
        let last = self.last_activity_epoch.load(Ordering::Relaxed);
        let elapsed = now_epoch_secs().saturating_sub(last);
        if elapsed >= 60 {
            PowerState::Idle
        } else {
            PowerState::Active
        }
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

    /// Resolves effective dark/light theme from `theme_mode` (`"system" | "light" | "dark"`).
    pub fn effective_dark_theme(&self) -> bool {
        let mode = self
            .settings
            .lock()
            .map(|s| s.theme_mode.clone())
            .unwrap_or_else(|_| "system".into());
        match mode.as_str() {
            "light" => false,
            "dark" => true,
            _ => {
                crate::platform::read_system_color_scheme()
                    == crate::platform::SystemColorScheme::Dark
            }
        }
    }

    /// Encrypts a secret (RAS/WebDAV password) via active `SecretMode` (Windows DPAPI or Argon2+ChaCha20).
    pub fn protect_setting_secret(&self, plain: &str) -> Result<String> {
        let mode_str = self
            .settings
            .lock()
            .map(|s| s.secret_mode.clone())
            .unwrap_or_else(|_| "dpapi".into());
        let mode = crate::core::secrets::SecretMode::from_str_mode(&mode_str);
        let mp = self.master_password.lock().ok().and_then(|g| g.clone());
        crate::core::secrets::protect_secret(plain, mode, mp.as_deref())
    }

    /// Attempts to decrypt a stored secret using DPAPI, active master password, or legacy fallback.
    pub fn try_unprotect_setting_secret(&self, stored: &str) -> Result<String> {
        let mp = self.master_password.lock().ok().and_then(|g| g.clone());
        crate::core::secrets::unprotect_secret(stored, mp.as_deref())
    }

    /// Decrypts a stored secret for UI display; returns empty string if locked or bound to another PC.
    pub fn unprotect_setting_secret(&self, stored: &str) -> String {
        self.try_unprotect_setting_secret(stored).unwrap_or_default()
    }

    pub fn save_settings_now(&self) -> Result<()> {
        let snap = {
            let mut guard = self
                .settings
                .lock()
                .map_err(|_| anyhow!("settings lock poisoned"))?;
            guard.updated_at = Local::now().to_rfc3339();
            guard.clone()
        };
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
        self.touch_activity();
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

    /// Blocking COM rescan. Returns `(snapshots, state_changed)` via ModemManager diffing.
    pub fn rescan_hardware_modems(&self) -> (Vec<ModemSnapshot>, bool) {
        let _com = self.com_lock.lock();
        self.rescan_hardware_modems_inner()
    }

    /// Non-blocking COM rescan. Returns `None` if COM port is busy.
    pub fn try_rescan_hardware_modems(&self) -> Option<(Vec<ModemSnapshot>, bool)> {
        let _com = self.com_lock.try_lock().ok()?;
        Some(self.rescan_hardware_modems_inner())
    }

    fn rescan_hardware_modems_inner(&self) -> (Vec<ModemSnapshot>, bool) {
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
        let changed = self.modem_manager.sync_snapshots(&snapshots);
        self.profiler.record("COM_SCAN", t0.elapsed(), false);
        (snapshots, changed)
    }
}
