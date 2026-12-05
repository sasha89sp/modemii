use crate::app_state::AppRuntime;
use crate::core::events::ModemEvent;
use crate::core::webdav::{SyncMode, WebDavClient, WebDavConfig};
use crate::AppStore;
use chrono::Local;

pub fn wire_profiler_and_webdav(store: &AppStore<'_>, state: &AppRuntime) {
    // ---- 9. Profiler Toggle, Embedded Log Filter, Clipboard & .txt Diagnostic Report ----
    {
        let st = state.clone();
        store.on_toggle_profiler(move |enabled| {
            st.touch_activity();
            st.profiler.set_enabled(enabled);
            if let Ok(mut s) = st.settings.lock() {
                s.profiler_enabled = enabled;
            }
            let _ = st.save_settings_now();
            st.for_each_store(|s| s.set_profiler_enabled(enabled));
        });
    }

    {
        let st = state.clone();
        store.on_export_profiler_report(move || {
            st.touch_activity();
            let (m, ports) = collect_metrics_and_ports(&st);
            let msg = match st
                .profiler
                .write_diagnostic_report(&st.storage.exports_dir(), &m, &ports)
            {
                Ok(p) => format!("Отчёт сохранён: {}", p.display()),
                Err(e) => format!("Ошибка отчёта: {e}"),
            };
            st.for_each_store(|s| s.set_prof_report_status(msg.clone().into()));
        });
    }

    {
        let st = state.clone();
        store.on_copy_profiler_report(move || {
            st.touch_activity();
            let (m, ports) = collect_metrics_and_ports(&st);
            let report = st.profiler.build_diagnostic_report(&m, &ports);
            let msg = match crate::platform::copy_to_clipboard(&report) {
                Ok(()) => "Диагностический отчёт скопирован в буфер обмена Windows".into(),
                Err(e) => format!("Ошибка буфера обмена: {e}"),
            };
            st.for_each_store(|s| s.set_prof_report_status(msg.clone().into()));
        });
    }

    {
        let st = state.clone();
        store.on_filter_profiler_log(move |lvl| {
            st.touch_activity();
            let l = lvl.to_string();
            let txt = st.format_system_log(&l);
            st.for_each_store(|s| {
                s.set_prof_log_filter(l.clone().into());
                s.set_syslog_output(txt.clone().into());
            });
        });
    }

    {
        let st = state.clone();
        store.on_collect_about_diagnostics(move || {
            st.touch_activity();
            #[cfg(target_os = "windows")]
            let m = crate::platform::windows::metrics::read_windows_process_metrics();
            #[cfg(not(target_os = "windows"))]
            let m = crate::platform::ProcessMetrics::default();

            let ports = st
                .modems
                .lock()
                .map(|list| {
                    if list.is_empty() {
                        "Подключённых модемов нет".into()
                    } else {
                        list.iter()
                            .map(|x| {
                                format!(
                                    "{} — AT:{} Voice:{} RAS:{} (IMEI: {}, IMSI: {}, FW: {}, Lock: {}, CVoice: {})",
                                    x.label,
                                    x.port_at,
                                    x.port_audio.as_deref().unwrap_or("—"),
                                    x.port_ras.as_deref().unwrap_or("—"),
                                    x.imei,
                                    x.imsi,
                                    x.firmware,
                                    x.cardlock,
                                    x.cvoice_status
                                )
                            })
                            .collect::<Vec<_>>()
                            .join("\n")
                    }
                })
                .unwrap_or_default();

            let msg = match st
                .profiler
                .write_diagnostic_report(&st.storage.exports_dir(), &m, &ports)
            {
                Ok(p) => {
                    st.db.log_system(
                        "DIAG",
                        "APP",
                        &format!("Собрана сводная диагностика: {}", p.display()),
                    );
                    format!("Диагностика собрана: {}", p.display())
                }
                Err(e) => format!("Ошибка сбора диагностики: {e}"),
            };
            st.for_each_store(|s| {
                s.set_debug_status(msg.clone().into());
                s.set_prof_report_status(msg.clone().into());
            });
            st.refresh_debug_all();
        });
    }

    // ---- 10. WebDAV (Async tokio: Test / Upload / Download / Smart Sync / Save) ----
    {
        let st = state.clone();
        store.on_save_webdav_config(move |url, dir, user, pass, inc_db, auto_sync| {
            st.touch_activity();
            let protected_pass = match st.protect_setting_secret(pass.as_str()) {
                Ok(p) => p,
                Err(e) => {
                    let msg = format!("Ошибка шифрования пароля WebDAV: {e}");
                    st.for_each_store(|s| s.set_webdav_status(msg.clone().into()));
                    return;
                }
            };
            if let Ok(mut s) = st.settings.lock() {
                s.webdav_url = url.to_string();
                s.webdav_remote_dir = dir.to_string();
                s.webdav_user = user.to_string();
                s.webdav_pass_obf = protected_pass;
                s.webdav_include_db = inc_db;
                s.webdav_auto_sync = auto_sync;
            }
            let ok = st.save_settings_now().is_ok();
            let configured = !url.trim().is_empty() && !user.trim().is_empty();
            let (wd_st, msg) = if !ok {
                ("error", "Ошибка сохранения settings.json")
            } else if configured {
                ("configured", "WebDAV: настроен (сохранено)")
            } else {
                ("unconfigured", "WebDAV: не настроен")
            };
            st.set_webdav_status_all(wd_st, msg);
            st.apply_settings_all();
        });
    }

    {
        let st = state.clone();
        store.on_test_webdav(move |url, dir, user, pass| {
            st.touch_activity();
            if url.trim().is_empty() || user.trim().is_empty() {
                st.set_webdav_status_all("unconfigured", "WebDAV: не настроен (введите URL и логин)");
                return;
            }
            let cfg = WebDavConfig {
                base_url: url.to_string(),
                remote_dir: dir.to_string(),
                username: user.to_string(),
                app_password: pass.to_string(),
            };
            st.set_webdav_status_all("configured", "Проверка WebDAV...");
            let st_bg = st.clone();
            st.spawn_async(async move {
                let client = WebDavClient::new(cfg);
                let (wd_st, msg) = match client.test_connection().await {
                    Ok(true) => (
                        "ok",
                        format!("WebDAV OK ({})", Local::now().format("%H:%M")),
                    ),
                    Ok(false) => (
                        "error",
                        "WebDAV: отказ (проверьте логин/пароль)".into(),
                    ),
                    Err(e) => ("error", format!("Ошибка WebDAV: {e}")),
                };
                let _ = slint::invoke_from_event_loop(move || {
                    st_bg.set_webdav_status_all(wd_st, &msg);
                });
            });
        });
    }

    {
        let st = state.clone();
        store.on_upload_webdav(move |u, d, usr, pw, inc| {
            st.touch_activity();
            spawn_webdav_sync(
                st.clone(),
                SyncMode::Upload,
                u.into(),
                d.into(),
                usr.into(),
                pw.into(),
                inc,
            );
        });
    }
    {
        let st = state.clone();
        store.on_download_webdav(move |u, d, usr, pw, inc| {
            st.touch_activity();
            spawn_webdav_sync(
                st.clone(),
                SyncMode::Download,
                u.into(),
                d.into(),
                usr.into(),
                pw.into(),
                inc,
            );
        });
    }
    {
        let st = state.clone();
        store.on_smart_sync_webdav(move |u, d, usr, pw, inc| {
            st.touch_activity();
            spawn_webdav_sync(
                st.clone(),
                SyncMode::Smart,
                u.into(),
                d.into(),
                usr.into(),
                pw.into(),
                inc,
            );
        });
    }
}

fn collect_metrics_and_ports(st: &AppRuntime) -> (crate::platform::ProcessMetrics, String) {
    #[cfg(target_os = "windows")]
    let m = crate::platform::windows::metrics::read_windows_process_metrics();
    #[cfg(not(target_os = "windows"))]
    let m = crate::platform::ProcessMetrics::default();

    let ports = st
        .modems
        .lock()
        .map(|list| {
            if list.is_empty() {
                "Подключённых модемов нет".into()
            } else {
                list.iter()
                    .map(|x| format!("{} — {} ({})", x.label, x.port_at, x.imei))
                    .collect::<Vec<_>>()
                    .join("\n")
            }
        })
        .unwrap_or_default();
    (m, ports)
}

fn spawn_webdav_sync(
    st: AppRuntime,
    mode: SyncMode,
    url: String,
    dir: String,
    user: String,
    pass: String,
    inc_db: bool,
) {
    if url.trim().is_empty() || user.trim().is_empty() {
        st.set_webdav_status_all("unconfigured", "WebDAV: не настроен (введите URL и логин)");
        return;
    }
    st.set_webdav_status_all("configured", "Синхронизация WebDAV...");
    st.for_each_store(|s| s.set_webdav_db_conflict(false));
    let local_s = st
        .settings
        .lock()
        .map(|s| s.clone())
        .unwrap_or_default();
    let cfg = WebDavConfig {
        base_url: url,
        remote_dir: dir,
        username: user,
        app_password: pass,
    };
    let st_bg = st.clone();
    st.spawn_async(async move {
        let client = WebDavClient::new(cfg);
        let (wd_st, msg, merged_opt, has_conflict) = match client
            .sync_bundle_safe(&st_bg.storage, &st_bg.db, &local_s, inc_db, mode)
            .await
        {
            Ok(outcome) => {
                st_bg.db.log_operation("WebDAV", "Синхронизация", &outcome.message);
                (
                    if outcome.db_conflict_detected { "error" } else { "ok" },
                    outcome.message,
                    outcome.merged_settings,
                    outcome.db_conflict_detected,
                )
            }
            Err(e) => {
                st_bg.db.log_system("ERR", "WebDAV", &e.to_string());
                ("error", format!("Ошибка WebDAV: {e}"), None, false)
            }
        };
        st_bg.event_bus.publish(ModemEvent::WebDavSynced {
            timestamp: Local::now().format("%H:%M:%S").to_string(),
            status: msg.clone(),
        });
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(merged) = merged_opt {
                if let Ok(mut guard) = st_bg.settings.lock() {
                    *guard = merged;
                }
                let eff_dark = st_bg.effective_dark_theme();
                st_bg.set_all_dark_theme(eff_dark);
                st_bg.apply_settings_all();
                st_bg.refresh_scenarios_all();
                st_bg.refresh_builder_all();
            }
            st_bg.set_webdav_status_all(wd_st, &msg);
            st_bg.for_each_store(|s| s.set_webdav_db_conflict(has_conflict));
        });
    });
}
