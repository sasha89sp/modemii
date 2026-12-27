pub mod alerts;
pub mod autostart;
pub mod desktop_forward;
pub mod hotplug;
pub mod metrics;
pub mod monitors;
pub mod ras;
pub mod serial_pnp;
pub mod single_instance;
pub mod theme;
#[cfg(feature = "ui")]
pub mod tray;

use crate::platform::{DiscoveredModemPorts, PlatformBackend, ProcessMetrics};

pub struct WindowsPlatform;

impl PlatformBackend for WindowsPlatform {
    fn discover_huawei_modems(&self) -> Vec<DiscoveredModemPorts> {
        serial_pnp::enumerate_grouped_huawei_ports()
    }

    fn sample_process_metrics(&self) -> ProcessMetrics {
        metrics::read_windows_process_metrics()
    }
}
