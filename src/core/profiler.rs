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

    /// Analyzes CPU, RAM, handle counts, slow calls (>100ms), and error rates to surface actionable bottlenecks.
    pub fn analyze_bottlenecks(&self, metrics: &ProcessMetrics) -> String {
        let mut findings = Vec::new();
        if metrics.cpu_percent >= 15.0 {
            findings.push(format!(
                "• Высокая загрузка CPU ({:.1}%) — проверьте интервал опроса или активный аудиомост.",
                metrics.cpu_percent
            ));
        }
        if metrics.working_set_mb >= 180.0 || metrics.peak_working_set_mb >= 250.0 {
            findings.push(format!(
                "• Повышенное потребление RAM ({:.1} МБ, пик {:.1} МБ) — проверьте объём логов или число открытых окон.",
                metrics.working_set_mb, metrics.peak_working_set_mb
            ));
        }
        if metrics.handle_count >= 1200 {
            findings.push(format!(
                "• Много Win32 Handles ({}) — возможна утечка дескрипторов COM или потоков.",
                metrics.handle_count
            ));
        }
        if metrics.gdi_objects >= 400 || metrics.user_objects >= 400 {
            findings.push(format!(
                "• Повышено число GDI/USER объектов (GDI: {}, USER: {}).",
                metrics.gdi_objects, metrics.user_objects
            ));
        }

        if let Ok(map) = self.stats.lock() {
            let total_all: u64 = map.values().map(|s| s.total_us).sum::<u64>().max(1);
            for (name, st) in map.iter() {
                let max_ms = st.max_us as f64 / 1000.0;
                let share = (st.total_us as f64 / total_all as f64) * 100.0;
                if st.slow_hits > 0 {
                    findings.push(format!(
                        "• Подсистема {name}: {} медленных вызовов (>100 мс), макс. {max_ms:.1} мс.",
                        st.slow_hits
                    ));
                }
                if st.errors > 0 {
                    findings.push(format!(
                        "• Подсистема {name}: зафиксировано {} ошибок — см. модуль «Отладка».",
                        st.errors
                    ));
                }
                if share >= 65.0 && st.calls >= 3 {
                    findings.push(format!(
                        "• Основная нагрузка приходится на {name} ({share:.0}% времени подсистем)."
                    ));
                }
            }
        }

        if findings.is_empty() {
            "Узких мест не обнаружено — нагрузка в пределах нормы.".into()
        } else {
            findings.join("\n")
        }
    }

    pub fn build_diagnostic_report(&self, metrics: &ProcessMetrics, ports_summary: &str) -> String {
        self.build_diagnostic_report_versioned(metrics, ports_summary, env!("CARGO_PKG_VERSION"))
    }

    pub fn build_diagnostic_report_versioned(
        &self,
        metrics: &ProcessMetrics,
        ports_summary: &str,
        app_version: &str,
    ) -> String {
        format!(
            "=== Huawei E173 Studio v{} (сборка {}) — Диагностический отчёт ===\n\
             Время: {}\n\
             ОС: {} ({})\n\n\
             [Процесс]\n\
             CPU: {:.1}% (User {:.1}%, Kernel {:.1}%, Пик {:.1}%)\n\
             RAM Working Set: {:.1} МБ | Private: {:.1} МБ | Пик RAM: {:.1} МБ\n\
             Handles: {} | GDI: {} | USER: {}\n\n\
             [Модемы / COM-порты]\n{}\n\n\
             [Профиль подсистем]\n{}\n\n\
             [Анализатор узких мест]\n{}\n",
            app_version,
            env!("BUILD_DATE"),
            Local::now().format("%Y-%m-%d %H:%M:%S"),
            std::env::consts::OS,
            std::env::consts::ARCH,
            metrics.cpu_percent,
            metrics.cpu_user_percent,
            metrics.cpu_kernel_percent,
            metrics.cpu_peak_percent,
            metrics.working_set_mb,
            metrics.private_bytes_mb,
            metrics.peak_working_set_mb,
            metrics.handle_count,
            metrics.gdi_objects,
            metrics.user_objects,
            ports_summary,
            self.format_subsystems_summary(),
            self.analyze_bottlenecks(metrics),
        )
    }

    pub fn write_diagnostic_report(
        &self,
        exports_dir: &Path,
        metrics: &ProcessMetrics,
        ports_summary: &str,
    ) -> anyhow::Result<std::path::PathBuf> {
        let stamp = Local::now().format("%Y%m%d_%H%M%S");
        let path = exports_dir.join(format!("diagnostic_report_{stamp}.txt"));
        let report = self.build_diagnostic_report(metrics, ports_summary);
        std::fs::write(&path, report)?;
        Ok(path)
    }
}
