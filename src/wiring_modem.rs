use crate::app_state::AppRuntime;
use crate::core::scenario_runner::run_batch_and_export;
use crate::core::scenarios::{ErrorPolicy, Scenario, ScenarioStep};
use crate::core::serial_session::SerialSession;
use crate::core::storage::SavedUssdEntry;
use crate::core::voice_service::VoiceService;
use crate::MainWindow;
use chrono::Local;
use slint::ComponentHandle;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

pub fn wire_modem_callbacks(main_window: &MainWindow, state: &AppRuntime) {
    // ---- 1. Network: AT^SYSCFG, AT^U2DIAG, RAS Dial-Up, NCK, CFUN, Rescan ----
    {
        let st = state.clone();
        let weak = main_window.as_weak();
        main_window.on_set_network_mode(move |mode| {
            let cmd = match mode.as_str() {
                "3g_pref" => "AT^SYSCFG=2,2,3FFFFFFF,1,2",
                "3g_only" => "AT^SYSCFG=14,2,3FFFFFFF,1,2",
                "2g_only" => "AT^SYSCFG=13,1,3FFFFFFF,1,2",
                _ => "AT^SYSCFG=2,0,3FFFFFFF,1,2",
            };
            let reply = st
                .send_at_active(cmd)
                .unwrap_or_else(|e| format!("Ошибка: {e}"));
            st.db.log_operation("Модем", cmd, reply.trim());
            if let Some(w) = weak.upgrade() {
                append_terminal(&w, cmd, &reply);
            }
        });
    }

    {
        let st = state.clone();
        let weak = main_window.as_weak();
        main_window.on_set_usb_comp(move |comp| {
            let cmd = match comp.as_str() {
                "modem_only" => "AT^U2DIAG=0",
                "factory" => "AT^U2DIAG=255",
                _ => "AT^U2DIAG=256",
            };
            let reply = st
                .send_at_active(cmd)
                .unwrap_or_else(|e| format!("Ошибка: {e}"));
            st.db.log_operation("Модем", cmd, reply.trim());
            if let Some(w) = weak.upgrade() {
                append_terminal(&w, cmd, &reply);
            }
        });
    }

    {
        let st = state.clone();
        let weak = main_window.as_weak();
        main_window.on_toggle_ras(move |apn, dial| {
            if let Ok(mut s) = st.settings.lock() {
                s.ras_apn = apn.to_string();
                s.ras_dial = dial.to_string();
            }
            let _ = st.save_settings_now();

            let Some(w) = weak.upgrade() else { return };
            let currently_on = w.get_ras_connected();
            let apn_s = apn.to_string();
            let dial_s = dial.to_string();
            let st_bg = st.clone();
            let wm = weak.clone();

            std::thread::spawn(move || {
                #[cfg(target_os = "windows")]
                let outcome = {
                    let profile = crate::platform::windows::ras::RasProfile {
                        apn: apn_s.clone(),
                        dial_number: dial_s.clone(),
                        ..Default::default()
                    };
                    if currently_on {
                        crate::platform::windows::ras::hangup(&profile.entry_name)
                    } else {
                        let _ = st_bg.send_at_active(&format!("AT+CGDCONT=1,\"IP\",\"{apn_s}\""));
                        crate::platform::windows::ras::dial(&profile)
                    }
                };
                #[cfg(not(target_os = "windows"))]
                let outcome: anyhow::Result<String> = Err(anyhow::anyhow!("RAS доступен только в Windows"));

                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(w) = wm.upgrade() {
                        match outcome {
                            Ok(msg) => {
                                w.set_ras_connected(!currently_on);
                                w.set_ras_status_note(msg.clone().into());
                                st_bg.db.log_operation("RAS", if currently_on { "Отключение" } else { "Подключение" }, &msg);
                            }
                            Err(e) => {
                                w.set_ras_status_note(format!("{e}").into());
                                st_bg.db.log_system("ERR", "RAS", &e.to_string());
                            }
                        }
                    }
                });
            });
        });
    }

    {
        let st = state.clone();
        let weak = main_window.as_weak();
        main_window.on_send_nck(move |code| {
            let clean = code.trim();
            if clean.is_empty() {
                return;
            }
            let cmd = format!("AT^CARDLOCK=\"{clean}\"");
            let reply = st
                .send_at_active(&cmd)
                .unwrap_or_else(|e| format!("Ошибка: {e}"));
            if let Some(w) = weak.upgrade() {
                append_terminal(&w, &cmd, &reply);
            }
        });
    }

    {
        let st = state.clone();
        let weak = main_window.as_weak();
        main_window.on_reboot_modem(move || {
            let reply = st
                .send_at_active("AT+CFUN=1,1")
                .unwrap_or_else(|e| format!("Ошибка: {e}"));
            st.db.log_operation("Модем", "AT+CFUN=1,1", reply.trim());
            if let Some(w) = weak.upgrade() {
                append_terminal(&w, "AT+CFUN=1,1", &reply);
            }
        });
    }

    {
        let st = state.clone();
        let weak = main_window.as_weak();
        main_window.on_rescan_modems(move || {
            let st_bg = st.clone();
            let wm = weak.clone();
            std::thread::spawn(move || {
                let _ = st_bg.rescan_hardware_modems();
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(w) = wm.upgrade() {
                        st_bg.refresh_modems_ui(&w);
                    }
                });
            });
        });
    }

    // ---- 2. Multi-Modem selection & Batch Runner ----
    {
        let st = state.clone();
        let weak = main_window.as_weak();
        main_window.on_select_modem(move |id| {
            if let Ok(mut guard) = st.active_modem_id.lock() {
                *guard = Some(id.to_string());
            }
            if let Some(w) = weak.upgrade() {
                st.refresh_modems_ui(&w);
            }
        });
    }

    {
        let st = state.clone();
        let weak = main_window.as_weak();
        main_window.on_start_batch_modems(move |mode| {
            st.modem_batch_stop.store(false, Ordering::SeqCst);
            let modems = st.modems.lock().map(|g| g.clone()).unwrap_or_default();
            if modems.is_empty() {
                if let Some(w) = weak.upgrade() {
                    w.set_batch_running(false);
                    w.set_scenario_bar_status("Нет подключённых модемов".into());
                }
                return;
            }
            let parallel = mode.as_str() == "parallel";
            let cols = st
                .settings
                .lock()
                .map(|s| s.excel_columns.clone())
                .unwrap_or_default();
            let scenario = Scenario {
                id: "batch_check".into(),
                name: "Массовая проверка номера и баланса".into(),
                operator_filter: None,
                auto_run_on_register: false,
                error_policy: ErrorPolicy::ContinueAndLog,
                steps: vec![
                    ScenarioStep::DetectOwnNumber {
                        ussd_code: "*111*0887#".into(),
                        parse_balance_too: true,
                    },
                    ScenarioStep::CheckBalance {
                        ussd_code: "*100#".into(),
                        wait_sms_timeout_sec: Some(3),
                        sender_filter: None,
                    },
                ],
            };
            let st_bg = st.clone();
            let wm = weak.clone();
            if let Some(w) = weak.upgrade() {
                w.set_scenario_bar_status("Выполняется...".into());
            }
            std::thread::spawn(move || {
                let (runs, excel_res) = run_batch_and_export(
                    modems,
                    scenario,
                    parallel,
                    1500,
                    st_bg.baud_rate(),
                    st_bg.storage.sounds_dir(),
                    st_bg.storage.excel_path(),
                    cols,
                    st_bg.voice.clone(),
                    st_bg.db.clone(),
                );
                let note = match excel_res {
                    Ok(p) => format!("Готово ({} модемов) → {}", runs.len(), p.display()),
                    Err(e) => format!("Готово ({} модемов), ошибка Excel: {e}", runs.len()),
                };
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(w) = wm.upgrade() {
                        w.set_batch_running(false);
                        w.set_scenario_bar_status("Завершено".into());
                        w.set_scenario_last_info(note.into());
                        st_bg.refresh_scenarios_ui(&w);
                    }
                });
            });
        });
    }

    {
        let st = state.clone();
        main_window.on_stop_batch_modems(move || {
            st.modem_batch_stop.store(true, Ordering::SeqCst);
        });
    }

    // ---- 3. SMS (PDU CMGL=4 / CMGS UCS-2 / SQLite Folders + Tombstones) ----
    {
        let st = state.clone();
        let weak = main_window.as_weak();
        main_window.on_change_sms_folder(move |folder| {
            if let Some(w) = weak.upgrade() {
                w.set_sms_folder(folder);
                st.refresh_sms_ui(&w);
            }
        });
    }

    {
        let st = state.clone();
        let weak = main_window.as_weak();
        main_window.on_sync_sms(move || {
            let Some(modem) = st.active_modem() else {
                if let Some(w) = weak.upgrade() {
                    w.set_sms_status("Модем не подключён — показаны сохранённые SMS из SQLite".into());
                    st.refresh_sms_ui(&w);
                }
                return;
            };
            let st_bg = st.clone();
            let wm = weak.clone();
            std::thread::spawn(move || {
                let del_after = st_bg
                    .settings
                    .lock()
                    .map(|s| s.delete_sms_from_modem)
                    .unwrap_or(false);
                let mut added = 0usize;
                let mut newest_preview: Option<(String, String)> = None;
                let res: anyhow::Result<()> = (|| {
                    let mut sess = SerialSession::open(&modem.port_at, st_bg.baud_rate())?;
                    let items = sess.sync_sms_cmgl()?;
                    for (indices, part) in items {
                        let inserted = st_bg.db.insert_sms_if_new(
                            &modem.imei,
                            "inbox",
                            &part.sender,
                            &part.body,
                            &part.timestamp,
                            true,
                            &part.pdu_hash,
                        )?;
                        if inserted {
                            added += 1;
                            newest_preview = Some((part.sender, part.body));
                        }
                        if del_after {
                            for idx in indices {
                                let _ = sess.delete_sms_index(idx);
                            }
                        }
                    }
                    Ok(())
                })();

                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(w) = wm.upgrade() {
                        match res {
                            Ok(()) => {
                                w.set_sms_status(format!("Синхронизация AT+CMGL=4 завершена (+{added} новых)").into());
                                st_bg.refresh_sms_ui(&w);
                                let show_pop = st_bg.settings.lock().map(|s| s.sms_popup_enabled).unwrap_or(true);
                                if show_pop {
                                    if let Some((sender, body)) = newest_preview {
                                        st_bg.show_popup(wm.clone(), "sms", "Новое SMS", &sender, &body, &modem.label);
                                    }
                                }
                            }
                            Err(e) => {
                                w.set_sms_status(format!("Ошибка CMGL: {e}").into());
                            }
                        }
                    }
                });
            });
        });
    }

    {
        let st = state.clone();
        let weak = main_window.as_weak();
        main_window.on_send_sms(move |to, body| {
            let to_s = to.trim().to_string();
            let body_s = body.trim().to_string();
            if to_s.is_empty() || body_s.is_empty() {
                return;
            }
            let st_bg = st.clone();
            let wm = weak.clone();
            std::thread::spawn(move || {
                let res: anyhow::Result<String> = (|| {
                    let modem = st_bg
                        .active_modem()
                        .ok_or_else(|| anyhow::anyhow!("Активный модем не подключён"))?;
                    let mut sess = SerialSession::open(&modem.port_at, st_bg.baud_rate())?;
                    let resp = sess.send_sms_ucs2(&to_s, &body_s, true)?;
                    let ts = Local::now().format("%Y-%m-%d %H:%M").to_string();
                    let hash = crate::core::pdu::hash_pdu(&format!("SENT:{to_s}:{body_s}:{ts}"));
                    let _ = st_bg
                        .db
                        .insert_sms_if_new(&modem.imei, "sent", &to_s, &body_s, &ts, false, &hash);
                    st_bg.db.log_operation(&modem.label, &format!("SMS → {to_s}"), "Отправлено (UCS-2)");
                    Ok(resp)
                })();
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(w) = wm.upgrade() {
                        match res {
                            Ok(_) => {
                                w.set_sms_status(format!("SMS на {to_s} отправлено (UCS-2 +CDS)").into());
                                st_bg.refresh_sms_ui(&w);
                            }
                            Err(e) => w.set_sms_status(format!("Ошибка отправки SMS: {e}").into()),
                        }
                    }
                });
            });
        });
    }

    {
        let st = state.clone();
        let weak = main_window.as_weak();
        main_window.on_mark_sms_read(move |id| {
            let _ = st.db.mark_sms_read(id as i64);
            if let Some(w) = weak.upgrade() {
                st.refresh_sms_ui(&w);
            }
        });
    }

    {
        let st = state.clone();
        let weak = main_window.as_weak();
        main_window.on_trash_sms(move |id| {
            let _ = st.db.move_sms_folder(id as i64, "trash");
            if let Some(w) = weak.upgrade() {
                st.refresh_sms_ui(&w);
            }
        });
    }

    {
        let st = state.clone();
        let weak = main_window.as_weak();
        main_window.on_restore_sms(move |id| {
            let _ = st.db.move_sms_folder(id as i64, "inbox");
            if let Some(w) = weak.upgrade() {
                st.refresh_sms_ui(&w);
            }
        });
    }

    {
        let st = state.clone();
        let weak = main_window.as_weak();
        main_window.on_delete_sms_forever(move |id, hash| {
            let _ = st.db.permanently_delete_sms(id as i64, hash.as_str());
            if let Some(w) = weak.upgrade() {
                st.refresh_sms_ui(&w);
            }
        });
    }

    // ---- 4. USSD (Single, Saved List, Batch Runner) ----
    {
        let st = state.clone();
        let weak = main_window.as_weak();
        main_window.on_send_ussd(move |code, dcs| {
            let code_s = code.trim().to_string();
            if code_s.is_empty() {
                return;
            }
            let st_bg = st.clone();
            let wm = weak.clone();
            std::thread::spawn(move || {
                let res: anyhow::Result<String> = (|| {
                    let modem = st_bg
                        .active_modem()
                        .ok_or_else(|| anyhow::anyhow!("Активный модем не подключён"))?;
                    let mut sess = SerialSession::open(&modem.port_at, st_bg.baud_rate())?;
                    let reply = sess.send_ussd(&code_s, dcs as u8)?;
                    st_bg.db.log_operation(&modem.label, &format!("USSD {code_s}"), &reply);
                    Ok(reply)
                })();
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(w) = wm.upgrade() {
                        let line = match res {
                            Ok(reply) => format!("> USSD {code_s} (DCS {dcs})\n< {reply}"),
                            Err(e) => format!("> USSD {code_s} (DCS {dcs})\n! {e}"),
                        };
                        let prev = w.get_ussd_log();
                        w.set_ussd_log(format!("{prev}\n{line}").into());
                    }
                });
            });
        });
    }

    {
        let st = state.clone();
        let weak = main_window.as_weak();
        main_window.on_close_ussd(move || {
            let reply = st.send_at_active("AT+CUSD=2").unwrap_or_else(|e| format!("{e}"));
            if let Some(w) = weak.upgrade() {
                let prev = w.get_ussd_log();
                w.set_ussd_log(format!("{prev}\n> AT+CUSD=2 → {}", reply.trim()).into());
            }
        });
    }

    {
        let st = state.clone();
        let weak = main_window.as_weak();
        main_window.on_add_saved_ussd(move |name, code, dcs| {
            let code_s = code.trim().to_string();
            if code_s.is_empty() {
                return;
            }
            let name_s = if name.trim().is_empty() {
                code_s.clone()
            } else {
                name.trim().to_string()
            };
            if let Ok(mut s) = st.settings.lock() {
                s.saved_ussd.push(SavedUssdEntry {
                    name: name_s,
                    code: code_s,
                    dcs: dcs as u8,
                });
            }
            let _ = st.save_settings_now();
            if let Some(w) = weak.upgrade() {
                st.apply_settings_to_ui(&w);
            }
        });
    }

    {
        let st = state.clone();
        let weak = main_window.as_weak();
        main_window.on_delete_saved_ussd(move |idx| {
            if let Ok(mut s) = st.settings.lock() {
                let i = idx as usize;
                if i < s.saved_ussd.len() {
                    s.saved_ussd.remove(i);
                }
            }
            let _ = st.save_settings_now();
            if let Some(w) = weak.upgrade() {
                st.apply_settings_to_ui(&w);
            }
        });
    }

    {
        let st = state.clone();
        let weak = main_window.as_weak();
        main_window.on_start_batch_ussd(move |pause_str, repeats_str| {
            let pause_sec = pause_str.trim().parse::<u64>().unwrap_or(3).clamp(1, 60);
            let repeats = repeats_str.trim().parse::<usize>().unwrap_or(1).clamp(1, 50);
            let list = st
                .settings
                .lock()
                .map(|s| s.saved_ussd.clone())
                .unwrap_or_default();
            if list.is_empty() {
                return;
            }
            st.ussd_batch_stop.store(false, Ordering::SeqCst);
            if let Some(w) = weak.upgrade() {
                w.set_ussd_batch_running(true);
            }
            let st_bg = st.clone();
            let wm = weak.clone();
            std::thread::spawn(move || {
                'outer: for r in 1..=repeats {
                    for item in &list {
                        if st_bg.ussd_batch_stop.load(Ordering::SeqCst) {
                            break 'outer;
                        }
                        let reply = st_bg
                            .active_modem()
                            .and_then(|m| SerialSession::open(&m.port_at, st_bg.baud_rate()).ok())
                            .and_then(|mut s| s.send_ussd(&item.code, item.dcs).ok())
                            .unwrap_or_else(|| "Модем не подключён / таймаут".into());
                        let line = format!("[Круг {r}/{repeats}] {} ({}) → {reply}", item.name, item.code);
                        let wm_step = wm.clone();
                        let _ = slint::invoke_from_event_loop(move || {
                            if let Some(w) = wm_step.upgrade() {
                                let prev = w.get_ussd_log();
                                w.set_ussd_log(format!("{prev}\n{line}").into());
                            }
                        });
                        std::thread::sleep(Duration::from_secs(pause_sec));
                    }
                }
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(w) = wm.upgrade() {
                        w.set_ussd_batch_running(false);
                    }
                });
            });
        });
    }

    {
        let st = state.clone();
        main_window.on_stop_batch_ussd(move || {
            st.ussd_batch_stop.store(true, Ordering::SeqCst);
        });
    }

    // ---- 5. Voice Calls, 8 kHz PCM Audio Bridge, WAV Library & Mic Recording ----
    {
        let st = state.clone();
        let weak = main_window.as_weak();
        main_window.on_dial_or_hangup(move |number| {
            let Some(w) = weak.upgrade() else { return };
            let is_active = w.get_call_active();
            if is_active {
                let _ = st.send_at_active("AT+CHUP");
                st.voice.stop_bridge();
                if let Ok(mut guard) = st.active_call_start.lock() {
                    if let Some((started, num)) = guard.take() {
                        let dur = started.elapsed().as_secs() as u32;
                        let (imei, label) = st
                            .active_modem()
                            .map(|m| (m.imei, m.label))
                            .unwrap_or_else(|| ("OFFLINE".into(), "Локально".into()));
                        let _ = st.db.insert_call(&imei, &label, &num, "Исходящий", dur);
                    }
                }
                w.set_call_active(false);
                w.set_voice_status("Вызов завершён (AT+CHUP)".into());
                st.refresh_calls_and_wavs_ui(&w);
            } else {
                let num = number.trim().to_string();
                if num.is_empty() {
                    return;
                }
                let dial_res = st.send_at_active(&format!("ATD{num};"));
                let _ = st.send_at_active("AT^DDSETEX=2");
                let audio_port = st.active_modem().and_then(|m| m.port_audio);
                st.voice.start_bridge(audio_port, st.baud_rate());
                if let Ok(mut guard) = st.active_call_start.lock() {
                    *guard = Some((Instant::now(), num.clone()));
                }
                w.set_call_active(true);
                match dial_res {
                    Ok(_) => w.set_voice_status(format!("Идёт вызов {num} · аудиомост 8 кГц PCM активен").into()),
                    Err(e) => w.set_voice_status(format!("Локальный аудиомост ({e})").into()),
                }
            }
        });
    }

    {
        let st = state.clone();
        main_window.on_send_dtmf(move |d| {
            let _ = st.send_at_active(&format!("AT+VTS={d}"));
        });
    }

    {
        let st = state.clone();
        let weak = main_window.as_weak();
        main_window.on_enable_cvoice(move || {
            let res = st
                .send_at_active("AT^CVOICE=0")
                .unwrap_or_else(|e| format!("Ошибка: {e}"));
            if let Some(w) = weak.upgrade() {
                w.set_voice_status(format!("AT^CVOICE=0 → {}", res.trim()).into());
            }
        });
    }

    {
        let st = state.clone();
        main_window.on_toggle_mute_mic(move |muted| {
            st.voice.state.mute_mic.store(muted, Ordering::Relaxed);
        });
    }

    {
        let st = state.clone();
        main_window.on_toggle_mute_spk(move |muted| {
            st.voice.state.mute_speaker.store(muted, Ordering::Relaxed);
        });
    }

    {
        let st = state.clone();
        let weak = main_window.as_weak();
        main_window.on_play_wav(move |file| {
            let res = st.voice.queue_wav_phrase(&st.storage.sounds_dir(), file.as_str());
            if let Some(w) = weak.upgrade() {
                match res {
                    Ok(bytes) => w.set_voice_status(format!("WAV {file} поставлен в линию ({bytes} байт PCM)").into()),
                    Err(e) => w.set_voice_status(format!("Ошибка WAV: {e}").into()),
                }
            }
        });
    }

    {
        let st = state.clone();
        let weak = main_window.as_weak();
        main_window.on_record_wav(move |name| {
            let stem = name.to_string();
            let sounds_dir = st.storage.sounds_dir();
            let st_bg = st.clone();
            let wm = weak.clone();
            if let Some(w) = weak.upgrade() {
                w.set_voice_status("● Идёт запись с микрофона ПК (5 сек)...".into());
            }
            std::thread::spawn(move || {
                let res = VoiceService::record_mic_wav(&sounds_dir, &stem, 5);
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(w) = wm.upgrade() {
                        match res {
                            Ok(path) => {
                                w.set_voice_status(format!("Записано: {}", path.display()).into());
                                st_bg.refresh_calls_and_wavs_ui(&w);
                            }
                            Err(e) => w.set_voice_status(format!("Ошибка записи микрофона: {e}").into()),
                        }
                    }
                });
            });
        });
    }

    {
        let st = state.clone();
        let weak = main_window.as_weak();
        main_window.on_refresh_wavs(move || {
            if let Some(w) = weak.upgrade() {
                st.refresh_calls_and_wavs_ui(&w);
            }
        });
    }

    {
        let st = state.clone();
        let weak = main_window.as_weak();
        main_window.on_add_call_contact(move |number| {
            let _ = st.db.upsert_contact("Из истории звонков", number.as_str(), "SQLite");
            if let Some(w) = weak.upgrade() {
                st.refresh_contacts_ui(&w);
                st.refresh_calls_and_wavs_ui(&w);
            }
        });
    }
}

pub fn append_terminal(w: &MainWindow, cmd: &str, reply: &str) {
    let now = Local::now().format("%H:%M:%S");
    let current = w.get_terminal_log();
    let next = if current.is_empty() {
        format!("[{now}] TX: {cmd}\n[{now}] RX: {}", reply.trim())
    } else {
        format!("{current}\n[{now}] TX: {cmd}\n[{now}] RX: {}", reply.trim())
    };
    w.set_terminal_log(next.into());
}
