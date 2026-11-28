use crate::app_state::AppRuntime;
use crate::core::serial_session::SerialSession;
use crate::core::storage::SavedUssdEntry;
use crate::core::voice_service::VoiceService;
use crate::AppStore;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

pub fn wire_ussd_and_voice(store: &AppStore<'_>, state: &AppRuntime) {
    // ---- 4. USSD (Single, Saved List, Batch Runner) ----
    {
        let st = state.clone();
        store.on_send_ussd(move |code, dcs| {
            st.touch_activity();
            let code_s = code.trim().to_string();
            if code_s.is_empty() {
                return;
            }
            st.append_ussd_log(&format!("> USSD {code_s} (DCS {dcs}) — ожидание ответа сети..."));
            let st_bg = st.clone();
            std::thread::spawn(move || {
                let mut balance_updated = false;
                let res: anyhow::Result<String> = (|| {
                    let modem = st_bg
                        .active_modem()
                        .ok_or_else(|| anyhow::anyhow!("Активный модем не подключён"))?;
                    let _com = st_bg.com_lock.lock();
                    st_bg
                        .db
                        .log_system("TX", &modem.label, &format!("USSD {code_s} (DCS {dcs})"));
                    let mut sess = SerialSession::open(&modem.port_at, st_bg.baud_rate())?;
                    let (reply, raw_trace) = sess.send_ussd(&code_s, dcs as u8)?;
                    st_bg.db.log_system(
                        "DIAG",
                        &modem.label,
                        &format!("USSD {code_s} raw: {raw_trace}"),
                    );
                    st_bg
                        .db
                        .log_system("RX", &modem.label, &format!("USSD {code_s} → {reply}"));
                    st_bg
                        .db
                        .log_operation(&modem.label, &format!("USSD {code_s}"), &reply);

                    let lower = reply.to_lowercase();
                    let looks_like_balance = code_s.contains("100")
                        || code_s.contains("102")
                        || lower.contains("баланс")
                        || lower.contains("bal")
                        || lower.contains("руб")
                        || lower.contains("р.")
                        || lower.contains("rub")
                        || lower.contains("rur")
                        || lower.contains('₽');
                    if looks_like_balance {
                        if let Some(bal) = crate::core::scenario_runner::extract_balance_value(&reply)
                        {
                            if let Ok(mut list) = st_bg.modems.lock() {
                                if let Some(m) = list.iter_mut().find(|x| x.modem_id == modem.modem_id)
                                {
                                    m.balance = Some(format!("{bal:.2} ₽"));
                                    balance_updated = true;
                                }
                            }
                        }
                    }
                    Ok(reply)
                })();
                if let Err(ref e) = res {
                    let lbl = st_bg
                        .active_modem()
                        .map(|m| m.label)
                        .unwrap_or_else(|| "USSD".into());
                    st_bg
                        .db
                        .log_system("ERR", &lbl, &format!("USSD {code_s}: {e}"));
                }
                let _ = slint::invoke_from_event_loop(move || {
                    let line = match res {
                        Ok(reply) => format!("< {reply}"),
                        Err(e) => format!("! {e}"),
                    };
                    st_bg.append_ussd_log(&line);
                    if balance_updated {
                        st_bg.refresh_modems_all();
                    }
                    st_bg.refresh_debug_all();
                });
            });
        });
    }

    {
        let st = state.clone();
        store.on_close_ussd(move || {
            st.touch_activity();
            let reply = st.send_at_active("AT+CUSD=2").unwrap_or_else(|e| format!("{e}"));
            st.append_ussd_log(&format!("> AT+CUSD=2 → {}", reply.trim()));
            st.refresh_debug_all();
        });
    }

    {
        let st = state.clone();
        store.on_clear_ussd_log(move || {
            st.touch_activity();
            if let Ok(mut log) = st.ussd_log_state.lock() {
                log.clear();
            }
            st.for_each_store(|s| s.set_ussd_log("".into()));
        });
    }

    {
        let st = state.clone();
        store.on_add_saved_ussd(move |name, code, dcs| {
            st.touch_activity();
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
                    enabled: true,
                });
            }
            let _ = st.save_settings_now();
            st.apply_settings_all();
        });
    }

    {
        let st = state.clone();
        store.on_toggle_saved_ussd(move |idx| {
            st.touch_activity();
            if let Ok(mut s) = st.settings.lock() {
                if let Some(item) = s.saved_ussd.get_mut(idx as usize) {
                    item.enabled = !item.enabled;
                }
            }
            let _ = st.save_settings_now();
            st.apply_settings_all();
        });
    }

    {
        let st = state.clone();
        store.on_delete_saved_ussd(move |idx| {
            st.touch_activity();
            if let Ok(mut s) = st.settings.lock() {
                let i = idx as usize;
                if i < s.saved_ussd.len() {
                    s.saved_ussd.remove(i);
                }
            }
            let _ = st.save_settings_now();
            st.apply_settings_all();
        });
    }

    {
        let st = state.clone();
        store.on_start_batch_ussd(move |pause_str, repeats_str| {
            st.touch_activity();
            let pause_sec = pause_str.trim().parse::<u64>().unwrap_or(3).clamp(1, 60);
            let repeats = repeats_str.trim().parse::<usize>().unwrap_or(1).clamp(1, 50);
            let list: Vec<_> = st
                .settings
                .lock()
                .map(|s| s.saved_ussd.iter().filter(|u| u.enabled).cloned().collect())
                .unwrap_or_default();
            if list.is_empty() {
                st.append_ussd_log("! Нет отмеченных (✓) USSD-команд для пакетного запуска.");
                return;
            }
            st.ussd_batch_stop.store(false, Ordering::SeqCst);
            st.for_each_store(|s| s.set_ussd_batch_running(true));
            let st_bg = st.clone();
            std::thread::spawn(move || {
                'outer: for r in 1..=repeats {
                    for item in &list {
                        if st_bg.ussd_batch_stop.load(Ordering::SeqCst) {
                            break 'outer;
                        }
                        let reply = {
                            let _com = st_bg.com_lock.lock();
                            match st_bg.active_modem() {
                                Some(m) => match SerialSession::open(&m.port_at, st_bg.baud_rate())
                                    .and_then(|mut s| s.send_ussd(&item.code, item.dcs))
                                {
                                    Ok((decoded, raw)) => {
                                        st_bg.db.log_system(
                                            "DIAG",
                                            &m.label,
                                            &format!("Batch USSD {} raw: {raw}", item.code),
                                        );
                                        decoded
                                    }
                                    Err(e) => {
                                        st_bg.db.log_system(
                                            "ERR",
                                            &m.label,
                                            &format!("Batch USSD {}: {e}", item.code),
                                        );
                                        format!("Ошибка: {e}")
                                    }
                                },
                                None => "Модем не подключён".into(),
                            }
                        };
                        let line = format!("[Круг {r}/{repeats}] {} ({}) → {reply}", item.name, item.code);
                        let st_step = st_bg.clone();
                        let _ = slint::invoke_from_event_loop(move || {
                            st_step.append_ussd_log(&line);
                            st_step.refresh_debug_all();
                        });
                        std::thread::sleep(Duration::from_secs(pause_sec));
                    }
                }
                let _ = slint::invoke_from_event_loop(move || {
                    st_bg.for_each_store(|s| s.set_ussd_batch_running(false));
                });
            });
        });
    }

    {
        let st = state.clone();
        store.on_stop_batch_ussd(move || {
            st.touch_activity();
            st.ussd_batch_stop.store(true, Ordering::SeqCst);
        });
    }

    // ---- 5. Voice Calls, AT^CVOICE?, Redial, 8 kHz PCM Bridge, WAV Preview/Play/Record/Import ----
    {
        let st = state.clone();
        store.on_dial_or_hangup(move |number| {
            st.touch_activity();
            if st.call_active_state.load(Ordering::Relaxed) {
                hangup_active_call(&st);
            } else {
                start_outgoing_call(&st, number.trim());
            }
        });
    }

    {
        let st = state.clone();
        store.on_redial_number(move |number| {
            st.touch_activity();
            let num = number.trim().to_string();
            if num.is_empty() {
                return;
            }
            if st.call_active_state.load(Ordering::Relaxed) {
                hangup_active_call(&st);
            }
            st.for_each_store(|s| s.set_dial_number(num.clone().into()));
            start_outgoing_call(&st, &num);
        });
    }

    {
        let st = state.clone();
        store.on_send_dtmf(move |d| {
            st.touch_activity();
            let _ = st.send_at_active(&format!("AT+VTS={d}"));
        });
    }

    {
        let st = state.clone();
        store.on_check_cvoice(move || {
            st.touch_activity();
            let Some(modem) = st.active_modem() else {
                st.for_each_store(|s| {
                    s.set_active_cvoice_status("—".into());
                    s.set_voice_status("Модем не подключён для проверки AT^CVOICE?".into());
                });
                return;
            };
            let st_bg = st.clone();
            std::thread::spawn(move || {
                let _com = st_bg.com_lock.lock();
                let status = SerialSession::open(&modem.port_at, st_bg.baud_rate())
                    .map(|mut s| s.query_cvoice_status())
                    .unwrap_or_else(|_| "Ошибка COM".into());
                drop(_com);
                if let Ok(mut list) = st_bg.modems.lock() {
                    if let Some(m) = list.iter_mut().find(|x| x.modem_id == modem.modem_id) {
                        m.cvoice_status = status.clone();
                    }
                }
                let _ = slint::invoke_from_event_loop(move || {
                    st_bg.for_each_store(|s| {
                        s.set_active_cvoice_status(status.clone().into());
                        s.set_voice_status(format!("AT^CVOICE? → {status}").into());
                    });
                });
            });
        });
    }

    {
        let st = state.clone();
        store.on_enable_cvoice(move || {
            st.touch_activity();
            let res = st
                .send_at_active("AT^CVOICE=0")
                .unwrap_or_else(|e| format!("Ошибка: {e}"));
            let ok = res.contains("OK");
            let new_state = if ok { "Вкл (0)" } else { "Ошибка" };
            if ok {
                if let Some(active) = st.active_modem() {
                    if let Ok(mut list) = st.modems.lock() {
                        if let Some(m) = list.iter_mut().find(|x| x.modem_id == active.modem_id) {
                            m.cvoice_status = new_state.into();
                        }
                    }
                }
            }
            let msg = format!("AT^CVOICE=0 → {}", res.trim());
            st.for_each_store(|s| {
                if ok {
                    s.set_active_cvoice_status(new_state.into());
                }
                s.set_voice_status(msg.clone().into());
            });
        });
    }

    {
        let st = state.clone();
        store.on_toggle_mute_mic(move |muted| {
            st.touch_activity();
            st.voice.state.mute_mic.store(muted, Ordering::Relaxed);
            st.for_each_store(|s| s.set_mute_mic(muted));
        });
    }

    {
        let st = state.clone();
        store.on_toggle_mute_spk(move |muted| {
            st.touch_activity();
            st.voice.state.mute_speaker.store(muted, Ordering::Relaxed);
            st.for_each_store(|s| s.set_mute_spk(muted));
        });
    }

    {
        let st = state.clone();
        store.on_cycle_mic_device(move || {
            st.touch_activity();
            let devs = st
                .audio_inputs
                .lock()
                .map(|g| g.clone())
                .unwrap_or_else(|_| vec!["По умолчанию".into()]);
            let cur = st.voice.current_input_device();
            let cur_display = if cur.is_empty() { "По умолчанию" } else { cur.as_str() };
            let pos = devs.iter().position(|d| d == cur_display).unwrap_or(0);
            let next = devs
                .get((pos + 1) % devs.len().max(1))
                .cloned()
                .unwrap_or_else(|| "По умолчанию".into());
            st.voice.set_input_device(&next);
            if let Ok(mut s) = st.settings.lock() {
                s.audio_input_device = if next == "По умолчанию" {
                    String::new()
                } else {
                    next.clone()
                };
            }
            let _ = st.save_settings_now();
            st.for_each_store(|s| {
                s.set_selected_mic_device(next.clone().into());
                s.set_voice_status(format!("Микрофон переключён: {next}").into());
            });
        });
    }

    {
        let st = state.clone();
        store.on_cycle_spk_device(move || {
            st.touch_activity();
            let devs = st
                .audio_outputs
                .lock()
                .map(|g| g.clone())
                .unwrap_or_else(|_| vec!["По умолчанию".into()]);
            let cur = st.voice.current_output_device();
            let cur_display = if cur.is_empty() { "По умолчанию" } else { cur.as_str() };
            let pos = devs.iter().position(|d| d == cur_display).unwrap_or(0);
            let next = devs
                .get((pos + 1) % devs.len().max(1))
                .cloned()
                .unwrap_or_else(|| "По умолчанию".into());
            st.voice.set_output_device(&next);
            if let Ok(mut s) = st.settings.lock() {
                s.audio_output_device = if next == "По умолчанию" {
                    String::new()
                } else {
                    next.clone()
                };
            }
            let _ = st.save_settings_now();
            st.for_each_store(|s| {
                s.set_selected_spk_device(next.clone().into());
                s.set_voice_status(format!("Динамик переключён: {next}").into());
            });
        });
    }

    {
        let st = state.clone();
        store.on_refresh_audio_devices(move || {
            st.touch_activity();
            let (ins, outs) = VoiceService::list_audio_devices();
            let ic = ins.len().saturating_sub(1);
            let oc = outs.len().saturating_sub(1);
            if let Ok(mut g) = st.audio_inputs.lock() {
                *g = ins;
            }
            if let Ok(mut g) = st.audio_outputs.lock() {
                *g = outs;
            }
            st.for_each_store(|s| {
                s.set_voice_status(
                    format!("Найдено аудиоустройств: микрофонов {ic}, динамиков {oc}").into(),
                );
            });
        });
    }

    {
        let st = state.clone();
        store.on_play_wav(move |file| {
            st.touch_activity();
            let msg = match st.voice.queue_wav_phrase(&st.storage.sounds_dir(), file.as_str()) {
                Ok(bytes) => format!("WAV {file} поставлен в линию ({bytes} байт PCM)"),
                Err(e) => format!("Ошибка WAV: {e}"),
            };
            st.for_each_store(|s| s.set_voice_status(msg.clone().into()));
        });
    }

    {
        let st = state.clone();
        store.on_preview_wav(move |file| {
            st.touch_activity();
            let out_dev = st.voice.current_output_device();
            let msg = match VoiceService::play_wav_on_speaker(
                &st.storage.sounds_dir(),
                file.as_str(),
                100,
                &out_dev,
            ) {
                Ok(()) => format!("Прослушивание {file} на динамике ПК..."),
                Err(e) => format!("Ошибка прослушивания WAV: {e}"),
            };
            st.for_each_store(|s| s.set_voice_status(msg.clone().into()));
        });
    }

    {
        let st = state.clone();
        store.on_delete_wav(move |file| {
            st.touch_activity();
            let msg = match VoiceService::delete_wav_file(&st.storage.sounds_dir(), file.as_str()) {
                Ok(()) => format!("Файл {file} удалён из UserData/Sounds/"),
                Err(e) => format!("Ошибка удаления WAV: {e}"),
            };
            st.for_each_store(|s| s.set_voice_status(msg.clone().into()));
            st.refresh_calls_and_wavs_all();
        });
    }

    {
        let st = state.clone();
        store.on_record_wav(move |name| {
            st.touch_activity();
            let stem = name.to_string();
            let sounds_dir = st.storage.sounds_dir();
            let in_dev = st.voice.current_input_device();
            let st_bg = st.clone();
            st.for_each_store(|s| {
                s.set_voice_status("● Идёт запись с микрофона ПК (5 сек)...".into())
            });
            std::thread::spawn(move || {
                let res = VoiceService::record_mic_wav(&sounds_dir, &stem, 5, &in_dev);
                let _ = slint::invoke_from_event_loop(move || {
                    let msg = match res {
                        Ok(path) => {
                            st_bg.refresh_calls_and_wavs_all();
                            format!("Записано: {}", path.display())
                        }
                        Err(e) => format!("Ошибка записи микрофона: {e}"),
                    };
                    st_bg.for_each_store(|s| s.set_voice_status(msg.clone().into()));
                });
            });
        });
    }

    {
        let st = state.clone();
        store.on_import_wav(move || {
            st.touch_activity();
            let sounds_dir = st.storage.sounds_dir();
            let st_bg = st.clone();
            std::thread::spawn(move || {
                let outcome = match crate::platform::pick_wav_file() {
                    Some(src) => match VoiceService::import_wav_file(&src, &sounds_dir) {
                        Ok(dst) => Some(format!(
                            "Импортировано с ресэмплингом 8 кГц → {}",
                            dst.file_name().and_then(|n| n.to_str()).unwrap_or("WAV")
                        )),
                        Err(e) => Some(format!("Ошибка импорта WAV: {e}")),
                    },
                    None => None,
                };
                if let Some(msg) = outcome {
                    let _ = slint::invoke_from_event_loop(move || {
                        st_bg.refresh_calls_and_wavs_all();
                        st_bg.for_each_store(|s| s.set_voice_status(msg.clone().into()));
                    });
                }
            });
        });
    }

    {
        let st = state.clone();
        store.on_refresh_wavs(move || {
            st.touch_activity();
            st.refresh_calls_and_wavs_all();
        });
    }

    {
        let st = state.clone();
        store.on_add_call_contact(move |number| {
            st.touch_activity();
            let _ = st.db.upsert_contact("Из истории звонков", number.as_str(), "SQLite");
            st.refresh_contacts_all();
            st.refresh_calls_and_wavs_all();
        });
    }
}

fn start_outgoing_call(st: &AppRuntime, num: &str) {
    if num.is_empty() {
        return;
    }
    let dial_res = st.send_at_active(&format!("ATD{num};"));
    let _ = st.send_at_active("AT^DDSETEX=2");
    let audio_port = st.active_modem().and_then(|m| m.port_audio);
    st.voice.start_bridge(audio_port, st.baud_rate());
    if let Ok(mut guard) = st.active_call_start.lock() {
        *guard = Some((Instant::now(), num.to_string()));
    }
    st.call_answered_state.store(false, Ordering::Relaxed);
    st.call_active_state.store(true, Ordering::Relaxed);
    let status = match dial_res {
        Ok(_) => format!("Набор {num} · ожидание ответа (^CONN: / AT+CLCC)..."),
        Err(e) => format!("Локальный аудиомост ({e})"),
    };
    st.for_each_store(|s| {
        s.set_call_active(true);
        s.set_call_clcc_state("Набор номера...".into());
        s.set_voice_status(status.clone().into());
    });
}

fn hangup_active_call(st: &AppRuntime) {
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
    st.call_answered_state.store(false, Ordering::Relaxed);
    st.call_active_state.store(false, Ordering::Relaxed);
    st.for_each_store(|s| {
        s.set_call_active(false);
        s.set_call_clcc_state("Ожидание".into());
        s.set_voice_status("Вызов завершён (AT+CHUP)".into());
    });
    st.refresh_calls_and_wavs_all();
}
