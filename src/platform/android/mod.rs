use crate::platform::{DiscoveredModemPorts, PlatformBackend, ProcessMetrics};

pub struct AndroidPlatform;

impl PlatformBackend for AndroidPlatform {
    fn discover_huawei_modems(&self) -> Vec<DiscoveredModemPorts> {
        // Planned: Android USB Host API (UsbManager) bridge via JNI
        Vec::new()
    }

    fn sample_process_metrics(&self) -> ProcessMetrics {
        ProcessMetrics::default()
    }
}
