#[cfg(target_os = "windows")]
pub mod windows;

#[cfg(target_os = "linux")]
pub mod linux;

#[cfg(target_os = "android")]
pub mod android;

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
    pub working_set_mb: f32,
    pub private_bytes_mb: f32,
    pub handle_count: u32,
    pub gdi_objects: u32,
    pub user_objects: u32,
}

pub trait PlatformBackend: Send + Sync {
    fn discover_huawei_modems(&self) -> Vec<DiscoveredModemPorts>;
    fn sample_process_metrics(&self) -> ProcessMetrics;
}
