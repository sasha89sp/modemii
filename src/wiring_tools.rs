use crate::app_state::AppRuntime;
use crate::core::excel::export_results;
use crate::core::scenario_runner::run_batch_and_export;
use crate::core::scenarios::{ErrorPolicy, Scenario, ScenarioStep};
use crate::core::serial_session::SerialSession;
use crate::core::storage::{encode_secret, BuilderPresetConfig};
use crate::core::webdav::{SyncMode, WebDavClient, WebDavConfig};
use crate::wiring_modem::append_terminal;
use crate::MainWindow;
use chrono::Local;
use slint::ComponentHandle;

pub fn wire_tools_callbacks(main_window: &MainWindow, state: &AppRuntime) {
    // ---- 6. Scenarios & Excel Export + Column Builder ----
    {
        let st = state.clone();
        let weak = main_window.as_weak();
        main_window.on_run_scenario(move |name, ussd_num, ussd_bal, sms_to, sms_text, cont_err| {
            let mut steps = Vec::new();
            if !ussd_num.trim().is_empty() {
                steps.push(ScenarioStep::DetectOwnNumber {
                    ussd_code: ussd_num.trim().to_string(),
                    parse_balance_too: true,
                });
            }
            if !ussd_bal.trim().is_empty() {
                steps.push(ScenarioStep::CheckBalance {
                    ussd_code: ussd_bal.trim().to_string(),
                    wait_sms_timeout_sec: Some(3),
                    sender_filter: None,
                });
            }
            if !sms_to.trim().is_empty() && !sms_text.trim().is_empty() {
                steps.push(ScenarioStep::SendSms {
                    recipient: sms_to.trim().to_string(),
                    text: sms_text.trim().to_string(),
                    min_balance_threshold: None,
                });
                if !ussd_bal.trim().is_empty() {
                    steps.push(ScenarioStep::Pause { duration_sec: 2 });
                    steps.push(ScenarioStep::CheckBalance {
                        ussd_code: ussd_bal.trim().to_string(),
                        wait_sms_timeout_sec: Some(3),
                        sender_filter: None,
                    });
                }
            }

            let scenario = Scenario {
                id: "custom_run".into(),
                name: name.to_string(),
                operator_filter: None,
                auto_run_on_register: false,
                error_policy: if cont_err {
                    ErrorPolicy::ContinueAndLog
                } else {
                    ErrorPolicy::Stop
                },
                steps,
            };

            let target = st.active_modem().unwrap_or(crate::core::events::ModemSnapshot {
                modem_id: "OFFLINE".into(),
                label: "Офлайн-модем".into(),
                port_at: String::new(),
                port_audio: None,
                port_ras: None,
                imei: "—".into(),
                imsi: "—".into(),
                firmware: "—".into(),
                operator_name: "Нет подключения".into(),
                network_type: "—".into(),
                signal_percent: 0,
                signal_dbm: -113,
                sim_ready: false,
                balance: None,
            });
            let cols = st
                .settings
                .lock()
                .map(|s| s.excel_columns.clone())
                .unwrap_or_default();

            if let Some(w) = weak.upgrade() {
                w.set_scenario_bar_status("Сценарий запущен...".into());
                w.set_scenario_last_info("Выполняются шаги сценария...".into());
            }

            let st_bg = st.clone();
            let wm = weak.clone();
            std::thread::spawn(move || {
                let (runs, excel_res) = run_batch_and_export(
                    vec![target],
                    scenario,
                    false,
                    0,
                    st_bg.baud_rate(),
                    st_bg.storage.sounds_dir(),
                    st_bg.storage.excel_path(),
                    cols,
                    st_bg.voice.clone(),
                    st_bg.db.clone(),
                );
                let msg = match excel_res {
                    Ok(path) => {
                        let summary = runs
                            .first()
                            .map(|r| {
                                format!(
                                    "{} · {:.2} → {:.2} ₽ ({})",
                                    r.modem_label,
                                    r.balance_start,
                                    r.balance_end,
                                    if r.balance_matched { "СОВПАЛ" } else { "НЕ СОВПАЛ" }
                                )
                            })
                            .unwrap_or_default();
                        format!("{summary} · Excel: {}", path.display())
                    }
                    Err(e) => format!("Прогон завершён, ошибка Excel: {e}"),
                };

                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(w) = wm.upgrade() {
                        w.set_scenario_bar_status("Ожидание".into());
                        w.set_scenario_last_info(msg.into());
                        st_bg.refresh_scenarios_ui(&w);
                    }
                });
            });
        });
    }

    {
        let st = state.clone();
        let weak = main_window.as_weak();
        main_window.on_rebuild_excel(move || {
            let cols = st
                .settings
                .lock()
                .map(|s| s.excel_columns.clone())
                .unwrap_or_default();
            let rows = st.db.list_scenario_runs().unwrap_or_default();
            let res = export_results(&st.storage.excel_path(), &cols, &rows);
            if let Some(w) = weak.upgrade() {
                match res {
                    Ok(p) => w.set_scenario_last_info(format!("Excel пересобран: {} ({} строк)", p.display(), rows.len()).into()),
                    Err(e) => w.set_scenario_last_info(format!("Ошибка Excel: {e}").into()),
                }
            }
        });
    }

    {
        let st = state.clone();
        let weak = main_window.as_weak();
        main_window.on_toggle_excel_col(move |idx| {
            if let Ok(mut s) = st.settings.lock() {
                let i = idx as usize;
                if let Some(col) = s.excel_columns.get_mut(i) {
                    col.enabled = !col.enabled;
                }
            }
            let _ = st.save_settings_now();
            if let Some(w) = weak.upgrade() {
                st.apply_settings_to_ui(&w);
            }
        });
    }

    // ---- 7. Contacts (SIM AT+CPBR/CPBW UCS-2 + SQLite) ----
    {
        let st = state.clone();
        let weak = main_window.as_weak();
        main_window.on_add_contact(move |name, number, to_sim| {
            let n = name.trim().to_string();
            let p = number.trim().to_string();
            if n.is_empty() || p.is_empty() {
                return;
            }
            let mut note = String::from("Контакт сохранён в SQLite");
            if to_sim {
                if let Some(modem) = st.active_modem() {
                    if let Ok(mut sess) = SerialSession::open(&modem.port_at, st.baud_rate()) {
                        match sess.write_sim_contact(&n, &p) {
                            Ok(_) => note = "Контакт записан на SIM (UCS-2) и в SQLite".into(),
                            Err(e) => note = format!("Сохранено в SQLite, ошибка SIM: {e}"),
                        }
                    }
                } else {
                    note = "Модем не подключён — сохранено локально в SQLite".into();
                }
            }
            let _ = st.db.upsert_contact(&n, &p, if to_sim { "SIM" } else { "SQLite" });
            if let Some(w) = weak.upgrade() {
                w.set_contacts_status(note.into());
                st.refresh_contacts_ui(&w);
            }
        });
    }

    {
        let st = state.clone();
        let weak = main_window.as_weak();
        main_window.on_delete_contact(move |id| {
            let _ = st.db.delete_contact(id as i64);
            if let Some(w) = weak.upgrade() {
                st.refresh_contacts_ui(&w);
            }
        });
    }

    {
        let st = state.clone();
        let weak = main_window.as_weak();
        main_window.on_refresh_sim_contacts(move || {
            let Some(modem) = st.active_modem() else {
                if let Some(w) = weak.upgrade() {
                    w.set_contacts_status("Модем не подключён — показаны контакты SQLite".into());
                    st.refresh_contacts_ui(&w);
                }
                return;
            };
            let st_bg = st.clone();
            let wm = weak.clone();
            std::thread::spawn(move || {
                let res = SerialSession::open(&modem.port_at, st_bg.baud_rate())
                    .and_then(|mut s| s.read_sim_contacts());
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(w) = wm.upgrade() {
                        match res {
                            Ok(list) => {
                                let count = list.len();
                                for (_, name, num) in list {
                                    let _ = st_bg.db.upsert_contact(&name, &num, "SIM");
                                }
                                w.set_contacts_status(format!("Считано контактов с SIM (AT+CPBR): {count}").into());
                                st_bg.refresh_contacts_ui(&w);
                            }
                            Err(e) => w.set_contacts_status(format!("Ошибка чтения SIM: {e}").into()),
                        }
                    }
                });
            });
        });
    }

    // ---- 8. Terminal, CSV Export & System Log ----
    {
        let st = state.clone();
        let weak = main_window.as_weak();
        main_window.on_send_at(move |cmd| {
            let cmd_s = cmd.trim().to_string();
            if cmd_s.is_empty() {
                return;
            }
            let st_bg = st.clone();
            let wm = weak.clone();
            std::thread::spawn(move || {
                let reply = st_bg
                    .send_at_active(&cmd_s)
                    .unwrap_or_else(|e| format!("Ошибка: {e}"));
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(w) = wm.upgrade() {
                        append_terminal(&w, &cmd_s, &reply);
                    }
                });
            });
        });
    }

    {
        let st = state.clone();
        let weak = main_window.as_weak();
        main_window.on_export_ops_csv(move || {
            let stamp = Local::now().format("%Y%m%d_%H%M%S");
            let path = st.storage.exports_dir().join(format!("operations_{stamp}.csv"));
            let res = st.db.export_operations_csv(&path);
            if let Some(w) = weak.upgrade() {
                match res {
                    Ok(n) => w.set_ops_export_status(format!("Экспортировано {n} записей → {}", path.display()).into()),
                    Err(e) => w.set_ops_export_status(format!("Ошибка CSV: {e}").into()),
                }
            }
        });
    }

    {
        let st = state.clone();
        let weak = main_window.as_weak();
        main_window.on_filter_syslog(move |lvl| {
            if let Some(w) = weak.upgrade() {
                st.refresh_syslog_ui(&w, lvl.as_str());
            }
        });
    }

    {
        let st = state.clone();
        let weak = main_window.as_weak();
        main_window.on_clear_syslog(move || {
            let _ = st.db.clear_system_log();
            if let Some(w) = weak.upgrade() {
                st.refresh_syslog_ui(&w, "ALL");
            }
        });
    }

    // ---- 9. Profiler Toggle & .txt Diagnostic Report Export ----
    {
        let st = state.clone();
        main_window.on_toggle_profiler(move |enabled| {
            st.profiler.set_enabled(enabled);
            if let Ok(mut s) = st.settings.lock() {
                s.profiler_enabled = enabled;
            }
            let _ = st.save_settings_now();
        });
    }

    {
        let st = state.clone();
        let weak = main_window.as_weak();
        main_window.on_export_profiler_report(move || {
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

            let res = st
                .profiler
                .write_diagnostic_report(&st.storage.exports_dir(), &m, &ports);
            if let Some(w) = weak.upgrade() {
                match res {
                    Ok(p) => w.set_prof_report_status(format!("Отчёт сохранён: {}", p.display()).into()),
                    Err(e) => w.set_prof_report_status(format!("Ошибка отчёта: {e}").into()),
                }
            }
        });
    }

    // ---- 10. WebDAV (Async tokio: Test / Upload / Download / Smart Sync / Save) ----
    {
        let st = state.clone();
        let weak = main_window.as_weak();
        main_window.on_save_webdav_config(move |url, dir, user, pass, inc_db, auto_sync| {
            if let Ok(mut s) = st.settings.lock() {
                s.webdav_url = url.to_string();
                s.webdav_remote_dir = dir.to_string();
                s.webdav_user = user.to_string();
                s.webdav_pass_obf = encode_secret(pass.as_str());
                s.webdav_include_db = inc_db;
                s.webdav_auto_sync = auto_sync;
            }
            let ok = st.save_settings_now().is_ok();
            if let Some(w) = weak.upgrade() {
                w.set_webdav_status(
                    if ok {
                        "Настройки WebDAV сохранены в settings.json".into()
                    } else {
                        "Ошибка сохранения settings.json".into()
                    },
                );
            }
        });
    }

    {
        let st = state.clone();
        let weak = main_window.as_weak();
        main_window.on_test_webdav(move |url, dir, user, pass| {
            let cfg = WebDavConfig {
                base_url: url.to_string(),
                remote_dir: dir.to_string(),
                username: user.to_string(),
                app_password: pass.to_string(),
            };
            let wm = weak.clone();
            if let Some(w) = weak.upgrade() {
                w.set_webdav_status("Проверка WebDAV...".into());
            }
            st.rt.spawn(async move {
                let client = WebDavClient::new(cfg);
                let msg = match client.test_connection().await {
                    Ok(true) => "Соединение WebDAV успешно (OK)".into(),
                    Ok(false) => "WebDAV ответил отказом (проверьте логин/пароль приложения)".into(),
                    Err(e) => format!("Ошибка WebDAV: {e}"),
                };
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(w) = wm.upgrade() {
                        w.set_webdav_status(msg.into());
                    }
                });
            });
        });
    }

    {
        let st = state.clone();
        let weak = main_window.as_weak();
        main_window.on_upload_webdav(move |u, d, usr, pw, inc| {
            spawn_webdav_sync(st.clone(), weak.clone(), SyncMode::Upload, u.into(), d.into(), usr.into(), pw.into(), inc);
        });
    }
    {
        let st = state.clone();
        let weak = main_window.as_weak();
        main_window.on_download_webdav(move |u, d, usr, pw, inc| {
            spawn_webdav_sync(st.clone(), weak.clone(), SyncMode::Download, u.into(), d.into(), usr.into(), pw.into(), inc);
        });
    }
    {
        let st = state.clone();
        let weak = main_window.as_weak();
        main_window.on_smart_sync_webdav(move |u, d, usr, pw, inc| {
            spawn_webdav_sync(st.clone(), weak.clone(), SyncMode::Smart, u.into(), d.into(), usr.into(), pw.into(), inc);
        });
    }

    // ---- 11. Settings Persistence + Popup Tests ----
    {
        let st = state.clone();
        let weak = main_window.as_weak();
        main_window.on_save_all_settings(move |dt, mt, ac, br, pp, ss, sp, ds, cr| {
            if let Ok(mut s) = st.settings.lock() {
                s.dark_theme = dt;
                s.minimize_to_tray = mt;
                s.auto_connect = ac;
                s.baud_rate = br.trim().parse::<u32>().unwrap_or(115200).clamp(9600, 921600);
                s.preferred_at_port = pp.trim().to_string();
                s.sms_sound_enabled = ss;
                s.sms_popup_enabled = sp;
                s.delete_sms_from_modem = ds;
                s.call_ringtone_enabled = cr;
            }
            let res = st.save_settings_now();
            if let Some(w) = weak.upgrade() {
                match res {
                    Ok(()) => w.set_settings_save_status("Настройки сохранены в UserData/settings.json".into()),
                    Err(e) => w.set_settings_save_status(format!("Ошибка сохранения: {e}").into()),
                }
            }
        });
    }

    {
        let st = state.clone();
        let weak = main_window.as_weak();
        main_window.on_test_sms_popup(move || {
            let label = st.active_modem().map(|m| m.label).unwrap_or_else(|| "Huawei E173".into());
            st.show_popup(
                weak.clone(),
                "sms",
                "Новое SMS (+CMTI)",
                "MTS",
                "Баланс: 450.00 руб. Проверка всплывающего уведомления поверх всех окон.",
                &label,
            );
        });
    }

    {
        let st = state.clone();
        let weak = main_window.as_weak();
        main_window.on_test_call_popup(move || {
            let label = st.active_modem().map(|m| m.label).unwrap_or_else(|| "Huawei E173".into());
            st.show_popup(
                weak.clone(),
                "call",
                "Входящий звонок (+CLIP)",
                "+7 (918) 555-01-92",
                "Нажмите «Принять» для запуска аудиомоста 8 кГц PCM или «Сбросить».",
                &label,
            );
        });
    }

    // ---- 12. Dynamic Workspace Builder (Presets + Visibility + Span + Reorder) ----
    {
        let st = state.clone();
        let weak = main_window.as_weak();
        main_window.on_select_builder_preset(move |name| {
            let found = st.settings.lock().ok().and_then(|s| {
                s.builder_presets
                    .iter()
                    .find(|p| p.name == name.as_str())
                    .map(|p| p.modules.clone())
            });
            if let Some(mods) = found {
                if let Ok(mut items) = st.builder_items.lock() {
                    let mut all = crate::app_state::default_builder_items();
                    for item in &mut all {
                        if let Some(saved) = mods.iter().find(|m| m.id == item.id) {
                            item.enabled = saved.enabled;
                            item.span = saved.span;
                        } else {
                            item.enabled = false;
                        }
                    }
                    *items = all;
                }
                if let Some(w) = weak.upgrade() {
                    w.set_builder_status(format!("Загружен пресет «{name}»").into());
                    st.refresh_builder_ui(&w);
                }
            }
        });
    }

    {
        let st = state.clone();
        let weak = main_window.as_weak();
        main_window.on_save_builder_preset(move |name| {
            let preset_name = if name.trim().is_empty() {
                format!("Пресет {}", Local::now().format("%H:%M"))
            } else {
                name.trim().to_string()
            };
            let current = st.builder_items.lock().map(|g| g.clone()).unwrap_or_default();
            if let Ok(mut s) = st.settings.lock() {
                if let Some(existing) = s.builder_presets.iter_mut().find(|p| p.name == preset_name) {
                    existing.modules = current;
                } else {
                    s.builder_presets.push(BuilderPresetConfig {
                        name: preset_name.clone(),
                        modules: current,
                    });
                }
            }
            let _ = st.save_settings_now();
            if let Some(w) = weak.upgrade() {
                w.set_builder_status(format!("Пресет «{preset_name}» сохранён в settings.json").into());
                st.apply_settings_to_ui(&w);
            }
        });
    }

    {
        let st = state.clone();
        let weak = main_window.as_weak();
        main_window.on_toggle_builder_item(move |idx| {
            if let Ok(mut items) = st.builder_items.lock() {
                if let Some(it) = items.get_mut(idx as usize) {
                    it.enabled = !it.enabled;
                }
            }
            if let Some(w) = weak.upgrade() {
                st.refresh_builder_ui(&w);
            }
        });
    }

    {
        let st = state.clone();
        let weak = main_window.as_weak();
        main_window.on_cycle_builder_span(move |idx| {
            if let Ok(mut items) = st.builder_items.lock() {
                if let Some(it) = items.get_mut(idx as usize) {
                    it.span = match it.span {
                        1 => 2,
                        2 => 3,
                        _ => 1,
                    };
                }
            }
            if let Some(w) = weak.upgrade() {
                st.refresh_builder_ui(&w);
            }
        });
    }

    {
        let st = state.clone();
        let weak = main_window.as_weak();
        main_window.on_move_builder_item(move |idx, delta| {
            if let Ok(mut items) = st.builder_items.lock() {
                let i = idx as isize;
                let target = i + delta as isize;
                if i >= 0 && target >= 0 && (i as usize) < items.len() && (target as usize) < items.len() {
                    items.swap(i as usize, target as usize);
                }
            }
            if let Some(w) = weak.upgrade() {
                st.refresh_builder_ui(&w);
            }
        });
    }
}

fn spawn_webdav_sync(
    st: AppRuntime,
    weak: slint::Weak<MainWindow>,
    mode: SyncMode,
    url: String,
    dir: String,
    user: String,
    pass: String,
    inc_db: bool,
) {
    if let Some(w) = weak.upgrade() {
        w.set_webdav_status("Синхронизация WebDAV...".into());
    }
    let cfg = WebDavConfig {
        base_url: url,
        remote_dir: dir,
        username: user,
        app_password: pass,
    };
    let storage = st.storage.clone();
    let db = st.db.clone();
    st.rt.spawn(async move {
        let client = WebDavClient::new(cfg);
        let msg = match client.sync_bundle(&storage, inc_db, mode).await {
            Ok(ok) => {
                db.log_operation("WebDAV", "Синхронизация", &ok);
                ok
            }
            Err(e) => {
                db.log_system("ERR", "WebDAV", &e.to_string());
                format!("Ошибка WebDAV: {e}")
            }
        };
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(w) = weak.upgrade() {
                w.set_webdav_status(msg.into());
            }
        });
    });
}

