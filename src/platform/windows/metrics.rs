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
    fn CreateToolhelp32Snapshot(dwflags: u32, th32processid: u32) -> HANDLE;
    fn Process32FirstW(hsnapshot: HANDLE, lppe: *mut PROCESSENTRY32W) -> i32;
    fn Process32NextW(hsnapshot: HANDLE, lppe: *mut PROCESSENTRY32W) -> i32;
    fn OpenProcess(dwdesiredaccess: u32, binherithandle: i32, dwprocessid: u32) -> HANDLE;
    fn CloseHandle(hobject: HANDLE) -> i32;
    fn GetCurrentProcessId() -> u32;
}

const TH32CS_SNAPPROCESS: u32 = 0x00000002;
const PROCESS_SET_QUOTA: u32 = 0x0100;

#[repr(C)]
struct PROCESSENTRY32W {
    dw_size: u32,
    cnt_usage: u32,
    th32_process_id: u32,
    th32_default_heap_id: usize,
    th32_module_id: u32,
    cnt_threads: u32,
    th32_parent_process_id: u32,
    pc_pri_class_base: i32,
    dw_flags: u32,
    sz_exe_file: [u16; 260],
}

/// Hints Windows memory manager to trim idle pages from the process Working Set
/// for the current process and all its child/descendant processes (e.g. WebView2).
/// Returns the number of successfully trimmed processes.
pub fn trim_process_working_set() -> usize {
    let mut trimmed_count = 0usize;
    unsafe {
        // 1) Trim current process (HuaweiE173Studio.exe)
        if SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX) != 0 {
            trimmed_count += 1;
        }

        // 2) Find all descendant processes (msedgewebview2.exe browser, GPU, renderer, etc.)
        let my_pid = GetCurrentProcessId();
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if !snapshot.is_null() && snapshot != (usize::MAX as HANDLE) {
            let mut entries: Vec<(u32, u32)> = Vec::new();
            let mut pe: PROCESSENTRY32W = std::mem::zeroed();
            pe.dw_size = std::mem::size_of::<PROCESSENTRY32W>() as u32;

            if Process32FirstW(snapshot, &mut pe) != 0 {
                loop {
                    entries.push((pe.th32_process_id, pe.th32_parent_process_id));
                    if Process32NextW(snapshot, &mut pe) == 0 {
                        break;
                    }
                }
            }
            let _ = CloseHandle(snapshot);

            // Collect all descendants recursively via BFS
            let mut target_pids = std::collections::HashSet::new();
            let mut queue = vec![my_pid];
            while let Some(parent) = queue.pop() {
                for &(pid, ppid) in &entries {
                    if ppid == parent && target_pids.insert(pid) {
                        queue.push(pid);
                    }
                }
            }

            // Trim every descendant
            for pid in target_pids {
                let h_proc = OpenProcess(PROCESS_SET_QUOTA, 0, pid);
                if !h_proc.is_null() {
                    if SetProcessWorkingSetSize(h_proc, usize::MAX, usize::MAX) != 0 {
                        trimmed_count += 1;
                    }
                    let _ = CloseHandle(h_proc);
                }
            }
        }
    }
    trimmed_count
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
