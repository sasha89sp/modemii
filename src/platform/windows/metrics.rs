use crate::platform::ProcessMetrics;
use std::sync::{Mutex, OnceLock};
use std::time::Instant;
use windows_sys::Win32::Foundation::HANDLE;
use windows_sys::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessHandleCount};

const GR_GDIOBJECTS: u32 = 0;
const GR_USEROBJECTS: u32 = 1;

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct RawFileTime {
    low: u32,
    high: u32,
}

impl RawFileTime {
    fn to_u64(self) -> u64 {
        ((self.high as u64) << 32) | (self.low as u64)
    }
}

#[link(name = "user32")]
extern "system" {
    fn GetGuiResources(hprocess: HANDLE, uiflags: u32) -> u32;
}

#[link(name = "kernel32")]
extern "system" {
    fn GetProcessTimes(
        hprocess: HANDLE,
        lpcreationtime: *mut RawFileTime,
        lpexittime: *mut RawFileTime,
        lpkerneltime: *mut RawFileTime,
        lpusertime: *mut RawFileTime,
    ) -> i32;
    fn SetProcessWorkingSetSize(
        hprocess: HANDLE,
        dwminimumworkingsetsize: usize,
        dwmaximumworkingsetsize: usize,
    ) -> i32;
}

/// Hints Windows memory manager to trim idle pages from the process Working Set (e.g. on minimize to tray).
pub fn trim_process_working_set() {
    unsafe {
        let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
    }
}

struct CpuSampleState {
    last_instant: Instant,
    last_kernel_100ns: u64,
    last_user_100ns: u64,
    peak_cpu: f32,
}

static CPU_STATE: OnceLock<Mutex<CpuSampleState>> = OnceLock::new();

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

        let mut creation = RawFileTime::default();
        let mut exit = RawFileTime::default();
        let mut kernel = RawFileTime::default();
        let mut user_t = RawFileTime::default();
        let ok = GetProcessTimes(proc_handle, &mut creation, &mut exit, &mut kernel, &mut user_t) != 0;

        let (mut cpu_total, mut cpu_user, mut cpu_kernel, mut cpu_peak) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
        if ok {
            let now = Instant::now();
            let k_now = kernel.to_u64();
            let u_now = user_t.to_u64();
            let cores = std::thread::available_parallelism()
                .map(|n| n.get() as f64)
                .unwrap_or(1.0);

            let state_lock = CPU_STATE.get_or_init(|| {
                Mutex::new(CpuSampleState {
                    last_instant: now,
                    last_kernel_100ns: k_now,
                    last_user_100ns: u_now,
                    peak_cpu: 0.0,
                })
            });

            if let Ok(mut st) = state_lock.lock() {
                let dt_secs = now.duration_since(st.last_instant).as_secs_f64();
                if dt_secs >= 0.05 {
                    let dk = k_now.saturating_sub(st.last_kernel_100ns) as f64 / 10_000_000.0;
                    let du = u_now.saturating_sub(st.last_user_100ns) as f64 / 10_000_000.0;
                    cpu_kernel = ((dk / (dt_secs * cores)) * 100.0).clamp(0.0, 100.0) as f32;
                    cpu_user = ((du / (dt_secs * cores)) * 100.0).clamp(0.0, 100.0) as f32;
                    cpu_total = (cpu_kernel + cpu_user).clamp(0.0, 100.0);
                    if cpu_total > st.peak_cpu {
                        st.peak_cpu = cpu_total;
                    }
                    cpu_peak = st.peak_cpu;
                    st.last_instant = now;
                    st.last_kernel_100ns = k_now;
                    st.last_user_100ns = u_now;
                } else {
                    cpu_peak = st.peak_cpu;
                }
            }
        }

        ProcessMetrics {
            cpu_percent: cpu_total,
            cpu_user_percent: cpu_user,
            cpu_kernel_percent: cpu_kernel,
            cpu_peak_percent: cpu_peak,
            working_set_mb: mem.WorkingSetSize as f32 / (1024.0 * 1024.0),
            peak_working_set_mb: mem.PeakWorkingSetSize as f32 / (1024.0 * 1024.0),
            private_bytes_mb: mem.PrivateUsage as f32 / (1024.0 * 1024.0),
            handle_count: handles,
            gdi_objects: gdi,
            user_objects: user,
        }
    }
}
