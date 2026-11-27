use crate::platform::ProcessMetrics;
use windows_sys::Win32::Foundation::HANDLE;
use windows_sys::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessHandleCount};

const GR_GDIOBJECTS: u32 = 0;
const GR_USEROBJECTS: u32 = 1;

#[link(name = "user32")]
extern "system" {
    fn GetGuiResources(hprocess: HANDLE, uiflags: u32) -> u32;
}

pub fn read_windows_process_metrics() -> ProcessMetrics {
    unsafe {
        let proc_handle = GetCurrentProcess();
        let mut mem: PROCESS_MEMORY_COUNTERS_EX = std::mem::zeroed();
        mem.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
        let _ = GetProcessMemoryInfo(proc_handle, &mut mem as *mut _ as *mut _, mem.cb);

        let mut handles: u32 = 0;
        let _ = GetProcessHandleCount(proc_handle, &mut handles);
        let gdi = GetGuiResources(proc_handle, GR_GDIOBJECTS);
        let user = GetGuiResources(proc_handle, GR_USEROBJECTS);

        ProcessMetrics {
            cpu_percent: 0.0,
            working_set_mb: mem.WorkingSetSize as f32 / (1024.0 * 1024.0),
            private_bytes_mb: mem.PrivateUsage as f32 / (1024.0 * 1024.0),
            handle_count: handles,
            gdi_objects: gdi,
            user_objects: user,
        }
    }
}
