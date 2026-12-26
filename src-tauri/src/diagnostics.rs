use crate::core_bridge::sample_resources_and_subsystems;
use crate::dto::{
    CrashLogInfoDto, DebugEnvironmentDto, DebugTelemetryDto, APP_VERSION,
};
use crate::state::AppInnerState;
use huawei_e173_studio::platform::{inspect_autostart_status, AutostartMode};
use std::fs;
use std::sync::atomic::{AtomicBool, Ordering};

pub fn build_debug_telemetry(
    g: &AppInnerState,
    minimized_to_tray: &AtomicBool,
) -> DebugTelemetryDto {
    let (resources, subsystems) = sample_resources_and_subsystems(&g.profiler);
    let crash_path = g.storage.crash_log_path();
    let (crash_exists, crash_size) = match fs::metadata(&crash_path) {
        Ok(m) => (true, m.len()),
        Err(_) => (false, 0),
    };

    let (autostart_mode, autostart_needs_repair, autostart_detail) = inspect_autostart_status();
    let autostart_str = match autostart_mode {
        AutostartMode::Disabled => "Выкл".to_string(),
        AutostartMode::RegistryRun => "Реестр HKCU".to_string(),
        AutostartMode::StartupShortcut => "Ярлык Startup".to_string(),
    };

    let db_sms_count = ["inbox", "sent", "trash"]
        .iter()
        .map(|f| g.db.list_sms(f).map(|v| v.len()).unwrap_or(0))
        .sum();
    let db_calls_count = g.db.list_calls().map(|v| v.len()).unwrap_or(0);
    let db_contacts_count = g.db.list_contacts().map(|v| v.len()).unwrap_or(0);
    let db_runs_count = g.db.list_scenario_runs().map(|v| v.len()).unwrap_or(0);
    let db_tombstones_count = g.db.tombstone_count().max(0) as u32;

    let env = DebugEnvironmentDto {
        version: APP_VERSION.to_string(),
        os: std::env::consts::OS.to_string(),
        arch: std::env::consts::ARCH.to_string(),
        data_dir: g.storage.root_dir().to_string_lossy().to_string(),
        read_only: g.storage.is_read_only(),
        read_only_reason: g.read_only_warning.clone(),
        launch_args: if g.launch_args.is_empty() {
            "нет".into()
        } else {
            g.launch_args.clone()
        },
        started_minimized: g.started_minimized,
        minimized_to_tray: minimized_to_tray.load(Ordering::Relaxed),
        tray_ready: g.tray_ready,
        worker_running: g.worker_running,
        hotplug_active: g.hotplug_active,
        autostart_mode: autostart_str,
        autostart_detail,
        autostart_needs_repair,
        db_sms_count,
        db_calls_count,
        db_contacts_count,
        db_runs_count,
        db_tombstones_count,
        last_scan_at: g.last_scan_at.clone(),
        last_scan_ms: g.last_scan_ms,
    };

    DebugTelemetryDto {
        resources,
        subsystems,
        crash_log: CrashLogInfoDto {
            exists: crash_exists,
            path: crash_path.to_string_lossy().to_string(),
            size_bytes: crash_size,
        },
        env,
        port_diagnostics: g.last_scan_diagnostics.clone(),
    }
}
