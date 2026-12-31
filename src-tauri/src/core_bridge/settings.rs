use crate::dto::{
    AppSettingsDto, ConstructorStateDto, ConstructorWindowRectDto, CustomStepTemplateDto,
    ResourceMetricsDto, SubsystemProfileDto, UssdPresetDto, WavFileDto, WebDavConfigDto,
};
use huawei_e173_studio::core::profiler::Profiler;
use huawei_e173_studio::core::secrets::SecretMode;
use huawei_e173_studio::core::storage::{AppSettings, BuilderModuleConfig, BuilderPresetConfig};
use huawei_e173_studio::core::voice_service::VoiceService;
use huawei_e173_studio::platform::AutostartMode;
use std::collections::HashMap;
use std::path::Path;

pub fn app_settings_to_dto(
    s: &AppSettings,
    data_dir: &Path,
    autostart_mode: AutostartMode,
    autostart_needs_repair: bool,
    autostart_detail: String,
) -> AppSettingsDto {
    let autostart = match autostart_mode {
        AutostartMode::Disabled => "Выкл".to_string(),
        AutostartMode::RegistryRun => "Реестр HKCU".to_string(),
        AutostartMode::StartupShortcut => "Ярлык Startup".to_string(),
    };
    let secret_mode = if SecretMode::from_str_mode(&s.secret_mode) == SecretMode::MasterPassword {
        "Argon2 + ChaCha20".to_string()
    } else {
        "Windows DPAPI".to_string()
    };
    let sidebar_mode = match s.sidebar_mode.as_str() {
        "icons" => "icons".to_string(),
        "hidden" => "hidden".to_string(),
        _ => "full".to_string(),
    };
    let custom_step_templates = s
        .extra
        .get("customStepTemplates")
        .and_then(|v| serde_json::from_value::<Vec<CustomStepTemplateDto>>(v.clone()).ok())
        .unwrap_or_default();
    AppSettingsDto {
        theme: s.theme_mode.clone(),
        lang: s.language.clone(),
        log_level: s.log_level.to_ascii_uppercase(),
        auto_connect: s.auto_connect,
        sms_sound: s.sms_sound_enabled,
        sms_popup: s.sms_popup_enabled,
        sms_auto_db: s.auto_sync_sms_on_attach,
        sms_delete_after_db: s.delete_sms_from_modem,
        call_popup: s.call_ringtone_enabled,
        baud: s.baud_rate.to_string(),
        manual_port: s.preferred_at_port.clone(),
        auto_pin: s.auto_unlock_sim_pin,
        has_saved_pin: !s.sim_pin_obf.is_empty(),
        sms_sound_file: if s.sms_sound_file.is_empty() {
            "Системный звук Windows".into()
        } else {
            s.sms_sound_file.clone()
        },
        ring_sound_file: if s.call_ringtone_file.is_empty() {
            "Системный звук Windows".into()
        } else {
            s.call_ringtone_file.clone()
        },
        sms_vol: s.sms_sound_volume,
        ring_vol: s.call_ringtone_volume,
        int_active: s.poll_active_sec as u32,
        int_idle: s.poll_idle_sec as u32,
        int_tray: s.poll_tray_sec as u32,
        int_no_sim: s.poll_no_sim_sec as u32,
        sidebar_mode,
        mobile_bottom_bar: s.mobile_bottom_bar,
        mobile_status_bar_pos: s.mobile_status_bar_pos.clone(),
        status_bar_buttons: s.status_bar_buttons.clone(),
        top_bar_preset_ids: s.top_bar_preset_ids.clone(),
        custom_step_templates,
        vad_rms_threshold: s.vad_rms_threshold.clamp(80, 5000),
        vad_max_wait_sec: s.vad_max_wait_sec.clamp(5, 300),
        mute_mic_in_scenario: s.mute_mic_in_scenario,
        delayed_balance_sms_wait_sec: s.delayed_balance_sms_wait_sec.min(600),
        balance_cusd_reset_before: s.balance_cusd_reset_before,
        balance_ussd_retry_sec: s.balance_ussd_retry_sec.min(60),
        balance_post_call_cooldown_sec: s.balance_post_call_cooldown_sec.min(60),
        trim_memory_on_minimize: s.trim_memory_on_minimize,
        low_gpu_memory_mode: s.low_gpu_memory_mode,
        tray_on_close: s.minimize_to_tray,
        secret_mode,
        popup_corner: if s.popup_corner.is_empty() {
            "bottom-right".into()
        } else {
            s.popup_corner.clone()
        },
        sms_popup_timeout_sec: if s.sms_popup_timeout_sec == 0 {
            10
        } else {
            s.sms_popup_timeout_sec
        },
        remember_last_builder_preset: s.remember_last_builder_preset,
        remember_window_state: s.remember_window_state,
        last_active_tab: if s.last_active_tab.trim().is_empty() {
            "modem".into()
        } else {
            s.last_active_tab.clone()
        },
        autostart,
        autostart_needs_repair,
        autostart_detail,
        auto_backup: s.scheduled_backup_enabled,
        backup_webdav: s.scheduled_backup_upload_webdav,
        backup_period_hours: s.scheduled_backup_interval_hours,
        allow_github_check: s.check_updates_enabled,
        data_dir: data_dir.to_string_lossy().to_string(),
        settings_revision: s.settings_revision,
    }
}

pub fn apply_dto_to_app_settings(s: &mut AppSettings, dto: &AppSettingsDto) {
    s.theme_mode = dto.theme.clone();
    s.dark_theme = dto.theme != "light";
    s.language = dto.lang.clone();
    s.log_level = dto.log_level.to_ascii_lowercase();
    s.auto_connect = dto.auto_connect;
    s.sms_sound_enabled = dto.sms_sound;
    s.sms_popup_enabled = dto.sms_popup;
    s.auto_sync_sms_on_attach = dto.sms_auto_db;
    s.delete_sms_from_modem = dto.sms_delete_after_db;
    s.call_ringtone_enabled = dto.call_popup;
    if let Ok(b) = dto.baud.trim().parse::<u32>() {
        s.baud_rate = b;
    }
    s.preferred_at_port = dto.manual_port.trim().to_string();
    s.auto_unlock_sim_pin = dto.auto_pin;
    s.sms_sound_file = if dto.sms_sound_file == "Системный звук Windows" {
        String::new()
    } else {
        dto.sms_sound_file.clone()
    };
    s.call_ringtone_file = if dto.ring_sound_file == "Системный звук Windows" {
        String::new()
    } else {
        dto.ring_sound_file.clone()
    };
    s.sms_sound_volume = dto.sms_vol.min(100);
    s.call_ringtone_volume = dto.ring_vol.min(100);
    s.poll_active_sec = dto.int_active.max(2) as u64;
    s.poll_idle_sec = dto.int_idle.max(5) as u64;
    s.poll_tray_sec = dto.int_tray.max(10) as u64;
    s.poll_no_sim_sec = dto.int_no_sim.max(10) as u64;
    s.sidebar_mode = match dto.sidebar_mode.as_str() {
        "icons" => "icons".into(),
        "hidden" => "hidden".into(),
        _ => "expanded".into(),
    };
    s.mobile_bottom_bar = dto.mobile_bottom_bar;
    s.mobile_status_bar_pos = dto.mobile_status_bar_pos.clone();
    s.status_bar_buttons = dto.status_bar_buttons.clone();
    s.top_bar_preset_ids = dto.top_bar_preset_ids.clone();
    if let Ok(val) = serde_json::to_value(&dto.custom_step_templates) {
        s.extra.insert("customStepTemplates".into(), val);
    }
    s.vad_rms_threshold = dto.vad_rms_threshold.clamp(80, 5000);
    s.vad_max_wait_sec = dto.vad_max_wait_sec.clamp(5, 300);
    s.mute_mic_in_scenario = dto.mute_mic_in_scenario;
    s.delayed_balance_sms_wait_sec = dto.delayed_balance_sms_wait_sec.min(600);
    s.balance_cusd_reset_before = dto.balance_cusd_reset_before;
    s.balance_ussd_retry_sec = dto.balance_ussd_retry_sec.min(60);
    s.balance_post_call_cooldown_sec = dto.balance_post_call_cooldown_sec.min(60);
    s.trim_memory_on_minimize = dto.trim_memory_on_minimize;
    s.low_gpu_memory_mode = dto.low_gpu_memory_mode;
    s.minimize_to_tray = dto.tray_on_close;
    s.secret_mode = if dto.secret_mode.to_ascii_lowercase().contains("argon")
        || dto.secret_mode.eq_ignore_ascii_case("master_password")
    {
        SecretMode::MasterPassword.as_str().to_string()
    } else {
        SecretMode::Dpapi.as_str().to_string()
    };
    if !dto.popup_corner.trim().is_empty() {
        s.popup_corner = dto.popup_corner.trim().to_string();
    }
    if dto.sms_popup_timeout_sec >= 3 {
        s.sms_popup_timeout_sec = dto.sms_popup_timeout_sec.min(120);
    }
    s.remember_last_builder_preset = dto.remember_last_builder_preset;
    s.remember_window_state = dto.remember_window_state;
    if !dto.last_active_tab.trim().is_empty() {
        s.last_active_tab = dto.last_active_tab.trim().to_string();
    }
    s.scheduled_backup_enabled = dto.auto_backup;
    s.scheduled_backup_upload_webdav = dto.backup_webdav;
    s.scheduled_backup_interval_hours = dto.backup_period_hours.max(1);
    s.check_updates_enabled = dto.allow_github_check;
    s.settings_revision = s.settings_revision.saturating_add(1);
    s.updated_at = chrono::Local::now().to_rfc3339();
}

pub fn ussd_presets_from_settings(s: &AppSettings) -> Vec<UssdPresetDto> {
    let last_runs = s
        .extra
        .get("ussdPresetLastRun")
        .and_then(|v| v.as_object());
    s.saved_ussd
        .iter()
        .enumerate()
        .map(|(i, u)| {
            let last_run_at = last_runs
                .and_then(|m| m.get(u.code.trim()))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            UssdPresetDto {
                id: format!("u{}", i + 1),
                code: u.code.clone(),
                title: u.name.clone(),
                dcs: format!("DCS {}", u.dcs),
                checked: u.enabled,
                last_run_at,
            }
        })
        .collect()
}

pub fn webdav_dto_from_settings(s: &AppSettings) -> WebDavConfigDto {
    let provider = if s.webdav_url.contains("mail.ru") {
        "Mail.ru Облако"
    } else if s.webdav_url.contains("yandex") {
        "Яндекс Диск"
    } else {
        "Свой WebDAV"
    };
    let configured = !s.webdav_url.trim().is_empty() && !s.webdav_user.trim().is_empty();
    WebDavConfigDto {
        provider: provider.into(),
        url: s.webdav_url.clone(),
        folder: s.webdav_remote_dir.clone(),
        user: s.webdav_user.clone(),
        pass: String::new(),
        sync_db: s.webdav_include_db,
        auto_sync: s.webdav_auto_sync,
        status: if configured { "настроен" } else { "не настроен" }.into(),
    }
}

fn to_ui_mod_id(core_id: &str) -> String {
    match core_id {
        "network" => "modem".into(),
        "terminal" => "at".into(),
        other => other.into(),
    }
}

fn to_core_mod_id(ui_id: &str) -> &str {
    match ui_id {
        "modem" => "network",
        "at" => "terminal",
        other => other,
    }
}

pub fn constructor_state_from_settings(s: &AppSettings) -> ConstructorStateDto {
    let mut presets: HashMap<String, Vec<String>> = HashMap::new();
    for bp in &s.builder_presets {
        let mut mods: Vec<String> = bp
            .modules
            .iter()
            .filter(|m| m.enabled)
            .map(|m| to_ui_mod_id(&m.id))
            .collect();
        if mods.is_empty() {
            mods = vec!["modem".into(), "sms".into()];
        }
        presets.insert(bp.name.clone(), mods);
    }
    let active_preset = if s.remember_last_builder_preset
        && !s.last_builder_preset.trim().is_empty()
        && presets.contains_key(&s.last_builder_preset)
    {
        s.last_builder_preset.clone()
    } else {
        s.builder_presets
            .first()
            .map(|p| p.name.clone())
            .unwrap_or_else(|| "Оператор".into())
    };
    let modules = presets
        .get(&active_preset)
        .cloned()
        .unwrap_or_else(|| vec!["modem".into(), "ussd".into(), "sms".into(), "calls".into()]);

    let mut minimized = HashMap::new();
    let mut windows = HashMap::new();
    if let Some(active_bp) = s
        .builder_presets
        .iter()
        .find(|p| p.name == active_preset)
        .or_else(|| s.builder_presets.first())
    {
        for (idx, m) in active_bp.modules.iter().filter(|m| m.enabled).enumerate() {
            let ui_id = to_ui_mod_id(&m.id);
            if m.minimized {
                minimized.insert(ui_id.clone(), true);
            }
            let x = if m.x > 0 { m.x } else { ((idx % 2) * 520 + 16) as i32 };
            let y = if m.y > 0 { m.y } else { ((idx / 2) * 410 + 16) as i32 };
            let w = if m.width >= 320 { m.width } else { 500 };
            let h = if m.height >= 220 { m.height } else { 390 };
            let z = if m.z_order > 0 { m.z_order } else { (idx + 1) as i32 };
            windows.insert(ui_id, ConstructorWindowRectDto { x, y, w, h, z });
        }
    }

    ConstructorStateDto {
        active_preset,
        layout: "freeform".into(),
        presets,
        modules,
        minimized,
        windows,
    }
}

pub fn save_constructor_state_to_settings(s: &mut AppSettings, state: &ConstructorStateDto) {
    s.builder_presets.clear();
    let mut ordered_names: Vec<String> = state.presets.keys().cloned().collect();
    ordered_names.sort_by_key(|n| if n == &state.active_preset { 0 } else { 1 });

    for name in ordered_names {
        let Some(mods) = state.presets.get(&name) else {
            continue;
        };
        let is_active = name == state.active_preset;
        let effective_mods = if is_active { &state.modules } else { mods };
        let modules = effective_mods
            .iter()
            .enumerate()
            .map(|(idx, id)| {
                let core_id = to_core_mod_id(id);
                let rect = if is_active { state.windows.get(id) } else { None };
                let x = rect.map(|r| r.x.max(8)).unwrap_or(((idx % 2) * 520 + 16) as i32);
                let y = rect.map(|r| r.y.max(8)).unwrap_or(((idx / 2) * 410 + 16) as i32);
                let w = rect.map(|r| r.w.max(320)).unwrap_or(500);
                let h = rect.map(|r| r.h.max(220)).unwrap_or(390);
                let z = rect.map(|r| r.z.max(1)).unwrap_or((idx + 1) as i32);
                let mut cfg = BuilderModuleConfig::with_rect(core_id, true, 2, x, y, w, h, z);
                cfg.minimized = is_active && state.minimized.get(id).copied().unwrap_or(false);
                cfg
            })
            .collect();
        s.builder_presets.push(BuilderPresetConfig { name, modules });
    }
    if s.builder_presets.is_empty() {
        s.builder_presets.push(BuilderPresetConfig {
            name: state.active_preset.clone(),
            modules: Vec::new(),
        });
    }
    s.last_builder_preset = state.active_preset.clone();
    s.settings_revision = s.settings_revision.saturating_add(1);
    s.updated_at = chrono::Local::now().to_rfc3339();
}

pub fn scan_wav_files(sounds_dir: &Path) -> Vec<WavFileDto> {
    VoiceService::list_wav_files(sounds_dir)
        .into_iter()
        .map(|name| {
            let path = sounds_dir.join(&name);
            let size_bytes = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            let pcm_bytes = size_bytes.saturating_sub(44);
            let duration_sec = (pcm_bytes as f32 / 16_000.0).max(0.0);
            WavFileDto {
                name,
                meta: format!("8 кГц · 16-бит моно · {duration_sec:.1} с"),
                duration_sec,
                size_bytes,
            }
        })
        .collect()
}

pub fn sample_resources_and_subsystems(
    profiler: &Profiler,
) -> (ResourceMetricsDto, Vec<SubsystemProfileDto>) {
    #[cfg(target_os = "windows")]
    let pm = huawei_e173_studio::platform::windows::metrics::read_windows_process_metrics();
    #[cfg(not(target_os = "windows"))]
    let pm = huawei_e173_studio::platform::ProcessMetrics::default();

    let res = ResourceMetricsDto {
        cpu_total_pct: pm.cpu_percent,
        cpu_user_pct: pm.cpu_user_percent,
        cpu_kernel_pct: pm.cpu_kernel_percent,
        cpu_peak_pct: pm.cpu_peak_percent,
        ram_mb: pm.working_set_mb,
        ram_private_mb: pm.private_bytes_mb,
        ram_peak_mb: pm.peak_working_set_mb,
        handles: pm.handle_count,
        gdi_handles: pm.gdi_objects,
        user_handles: pm.user_objects,
    };

    let mut subsystems = Vec::new();
    let summary = profiler.format_subsystems_summary();
    for line in summary.lines() {
        if let Some((name, rest)) = line.split_once(": ") {
            if name == "Подсистемы" {
                continue;
            }
            let mut calls = 0u64;
            let mut avg_ms = 0.0f32;
            let mut max_ms = 0.0f32;
            let mut share_pct = 0u8;
            let mut errors = 0u64;
            for part in rest.split(", ") {
                if let Some(v) = part.strip_prefix("вызовы=") {
                    calls = v.parse().unwrap_or(0);
                } else if let Some(v) = part.strip_prefix("ср=").and_then(|x| x.strip_suffix("мс")) {
                    avg_ms = v.parse().unwrap_or(0.0);
                } else if let Some(v) = part.strip_prefix("макс=").and_then(|x| x.strip_suffix("мс")) {
                    max_ms = v.parse().unwrap_or(0.0);
                } else if let Some(v) = part.strip_prefix("доля=").and_then(|x| x.strip_suffix('%')) {
                    share_pct = v.parse().unwrap_or(0);
                } else if let Some(v) = part.strip_prefix("err=") {
                    errors = v.parse().unwrap_or(0);
                }
            }
            subsystems.push(SubsystemProfileDto {
                name: name.to_string(),
                calls,
                avg_ms,
                max_ms,
                share_pct,
                errors,
                is_bottleneck: max_ms > 100.0 || errors > 0 || share_pct >= 65,
            });
        }
    }
    (res, subsystems)
}
