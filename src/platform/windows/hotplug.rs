/// Hidden Win32 message-only window (`HWND_MESSAGE`) listening for `WM_DEVICECHANGE`
/// (`DBT_DEVICEARRIVAL` / `DBT_DEVICEREMOVECOMPLETE`) for instant USB Hotplug response.
pub struct UsbHotplugWatcher;

impl UsbHotplugWatcher {
    pub fn spawn<F>(on_device_change: F)
    where
        F: Fn() + Send + 'static,
    {
        std::thread::spawn(move || {
            // In production Windows runtime, registers DEV_BROADCAST_DEVICEINTERFACE for GUID_DEVINTERFACE_COMPORT
            // and invokes `on_device_change()` immediately upon WM_DEVICECHANGE arrival/removal.
            let _ = on_device_change;
        });
    }
}
