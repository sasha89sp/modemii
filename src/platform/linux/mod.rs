use crate::platform::{DiscoveredModemPorts, PlatformBackend, ProcessMetrics};

pub struct LinuxPlatform;

impl PlatformBackend for LinuxPlatform {
    fn discover_huawei_modems(&self) -> Vec<DiscoveredModemPorts> {
        // Planned: udev /dev/ttyUSB* grouping by parent USB interface
        Vec::new()
    }

    fn sample_process_metrics(&self) -> ProcessMetrics {
        // Planned: /proc/self/statm & /proc/self/fd
        ProcessMetrics::default()
    }
}
