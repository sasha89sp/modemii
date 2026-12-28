#[cfg(target_os = "windows")]
pub mod windows;

use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct DiscoveredModemPorts {
    pub parent_id: String,
    pub pc_ui_port: Option<String>,
    pub voice_app_port: Option<String>,
    pub modem_ras_port: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct ProcessMetrics {
    pub cpu_percent: f32,
    pub cpu_user_percent: f32,
    pub cpu_kernel_percent: f32,
    pub cpu_peak_percent: f32,
    pub working_set_mb: f32,
    pub peak_working_set_mb: f32,
    pub private_bytes_mb: f32,
    pub handle_count: u32,
    pub gdi_objects: u32,
    pub user_objects: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SystemColorScheme {
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutostartMode {
    Disabled,
    RegistryRun,
    StartupShortcut,
}

/// Platform abstraction traits designed for future Linux / Android / macOS ports.
pub trait PathsProvider: Send + Sync {
    fn default_data_dir(&self) -> PathBuf;
}

pub trait TrayService {
    fn is_supported(&self) -> bool;
}

pub trait SingleInstance: Send {
    fn is_primary(&self) -> bool;
}

pub trait ProcessMetricsProvider: Send + Sync {
    fn sample(&self) -> ProcessMetrics;
}

pub trait Autostart: Send + Sync {
    fn current_mode(&self) -> AutostartMode;
    fn apply(&self, mode: AutostartMode, exe_path: &std::path::Path) -> anyhow::Result<()>;
}

pub trait SystemTheme: Send + Sync {
    fn current_scheme(&self) -> SystemColorScheme;
}

pub trait PlatformBackend: Send + Sync {
    fn discover_huawei_modems(&self) -> Vec<DiscoveredModemPorts>;
    fn sample_process_metrics(&self) -> ProcessMetrics;
}

pub fn play_alert_beep() {
    #[cfg(target_os = "windows")]
    windows::alerts::play_alert_beep();
}

pub fn copy_to_clipboard(text: &str) -> anyhow::Result<()> {
    #[cfg(target_os = "windows")]
    {
        windows::alerts::copy_text_to_clipboard(text)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = text;
        Err(anyhow::anyhow!("Буфер обмена доступен в сборке Windows"))
    }
}

pub fn read_from_clipboard() -> anyhow::Result<String> {
    #[cfg(target_os = "windows")]
    {
        windows::alerts::read_text_from_clipboard()
    }
    #[cfg(not(target_os = "windows"))]
    {
        Err(anyhow::anyhow!("Буфер обмена доступен в сборке Windows"))
    }
}

pub fn pick_wav_file() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        windows::alerts::pick_wav_file_dialog()
    }
    #[cfg(not(target_os = "windows"))]
    {
        None
    }
}

/// Validates saved window coordinates against currently connected displays; returns safe fallback if off-screen.
pub fn ensure_window_on_visible_monitor(x: i32, y: i32, w: u32, h: u32) -> (i32, i32) {
    #[cfg(target_os = "windows")]
    {
        windows::monitors::ensure_visible_on_monitor(x, y, w, h)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (w, h);
        if (-10_000..=10_000).contains(&x) && (-10_000..=10_000).contains(&y) {
            (x, y)
        } else {
            (80, 60)
        }
    }
}

pub fn read_system_color_scheme() -> SystemColorScheme {
    #[cfg(target_os = "windows")]
    {
        windows::theme::read_system_color_scheme()
    }
    #[cfg(not(target_os = "windows"))]
    {
        SystemColorScheme::Dark
    }
}

pub fn read_system_accent_rgb() -> Option<(u8, u8, u8)> {
    #[cfg(target_os = "windows")]
    {
        windows::theme::read_system_accent_rgb()
    }
    #[cfg(not(target_os = "windows"))]
    {
        None
    }
}

pub fn inspect_autostart_status() -> (AutostartMode, bool, String) {
    #[cfg(target_os = "windows")]
    {
        let st = windows::autostart::inspect_autostart();
        (st.mode, st.needs_repair, st.detail)
    }
    #[cfg(not(target_os = "windows"))]
    {
        (
            AutostartMode::Disabled,
            false,
            "Автозапуск доступен в сборке Windows".into(),
        )
    }
}

pub fn apply_autostart_mode(mode: AutostartMode) -> anyhow::Result<(AutostartMode, bool, String)> {
    #[cfg(target_os = "windows")]
    {
        let st = windows::autostart::apply_autostart(mode)?;
        Ok((st.mode, st.needs_repair, st.detail))
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = mode;
        Err(anyhow::anyhow!("Автозапуск доступен в сборке Windows"))
    }
}

pub fn trim_process_working_set() -> usize {
    #[cfg(target_os = "windows")]
    {
        windows::metrics::trim_process_working_set()
    }
    #[cfg(not(target_os = "windows"))]
    {
        0
    }
}

pub fn restart_huawei_usb_device(com_port: Option<&str>) -> anyhow::Result<String> {
    #[cfg(target_os = "windows")]
    {
        windows::serial_pnp::restart_huawei_usb_device(com_port)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = com_port;
        Err(anyhow::anyhow!("Сброс USB через PnP доступен в сборке Windows"))
    }
}

#[derive(Debug, Clone)]
pub struct DesktopForwardRequest {
    pub mode: String,
    pub target: String,
    pub exe_filter: String,
    pub title_filter: String,
    pub browser_tab_index: u8,
    pub auto_send: bool,
    pub delay_ms: u32,
    pub text: String,
}

pub fn execute_desktop_forward(req: &DesktopForwardRequest) -> anyhow::Result<String> {
    #[cfg(target_os = "windows")]
    {
        windows::desktop_forward::execute_desktop_forward(req)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = req;
        Err(anyhow::anyhow!("Автопересылка через буфер/окна (SendInput) доступна в сборке Windows"))
    }
}
