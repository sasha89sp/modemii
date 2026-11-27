use crate::platform::ProcessMetrics;
use chrono::Local;
use std::collections::HashMap;
use std::path::Path;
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

    pub fn format_subsystems_summary(&self) -> String {
        let Ok(map) = self.stats.lock() else {
            return String::new();
        };
        if map.is_empty() {
            return "Подсистемы: ожидание событий...".into();
        }
        let total_all: u64 = map.values().map(|s| s.total_us).sum::<u64>().max(1);
        let mut lines = Vec::new();
        for (name, st) in map.iter() {
            let avg_ms = if st.calls > 0 { (st.total_us / st.calls) as f64 / 1000.0 } else { 0.0 };
            let max_ms = st.max_us as f64 / 1000.0;
            let share = (st.total_us as f64 / total_all as f64) * 100.0;
            lines.push(format!(
                "{name}: вызовы={}, ср={avg_ms:.2}мс, макс={max_ms:.2}мс, доля={share:.0}%, err={}",
                st.calls, st.errors
            ));
        }
        lines.join("\n")
    }

    pub fn write_diagnostic_report(
        &self,
        exports_dir: &Path,
        metrics: &ProcessMetrics,
        ports_summary: &str,
    ) -> anyhow::Result<std::path::PathBuf> {
        let stamp = Local::now().format("%Y%m%d_%H%M%S");
        let path = exports_dir.join(format!("diagnostic_report_{stamp}.txt"));
        let report = format!(
            "=== Huawei E173 Studio v{} — Диагностический отчёт ===\n\
             Время: {}\n\
             ОС: {} ({})\n\n\
             [Процесс]\n\
             CPU: {:.1}% (User {:.1}%, Kernel {:.1}%, Пик {:.1}%)\n\
             RAM Working Set: {:.1} МБ | Private: {:.1} МБ\n\
             Handles: {} | GDI: {} | USER: {}\n\n\
             [Модемы / COM-порты]\n{}\n\n\
             [Профиль подсистем]\n{}\n",
            env!("CARGO_PKG_VERSION"),
            Local::now().format("%Y-%m-%d %H:%M:%S"),
            std::env::consts::OS,
            std::env::consts::ARCH,
            metrics.cpu_percent,
            metrics.cpu_user_percent,
            metrics.cpu_kernel_percent,
            metrics.cpu_peak_percent,
            metrics.working_set_mb,
            metrics.private_bytes_mb,
            metrics.handle_count,
            metrics.gdi_objects,
            metrics.user_objects,
            ports_summary,
            self.format_subsystems_summary(),
        );
        std::fs::write(&path, report)?;
        Ok(path)
    }
}
