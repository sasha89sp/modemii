use serde::{Deserialize, Serialize};
use std::collections::HashMap;

pub const APP_VERSION: &str = "2.0.6";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApiResult<T> {
    pub ok: bool,
    pub data: T,
    pub message: String,
    pub duration_ms: u64,
}

impl<T> ApiResult<T> {
    pub fn ok(data: T, message: impl Into<String>, duration_ms: u64) -> Self {
        Self {
            ok: true,
            data,
            message: message.into(),
            duration_ms,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModemDto {
    pub id: String,
    pub name: String,
    /// Live hardware PC UI port currently enumerated on the host (e.g. "COM4").
    pub active_port: String,
    pub voice_port: String,
    pub ras_port: String,
    pub online: bool,
    pub operator: String,
    pub net_type: String,
    pub sim_state: String,
    pub signal_pct: u8,
    pub signal_dbm: i32,
    pub csq: u8,
    pub balance: String,
    pub poll_note: String,
    pub imei: String,
    pub imsi: String,
    pub sim_num: String,
    pub firmware: String,
    pub cardlock: String,
    #[serde(default)]
    pub lac: String,
    #[serde(default)]
    pub cell_id: String,
    pub rx_kbps: u32,
    pub tx_kbps: u32,
    pub checked: bool,
    pub progress_pct: u8,
    pub progress_note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RasConfigDto {
    pub apn: String,
    pub dial: String,
    pub user: String,
    pub pass: String,
    pub connected: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SmsMessageDto {
    pub id: String,
    pub folder: String,
    pub sender: String,
    /// Cached label recorded at reception time (e.g. "МТС-1 (COM22)" or "SIM •5459").
    pub cached_label: String,
    /// Historical origin port stored in SQLite (distinct from live active_port).
    pub source_port: String,
    pub date: String,
    pub text: String,
    pub unread: bool,
    pub selected: bool,
    pub parts_count: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SmsCountersDto {
    pub sim_used: u32,
    pub sim_total: u32,
    pub modem_used: u32,
    pub modem_total: u32,
    pub db_total: u32,
    pub cnmi: String,
    pub cpms: String,
    pub cds_status: String,
    pub cmti_count: u32,
    pub tombstones_count: u32,
    pub last_offload_summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UssdLogDto {
    pub ts: String,
    pub cmd: String,
    pub dcs: String,
    pub resp: String,
    pub source_port: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UssdPresetDto {
    pub id: String,
    pub code: String,
    pub title: String,
    pub dcs: String,
    pub checked: bool,
    #[serde(default)]
    pub last_run_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AtHistoryEntryDto {
    pub ts: String,
    pub cmd: String,
    pub response: String,
    pub port: String,
    pub is_error: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CallHistoryDto {
    pub id: String,
    pub number: String,
    pub label: String,
    pub call_type: String,
    pub dur: String,
    /// Origin label from SQLite (e.g. "МТС-1 (COM22)").
    pub cached_label: String,
    /// Origin port from SQLite (separate from active_port).
    pub source_port: String,
    pub date: String,
    pub in_contacts: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WavFileDto {
    pub name: String,
    pub meta: String,
    pub duration_sec: f32,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioDevicesDto {
    pub inputs: Vec<String>,
    pub outputs: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScenarioStepDto {
    pub id: String,
    pub step_type: String,
    pub param1: String,
    pub param2: String,
    pub param3: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub last_run_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScenarioItemDto {
    pub id: String,
    pub name: String,
    pub op_filter: String,
    pub auto_start: bool,
    pub continue_on_err: bool,
    pub steps: Vec<ScenarioStepDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScenarioListStateDto {
    pub active_index: usize,
    pub items: Vec<ScenarioItemDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScenarioProgressEventDto {
    pub modem_id: String,
    pub pct: u8,
    pub text: String,
    #[serde(default)]
    pub step_id: Option<String>,
    #[serde(default)]
    pub step_status: Option<String>,
    #[serde(default)]
    pub step_command: Option<String>,
    #[serde(default)]
    pub step_result: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExcelColumnDto {
    pub key: String,
    pub title: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScenarioRunDto {
    pub ts: String,
    pub cached_label: String,
    pub source_port: String,
    pub num: String,
    pub bal_start: String,
    pub bal_end: String,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContactDto {
    pub id: String,
    pub name: String,
    pub phone: String,
    pub source: String,
    pub slot: String,
    #[serde(default)]
    pub work_phone: String,
    #[serde(default)]
    pub home_phone: String,
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub notes: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityEventDto {
    pub seq: u64,
    pub session_id: String,
    pub ts: String,
    pub tag: String,
    pub source: String,
    /// Active hardware port if applicable (empty if global/UI event).
    pub active_port: String,
    /// Historical or origin port when browsing stored records.
    pub source_port: String,
    pub message: String,
    pub duration_ms: Option<u64>,
    pub error_code: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityPageDto {
    pub session_id: String,
    pub total_count: usize,
    pub error_count: usize,
    pub warn_count: usize,
    pub offset: usize,
    pub limit: usize,
    pub has_more: bool,
    pub items: Vec<ActivityEventDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResourceMetricsDto {
    pub cpu_total_pct: f32,
    pub cpu_user_pct: f32,
    pub cpu_kernel_pct: f32,
    pub cpu_peak_pct: f32,
    pub ram_mb: f32,
    pub ram_private_mb: f32,
    pub ram_peak_mb: f32,
    pub handles: u32,
    pub gdi_handles: u32,
    pub user_handles: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubsystemProfileDto {
    pub name: String,
    pub calls: u64,
    pub avg_ms: f32,
    pub max_ms: f32,
    pub share_pct: u8,
    pub errors: u64,
    pub is_bottleneck: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebDavConfigDto {
    pub provider: String,
    pub url: String,
    pub folder: String,
    pub user: String,
    pub pass: String,
    pub sync_db: bool,
    pub auto_sync: bool,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettingsDto {
    pub theme: String,
    pub lang: String,
    pub log_level: String,
    pub auto_connect: bool,
    pub sms_sound: bool,
    pub sms_popup: bool,
    pub sms_auto_db: bool,
    pub sms_delete_after_db: bool,
    pub call_popup: bool,
    pub baud: String,
    pub manual_port: String,
    pub auto_pin: bool,
    pub has_saved_pin: bool,
    pub sms_sound_file: String,
    pub ring_sound_file: String,
    pub sms_vol: u8,
    pub ring_vol: u8,
    pub int_active: u32,
    pub int_idle: u32,
    pub int_tray: u32,
    pub int_no_sim: u32,
    pub sidebar_mode: String,
    pub mobile_bottom_bar: bool,
    pub mobile_status_bar_pos: String,
    #[serde(default)]
    pub status_bar_buttons: Vec<String>,
    #[serde(default)]
    pub top_bar_preset_ids: Vec<String>,
    #[serde(default)]
    pub custom_step_templates: Vec<CustomStepTemplateDto>,
    #[serde(default = "default_vad_rms_threshold")]
    pub vad_rms_threshold: u32,
    #[serde(default = "default_vad_max_wait_sec")]
    pub vad_max_wait_sec: u32,
    #[serde(default = "default_true")]
    pub mute_mic_in_scenario: bool,
    #[serde(default = "default_delayed_balance_sms_wait_sec")]
    pub delayed_balance_sms_wait_sec: u32,
    #[serde(default)]
    pub balance_cusd_reset_before: bool,
    #[serde(default)]
    pub balance_ussd_retry_sec: u32,
    #[serde(default)]
    pub balance_post_call_cooldown_sec: u32,
    #[serde(default = "default_true")]
    pub trim_memory_on_minimize: bool,
    #[serde(default)]
    pub low_gpu_memory_mode: bool,
    pub tray_on_close: bool,
    pub secret_mode: String,
    #[serde(default)]
    pub popup_corner: String,
    #[serde(default)]
    pub sms_popup_timeout_sec: u32,
    #[serde(default)]
    pub remember_last_builder_preset: bool,
    #[serde(default)]
    pub remember_window_state: bool,
    #[serde(default)]
    pub last_active_tab: String,
    pub autostart: String,
    #[serde(default)]
    pub autostart_needs_repair: bool,
    #[serde(default)]
    pub autostart_detail: String,
    pub auto_backup: bool,
    pub backup_webdav: bool,
    pub backup_period_hours: u32,
    pub allow_github_check: bool,
    pub data_dir: String,
    pub settings_revision: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomStepTemplateDto {
    pub id: String,
    pub label: String,
    pub step_type: String,
    #[serde(default)]
    pub param1: String,
    #[serde(default)]
    pub param2: String,
    #[serde(default)]
    pub param3: String,
    #[serde(default)]
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConstructorWindowRectDto {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub z: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConstructorStateDto {
    pub active_preset: String,
    pub layout: String,
    pub presets: HashMap<String, Vec<String>>,
    pub modules: Vec<String>,
    pub minimized: HashMap<String, bool>,
    #[serde(default)]
    pub windows: HashMap<String, ConstructorWindowRectDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CrashLogInfoDto {
    pub exists: bool,
    pub path: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScreenshotResultDto {
    pub saved: bool,
    pub path: String,
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportBundleResultDto {
    pub path: String,
    pub entries_written: usize,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCheckResultDto {
    pub current_version: String,
    pub latest_version: String,
    pub update_available: bool,
    pub release_url: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SmsSyncResultDto {
    pub counters: SmsCountersDto,
    pub messages: Vec<SmsMessageDto>,
    pub added_count: u32,
    pub read_count: u32,
    pub cleared_count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DebugPortDiagnosticDto {
    pub port: String,
    pub source: String,
    pub role: String,
    pub description: String,
    pub vid_pid: String,
    pub open_ms: u64,
    pub probe_ms: u64,
    pub status: String,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DebugEnvironmentDto {
    pub version: String,
    pub os: String,
    pub arch: String,
    pub data_dir: String,
    pub read_only: bool,
    pub read_only_reason: Option<String>,
    pub launch_args: String,
    pub started_minimized: bool,
    pub minimized_to_tray: bool,
    pub tray_ready: bool,
    pub worker_running: bool,
    pub hotplug_active: bool,
    pub autostart_mode: String,
    pub autostart_detail: String,
    pub autostart_needs_repair: bool,
    pub db_sms_count: usize,
    pub db_calls_count: usize,
    pub db_contacts_count: usize,
    pub db_runs_count: usize,
    pub db_tombstones_count: u32,
    pub last_scan_at: String,
    pub last_scan_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PopupAlertDto {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub subtitle: String,
    pub phone: String,
    pub body: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionReportResultDto {
    pub text: String,
    pub entries_count: usize,
    pub marks_count: usize,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DebugTelemetryDto {
    pub resources: ResourceMetricsDto,
    pub subsystems: Vec<SubsystemProfileDto>,
    pub crash_log: CrashLogInfoDto,
    pub env: DebugEnvironmentDto,
    pub port_diagnostics: Vec<DebugPortDiagnosticDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StateSyncEventDto {
    pub modems: Vec<ModemDto>,
    pub active_modem_id: String,
    pub sms_messages: Vec<SmsMessageDto>,
    pub sms_counters: SmsCountersDto,
    pub call_history: Vec<CallHistoryDto>,
    #[serde(default)]
    pub scenario_runs: Vec<ScenarioRunDto>,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CallStateDto {
    pub state: String,
    pub code: i32,
    pub number: String,
    pub active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupEntryDto {
    pub name: String,
    pub kind: String,
    pub size_bytes: u64,
    pub modified: String,
}

fn default_sms_forward_mode() -> String {
    "new_only".to_string()
}

fn default_true() -> bool {
    true
}

fn default_vad_rms_threshold() -> u32 {
    380
}

fn default_vad_max_wait_sec() -> u32 {
    45
}

fn default_delayed_balance_sms_wait_sec() -> u32 {
    120
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutomationConfigDto {
    pub enabled: bool,
    pub forward_sms: bool,
    pub forward_missed_call: bool,
    pub telegram_enabled: bool,
    pub telegram_chat_id: String,
    pub has_telegram_token: bool,
    pub webhook_enabled: bool,
    pub webhook_url: String,
    pub sender_filter: String,
    #[serde(default = "default_sms_forward_mode")]
    pub sms_forward_mode: String,
    #[serde(default = "default_true")]
    pub gateway_use_proxy_fallback: bool,
}

fn default_desktop_mode() -> String {
    "telegram_deeplink".to_string()
}

fn default_desktop_template() -> String {
    "[{modem}] {sender}: {text}".to_string()
}

fn default_desktop_content_mode() -> String {
    "full_text".to_string()
}

fn default_desktop_filter_mode() -> String {
    "ignore".to_string()
}

fn default_desktop_delay_ms() -> u32 {
    600
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DesktopForwardConfigDto {
    pub enabled: bool,
    #[serde(default = "default_desktop_mode")]
    pub mode: String,
    #[serde(default)]
    pub target: String,
    #[serde(default)]
    pub exe_filter: String,
    #[serde(default)]
    pub title_filter: String,
    #[serde(default)]
    pub browser_tab_index: u8,
    #[serde(default)]
    pub auto_send: bool,
    #[serde(default = "default_desktop_template")]
    pub template: String,
    #[serde(default = "default_desktop_content_mode")]
    pub content_mode: String,
    #[serde(default = "default_desktop_filter_mode")]
    pub sender_filter_mode: String,
    #[serde(default)]
    pub sender_filter_list: String,
    #[serde(default = "default_desktop_delay_ms")]
    pub delay_ms: u32,
    #[serde(default)]
    pub last_status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SchedulerConfigDto {
    pub enabled: bool,
    pub time_hhmm: String,
    pub scenario_name: String,
    pub run_on_all_modems: bool,
    pub last_run_date: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BootstrapSnapshotDto {
    pub version: String,
    pub session_id: String,
    pub platform: String,
    pub changelog_md: String,
    pub active_modem_id: String,
    pub modems: Vec<ModemDto>,
    pub net_mode: String,
    pub usb_comp: String,
    pub ras: RasConfigDto,
    pub sms_messages: Vec<SmsMessageDto>,
    pub sms_counters: SmsCountersDto,
    pub ussd_mode: String,
    pub ussd_dcs: String,
    pub ussd_log: Vec<UssdLogDto>,
    pub ussd_presets: Vec<UssdPresetDto>,
    pub call_history: Vec<CallHistoryDto>,
    pub wav_files: Vec<WavFileDto>,
    pub scenario_name: String,
    pub scenario_op: String,
    pub scenario_auto_start: bool,
    pub scenario_continue_on_err: bool,
    pub scenario_steps: Vec<ScenarioStepDto>,
    #[serde(default)]
    pub active_scenario_idx: usize,
    #[serde(default)]
    pub scenarios: Vec<ScenarioItemDto>,
    pub excel_preset: String,
    pub excel_presets: Vec<String>,
    pub excel_cols: Vec<ExcelColumnDto>,
    #[serde(default)]
    pub excel_preset_cols: HashMap<String, Vec<ExcelColumnDto>>,
    #[serde(default)]
    pub scenario_names: Vec<String>,
    pub scenario_runs: Vec<ScenarioRunDto>,
    pub contacts: Vec<ContactDto>,
    pub webdav: WebDavConfigDto,
    pub settings: AppSettingsDto,
    pub constructor_state: ConstructorStateDto,
    pub crash_log: CrashLogInfoDto,
    pub resources: ResourceMetricsDto,
    pub subsystems: Vec<SubsystemProfileDto>,
    #[serde(default)]
    pub read_only_warning: Option<String>,
    #[serde(default)]
    pub task_presets: serde_json::Value,
    #[serde(default)]
    pub at_history: Vec<AtHistoryEntryDto>,
}
