use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;

#[derive(Debug, Clone, Default)]
pub struct SubsystemStats {
    pub calls: u64,
    pub total_us: u64,
    pub max_us: u64,
    pub slow_hits: u64,
    pub errors: u64,
}

pub struct Profiler {
    enabled: AtomicBool,
    stats: Mutex<HashMap<&'static str, SubsystemStats>>,
}

impl Default for Profiler {
    fn default() -> Self {
        Self {
            enabled: AtomicBool::new(false),
            stats: Mutex::new(HashMap::new()),
        }
    }
}

impl Profiler {
    pub fn set_enabled(&self, on: bool) {
        self.enabled.store(on, Ordering::Relaxed);
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled.load(Ordering::Relaxed)
    }

    /// Zero-cost no-op when disabled.
    pub fn record(&self, subsystem: &'static str, elapsed: Duration, errored: bool) {
        if !self.is_enabled() {
            return;
        }
        let us = elapsed.as_micros() as u64;
        if let Ok(mut map) = self.stats.lock() {
            let entry = map.entry(subsystem).or_default();
            entry.calls += 1;
            entry.total_us += us;
            entry.max_us = entry.max_us.max(us);
            if us > 100_000 {
                entry.slow_hits += 1;
            }
            if errored {
                entry.errors += 1;
            }
        }
    }

    pub fn export_report(&self) -> String {
        let mut out = String::from("=== Huawei E173 Studio Diagnostic Report ===\n");
        if let Ok(map) = self.stats.lock() {
            for (name, st) in map.iter() {
                let avg = if st.calls > 0 { st.total_us / st.calls } else { 0 };
                out.push_str(&format!(
                    "{name}: calls={}, avg={}us, max={}us, slow={}, err={}\n",
                    st.calls, avg, st.max_us, st.slow_hits, st.errors
                ));
            }
        }
        out
    }
}
