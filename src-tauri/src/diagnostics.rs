use crate::activity::sanitize_log_text;
use crate::automation_outbox::{get_outbox_telemetry, OutboxTelemetrySnapshot};
use crate::com_guard::{
    describe_com_lock_owner, recent_contentions, ComOwnerSlot, LockContentionEvent,
    PortLockRegistry, PortLockSnapshot,
};
use crate::commands::automation::{read_automation_config, read_scheduler_config};
use crate::core_bridge::sample_resources_and_subsystems;
use crate::dto::{
    CrashLogInfoDto, DebugEnvironmentDto, DebugTelemetryDto, SessionReportResultDto, APP_VERSION,
};
use crate::sms_forwarder::read_desktop_forward_config;
use crate::state::AppInnerState;
use chrono::Local;
use huawei_e173_studio::platform::{inspect_autostart_status, AutostartMode};
use std::fs;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Debug, Clone)]
pub struct RuntimeDiagSnapshot {
    pub com_owner: String,
    pub port_locks: Vec<PortLockSnapshot>,
    pub contentions: Vec<LockContentionEvent>,
    pub outbox: OutboxTelemetrySnapshot,
}

pub fn collect_runtime_diag_snapshot(
    com_owner: &ComOwnerSlot,
    port_locks: &PortLockRegistry,
) -> RuntimeDiagSnapshot {
    RuntimeDiagSnapshot {
        com_owner: describe_com_lock_owner(com_owner),
        port_locks: port_locks.snapshot(),
        contentions: recent_contentions(),
        outbox: get_outbox_telemetry(),
    }
}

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

    let db_sms_count = ["inbox", "sent", "drafts", "trash"]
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

/// Builds a complete, sanitized diagnostic report for the current session (or full ring history),
/// without the 500-row UI pagination cap, newest events first.
pub fn build_full_session_report(
    g: &AppInnerState,
    minimized_to_tray: &AtomicBool,
    scope: &str,
    active_tab: &str,
    extra_header: &str,
    runtime_diag: Option<&RuntimeDiagSnapshot>,
) -> SessionReportResultDto {
    let telemetry = build_debug_telemetry(g, minimized_to_tray);
    let (res_metrics, _subs) = sample_resources_and_subsystems(&g.profiler);
    let events = g.activity.all_events_for_report(scope);
    let error_count = events.iter().filter(|e| e.tag == "ERR").count();
    let warn_count = events.iter().filter(|e| e.tag == "WARN").count();
    let uptime_sec = g.activity.session_started_instant.elapsed().as_secs();

    let mut out = String::with_capacity(4096 + events.len() * 96);
    out.push_str(&format!(
        "=== Huawei E173 Studio v{APP_VERSION} — Full Session Debug Report ===\n"
    ));
    out.push_str(&format!(
        "Session: {} | Started: {} | Uptime: {}s\n",
        g.activity.session_id, g.activity.session_started_at, uptime_sec
    ));
    out.push_str(&format!(
        "Exported: {} | Scope: {scope} | ActiveTab: {} | Events: {} | ERR: {error_count} | WARN: {warn_count} | F8_Marks: {}\n",
        Local::now().format("%Y-%m-%d %H:%M:%S.%3f"),
        if active_tab.trim().is_empty() { "—" } else { active_tab.trim() },
        events.len(),
        g.activity.visual_marks.len(),
    ));
    if !extra_header.trim().is_empty() {
        out.push_str(&format!("Note: {}\n", sanitize_log_text(extra_header.trim())));
    }

    // 1. Visual marks (F8)
    out.push_str("\n--- VISUAL MARKS (F8) ---\n");
    if g.activity.visual_marks.is_empty() {
        out.push_str("(нет отметок F8 за эту сессию)\n");
    } else {
        for m in g.activity.visual_marks.iter().rev() {
            out.push_str(&format!(
                "F8 #{} [{}] tab={} modem={} ({}) | {} | file={}\n",
                m.idx, m.ts, m.tab, m.modem_label, m.active_port, m.note, m.path
            ));
        }
    }

    // 2. Environment passport
    out.push_str("\n--- ENVIRONMENT & SUBSYSTEMS ---\n");
    out.push_str(&format!(
        "OS={}/{} | UserData={} | read_only={} ({}) | args=[{}]\n",
        telemetry.env.os,
        telemetry.env.arch,
        telemetry.env.data_dir,
        telemetry.env.read_only,
        telemetry.env.read_only_reason.as_deref().unwrap_or("none"),
        telemetry.env.launch_args
    ));
    let boot_ui_str = g
        .boot_ui_ms
        .map(|ms| format!("{ms}ms"))
        .unwrap_or_else(|| "pending".to_string());
    out.push_str(&format!(
        "started_minimized={} | in_tray={} | ui_ready={} | tray={} | worker={} | hotplug={} | autostart={} ({}, repair={})\n",
        telemetry.env.started_minimized,
        telemetry.env.minimized_to_tray,
        boot_ui_str,
        telemetry.env.tray_ready,
        telemetry.env.worker_running,
        telemetry.env.hotplug_active,
        telemetry.env.autostart_mode,
        telemetry.env.autostart_detail,
        telemetry.env.autostart_needs_repair
    ));
    out.push_str(&format!(
        "SQLite: SMS={} Calls={} Contacts={} Runs={} Tombstones={} | LastScan={} ({}ms)\n",
        telemetry.env.db_sms_count,
        telemetry.env.db_calls_count,
        telemetry.env.db_contacts_count,
        telemetry.env.db_runs_count,
        telemetry.env.db_tombstones_count,
        telemetry.env.last_scan_at,
        telemetry.env.last_scan_ms
    ));

    // 3. Safe settings snapshot (no secrets/PINs/passwords)
    let s = &g.settings;
    out.push_str("\n--- SETTINGS (SANITIZED, NO SECRETS) ---\n");
    out.push_str(&format!(
        "schema=v{} rev={} auto_connect={} baud={} preferred_port='{}' sms_auto_db={} sms_delete_after_db={} auto_pin={} has_saved_pin={}\n",
        s.schema_version, s.settings_revision, s.auto_connect, s.baud_rate, s.preferred_at_port,
        s.auto_sync_sms_on_attach, s.delete_sms_from_modem, s.auto_unlock_sim_pin, !s.sim_pin_obf.is_empty()
    ));
    out.push_str(&format!(
        "tray_on_close={} poll(active/idle/tray/nosim)={}/{}/{}/{}s sms_popup={} popup_corner={} sms_timeout={}s sms_sound={} call_ring={} theme={} sidebar={} log_level={} secret_mode={} remember_preset={} last_preset='{}' profiler={} backup={}/{}h/webdav={} updates={}\n",
        s.minimize_to_tray, s.poll_active_sec, s.poll_idle_sec, s.poll_tray_sec, s.poll_no_sim_sec,
        s.sms_popup_enabled, s.popup_corner, s.sms_popup_timeout_sec, s.sms_sound_enabled, s.call_ringtone_enabled, s.theme_mode,
        s.sidebar_mode, s.log_level, s.secret_mode, s.remember_last_builder_preset, s.last_builder_preset, s.profiler_enabled,
        s.scheduled_backup_enabled, s.scheduled_backup_interval_hours, s.scheduled_backup_upload_webdav,
        s.check_updates_enabled
    ));
    let custom_tpl_count = s
        .extra
        .get("customStepTemplates")
        .and_then(|v| v.as_array())
        .map(|a| a.len())
        .unwrap_or(0);
    let ussd_hist_count = g.db.count_ussd_history();
    let at_hist_count = g.db.count_at_history();
    out.push_str(&format!(
        "vad(rms={}, wait={}s, mute_mic={}) balance_sms_wait={}s balance_opts(cusd_reset={}, ussd_retry={}s, post_call={}s) memory_opts(trim_on_min={}, low_gpu={}) history_db(ussd={}, at={}) offload_retries={} top_bar_pins={} custom_templates={}\n",
        s.vad_rms_threshold,
        s.vad_max_wait_sec,
        s.mute_mic_in_scenario,
        s.delayed_balance_sms_wait_sec,
        s.balance_cusd_reset_before,
        s.balance_ussd_retry_sec,
        s.balance_post_call_cooldown_sec,
        s.trim_memory_on_minimize,
        s.low_gpu_memory_mode,
        ussd_hist_count,
        at_hist_count,
        g.offload_retry_state.len(),
        s.top_bar_preset_ids.len(),
        custom_tpl_count
    ));

    // 4. Modems & SMS offload sessions
    out.push_str("\n--- MODEMS & AUTO-OFFLOAD SESSIONS ---\n");
    if g.modems.is_empty() {
        out.push_str("(нет подключённых модемов)\n");
    } else {
        for m in &g.modems {
            let active_mark = if m.id == g.active_modem_id { "*" } else { " " };
            out.push_str(&format!(
                "{active_mark} {} [id={}] port={} voice={} ras={} online={} op='{}' net='{}' sim='{}' sig={}% ({}dBm, CSQ={}) imei={} imsi={} fw='{}' cardlock='{}'\n",
                m.name, m.id, m.active_port, m.voice_port, m.ras_port, m.online, m.operator,
                m.net_type, m.sim_state, m.signal_pct, m.signal_dbm, m.csq, m.imei, m.imsi, m.firmware, m.cardlock
            ));
        }
    }
    let offloaded: Vec<String> = g
        .auto_offloaded_sessions
        .iter()
        .map(|(imei, imsi)| format!("({imei}, {imsi})"))
        .collect();
    out.push_str(&format!(
        "auto_offloaded_sessions=[{}]\n",
        offloaded.join(", ")
    ));
    let sc = &g.sms_counters;
    out.push_str(&format!(
        "SMS_COUNTERS: SIM={}/{} ME={}/{} DB={} tombstones={} CMTI={} CNMI='{}' CPMS='{}' last='{}'\n",
        sc.sim_used, sc.sim_total, sc.modem_used, sc.modem_total, sc.db_total,
        sc.tombstones_count, sc.cmti_count, sc.cnmi, sc.cpms, sc.last_offload_summary
    ));

    // 4b. Locks, Worker, Voice & Automation Outbox
    out.push_str("\n--- LOCKS, WORKER, VOICE & AUTOMATION OUTBOX ---\n");
    let worker_mode = if telemetry.env.minimized_to_tray {
        "Tray"
    } else if g.modems.is_empty() {
        "Idle"
    } else if g.modems.iter().any(|m| m.online) {
        "Active"
    } else {
        "NoSim"
    };
    let voice_active = g.voice.state.active.load(Ordering::Relaxed);
    let spk_gain = g.voice.state.speaker_gain_pct.load(Ordering::Relaxed);
    let mic_gain = g.voice.state.mic_gain_pct.load(Ordering::Relaxed);
    out.push_str(&format!(
        "WorkerMode={worker_mode} | VoiceActive={voice_active} (spk={spk_gain}%, mic={mic_gain}%) | RAS_Connected={}\n",
        g.ras_connected
    ));

    let auto_cfg = read_automation_config(g);
    let sched_cfg = read_scheduler_config(g);
    out.push_str(&format!(
        "Automation: enabled={} fwd_sms={} mode={} fwd_call={} tg={} (token={}, chat={}) webhook={} proxy_fallback={} filter='{}'\n",
        auto_cfg.enabled,
        auto_cfg.forward_sms,
        auto_cfg.sms_forward_mode,
        auto_cfg.forward_missed_call,
        auto_cfg.telegram_enabled,
        auto_cfg.has_telegram_token,
        !auto_cfg.telegram_chat_id.trim().is_empty(),
        auto_cfg.webhook_enabled,
        auto_cfg.gateway_use_proxy_fallback,
        sanitize_log_text(&auto_cfg.sender_filter),
    ));
    out.push_str(&format!(
        "Scheduler: enabled={} time={} scenario='{}' all_modems={} last_run='{}'\n",
        sched_cfg.enabled,
        sched_cfg.time_hhmm,
        sched_cfg.scenario_name,
        sched_cfg.run_on_all_modems,
        sched_cfg.last_run_date,
    ));
    let df_cfg = read_desktop_forward_config(g);
    out.push_str(&format!(
        "DesktopForward: enabled={} mode={} target_set={} content={} exe='{}' title='{}' tab={} auto_send={} delay={}ms filter=({}, len={}) last='{}'\n",
        df_cfg.enabled,
        df_cfg.mode,
        !df_cfg.target.trim().is_empty(),
        df_cfg.content_mode,
        sanitize_log_text(&df_cfg.exe_filter),
        sanitize_log_text(&df_cfg.title_filter),
        df_cfg.browser_tab_index,
        df_cfg.auto_send,
        df_cfg.delay_ms,
        df_cfg.sender_filter_mode,
        df_cfg.sender_filter_list.trim().len(),
        sanitize_log_text(if df_cfg.last_status.trim().is_empty() {
            "—"
        } else {
            df_cfg.last_status.trim()
        }),
    ));

    if let Some(rt) = runtime_diag {
        let port_lock_str = if rt.port_locks.is_empty() {
            "none".to_string()
        } else {
            rt.port_locks
                .iter()
                .map(|p| format!("{}:{}({}ms)", p.port, p.owner, p.held_ms))
                .collect::<Vec<_>>()
                .join(", ")
        };
        out.push_str(&format!(
            "Locks: com_mutex={} | port_locks=[{port_lock_str}]\n",
            rt.com_owner
        ));
        out.push_str(&format!(
            "Outbox: pending={} sent={} retries={} dropped={} flushing={} | last_ok='{}' | last_err='{}'\n",
            rt.outbox.pending,
            rt.outbox.sent_count,
            rt.outbox.retry_enqueued,
            rt.outbox.dropped_count,
            rt.outbox.flushing,
            rt.outbox.last_ok.as_deref().unwrap_or("—"),
            sanitize_log_text(rt.outbox.last_err.as_deref().unwrap_or("—")),
        ));
        if rt.contentions.is_empty() {
            out.push_str("LockContention(>250ms): none\n");
        } else {
            out.push_str("LockContention(>250ms or timeout, recent):\n");
            for c in rt.contentions.iter().rev().take(12) {
                out.push_str(&format!(
                    "  [{}] target={} req={} held_by='{}' wait={}ms timeout={}\n",
                    c.ts, c.target, c.requester, c.holder, c.waited_ms, c.timed_out
                ));
            }
        }
    }

    // 5. Port diagnostics table
    out.push_str("\n--- COM / PNP DIAGNOSTICS ---\n");
    if telemetry.port_diagnostics.is_empty() {
        out.push_str("(нет данных последнего скана)\n");
    } else {
        for d in &telemetry.port_diagnostics {
            out.push_str(&format!(
                "{} [{}|{}|{}] open={}ms probe={}ms {} :: {}\n",
                d.port, d.source, d.role, d.vid_pid, d.open_ms, d.probe_ms, d.status, d.detail
            ));
        }
    }

    // 5b. Sounds directory listing (UserData/Sounds/)
    let sounds_dir = g.storage.sounds_dir();
    out.push_str(&format!(
        "\n--- SOUNDS DIR ({}) ---\n",
        sounds_dir.to_string_lossy()
    ));
    match fs::read_dir(&sounds_dir) {
        Ok(rd) => {
            let mut files: Vec<(String, u64)> = rd
                .filter_map(Result::ok)
                .filter_map(|e| {
                    let meta = e.metadata().ok()?;
                    if meta.is_file() {
                        Some((e.file_name().to_string_lossy().to_string(), meta.len()))
                    } else {
                        None
                    }
                })
                .collect();
            files.sort_by(|a, b| a.0.cmp(&b.0));
            if files.is_empty() {
                out.push_str("(пусто)\n");
            } else {
                for (name, sz) in files.iter().take(40) {
                    out.push_str(&format!("{name} ({sz} bytes)\n"));
                }
                if files.len() > 40 {
                    out.push_str(&format!("... и ещё {} файлов\n", files.len() - 40));
                }
            }
        }
        Err(_) => out.push_str("(папка отсутствует или недоступна)\n"),
    }

    // 5c. Recent scenario runs (last 8)
    out.push_str("\n--- RECENT SCENARIO RUNS (LAST 8) ---\n");
    match g.db.list_scenario_runs() {
        Ok(runs) if !runs.is_empty() => {
            for r in runs.iter().take(8) {
                let status = r.resolved_status();
                out.push_str(&format!(
                    "[{}] {} | {} | {:.2} -> {:.2} (diff={:+.2}) | {}\n",
                    r.timestamp,
                    sanitize_log_text(&r.scenario_name),
                    sanitize_log_text(&r.modem_label),
                    r.balance_start,
                    r.balance_end,
                    r.balance_diff,
                    status,
                ));
            }
        }
        Ok(_) => out.push_str("(нет выполненных прогонов)\n"),
        Err(e) => out.push_str(&format!("(ошибка чтения scenario_runs: {e:#})\n")),
    }

    // 6. Resources & subsystem profiler
    let ports_summary = if g.modems.is_empty() {
        "Активных COM-портов не найдено".to_string()
    } else {
        g.modems
            .iter()
            .map(|m| format!("{} ({}): {}", m.name, m.active_port, m.sim_state))
            .collect::<Vec<_>>()
            .join("\n")
    };
    let pm = huawei_e173_studio::platform::ProcessMetrics {
        cpu_percent: res_metrics.cpu_total_pct,
        cpu_user_percent: res_metrics.cpu_user_pct,
        cpu_kernel_percent: res_metrics.cpu_kernel_pct,
        cpu_peak_percent: res_metrics.cpu_peak_pct,
        working_set_mb: res_metrics.ram_mb,
        peak_working_set_mb: res_metrics.ram_peak_mb,
        private_bytes_mb: res_metrics.ram_private_mb,
        handle_count: res_metrics.handles,
        gdi_objects: res_metrics.gdi_handles,
        user_objects: res_metrics.user_handles,
    };
    out.push_str("\n--- RESOURCES & PROFILER ---\n");
    out.push_str(&g.profiler.build_diagnostic_report_versioned(&pm, &ports_summary, APP_VERSION));
    out.push('\n');

    // 7. crash.log tail (if exists)
    if telemetry.crash_log.exists {
        out.push_str(&format!(
            "\n--- CRASH.LOG TAIL ({} bytes: {}) ---\n",
            telemetry.crash_log.size_bytes, telemetry.crash_log.path
        ));
        if let Ok(raw) = fs::read_to_string(&telemetry.crash_log.path) {
            let lines: Vec<&str> = raw.lines().collect();
            let start = lines.len().saturating_sub(40);
            for line in &lines[start..] {
                out.push_str(&sanitize_log_text(line));
                out.push('\n');
            }
        }
    }

    // 8. Full event log (newest first)
    out.push_str("\n--- EVENTS (NEWEST FIRST) ---\n");
    for ev in &events {
        let dur = ev
            .duration_ms
            .map(|d| format!(" [{d}ms]"))
            .unwrap_or_default();
        let err = ev
            .error_code
            .as_deref()
            .map(|c| format!(" ({c})"))
            .unwrap_or_default();
        out.push_str(&format!(
            "[{}] {:<5} {:<14} active={} src={}{}{} {}\n",
            ev.ts, ev.tag, ev.source, ev.active_port, ev.source_port, dur, err, ev.message
        ));
    }

    let size_bytes = out.len() as u64;
    SessionReportResultDto {
        text: out,
        entries_count: events.len(),
        marks_count: g.activity.visual_marks.len(),
        size_bytes,
    }
}
