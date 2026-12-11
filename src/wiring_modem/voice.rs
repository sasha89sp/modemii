use crate::app_state::AppRuntime;
use crate::core::serial_session::SerialSession;
use crate::core::voice_service::VoiceService;
use crate::AppStore;
use std::sync::atomic::Ordering;
use std::time::Instant;

pub fn wire_voice(store: &AppStore<'_>, state: &AppRuntime) {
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
            let num = sanitize_phone_number(number.as_str());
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
        store.on_paste_dial_number(move || {
            st.touch_activity();
            match crate::platform::read_from_clipboard() {
                Ok(raw) => {
                    let clean = sanitize_phone_number(&raw);
                    if clean.is_empty() {
                        st.for_each_store(|s| s.set_voice_status("В буфере обмена нет номера телефона".into()));
                    } else {
                        st.for_each_store(|s| {
                            s.set_dial_number(clean.clone().into());
                            s.set_voice_status(format!("Вставлен номер: {clean}").into());
                        });
                    }
                }
                Err(e) => st.for_each_store(|s| s.set_voice_status(format!("Ошибка буфера обмена: {e}").into())),
            }
        });
    }

    {
        let st = state.clone();
        store.on_clear_dial_number(move || {
            st.touch_activity();
            st.for_each_store(|s| s.set_dial_number("".into()));
        });
    }

    {
        let st = state.clone();
        store.on_paste_sms_recipient(move || {
            st.touch_activity();
            if let Ok(raw) = crate::platform::read_from_clipboard() {
                let clean = sanitize_phone_number(&raw);
                if !clean.is_empty() {
                    st.for_each_store(|s| s.set_sms_recipient_input(clean.clone().into()));
                }
            }
        });
    }

    {
        let st = state.clone();
        store.on_paste_contact_number(move || {
            st.touch_activity();
            if let Ok(raw) = crate::platform::read_from_clipboard() {
                let clean = sanitize_phone_number(&raw);
                if !clean.is_empty() {
                    st.for_each_store(|s| s.set_contact_number_input(clean.clone().into()));
                }
            }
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
        store.on_adjust_call_speaker_gain(move |delta| {
            st.touch_activity();
            let next = st
                .settings
                .lock()
                .map(|mut s| {
                    let v = (s.call_speaker_gain_pct as i32 + delta).clamp(25, 300) as u32;
                    s.call_speaker_gain_pct = v;
                    v
                })
                .unwrap_or(160);
            st.voice.state.speaker_gain_pct.store(next, Ordering::Relaxed);
            let _ = st.save_settings_now();
            st.for_each_store(|s| {
                s.set_call_speaker_gain_pct(next as i32);
                s.set_voice_status(format!("Усиление динамика разговора: {next}%").into());
            });
        });
    }

    {
        let st = state.clone();
        store.on_adjust_call_mic_gain(move |delta| {
            st.touch_activity();
            let next = st
                .settings
                .lock()
                .map(|mut s| {
                    let v = (s.call_mic_gain_pct as i32 + delta).clamp(25, 250) as u32;
                    s.call_mic_gain_pct = v;
                    v
                })
                .unwrap_or(120);
            st.voice.state.mic_gain_pct.store(next, Ordering::Relaxed);
            let _ = st.save_settings_now();
            st.for_each_store(|s| {
                s.set_call_mic_gain_pct(next as i32);
                s.set_voice_status(format!("Усиление микрофона: {next}%").into());
            });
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

pub fn sanitize_phone_number(raw: &str) -> String {
    let filtered: String = raw
        .chars()
        .filter(|c| c.is_ascii_digit() || matches!(c, '+' | '*' | '#'))
        .collect();
    if let Some(stripped) = filtered.strip_prefix("+7+7") {
        format!("+7{stripped}")
    } else if filtered.starts_with("++") {
        format!("+{}", filtered.trim_start_matches('+'))
    } else {
        filtered
    }
}

fn start_outgoing_call(st: &AppRuntime, raw_num: &str) {
    let num = sanitize_phone_number(raw_num);
    if num.is_empty() {
        return;
    }
    st.for_each_store(|s| s.set_dial_number(num.clone().into()));
    let dial_res = st.send_at_active(&format!("ATD{num};"));
    let _ = st.send_at_active("AT^DDSETEX=2");
    let _ = st.send_at_active("AT+CLVL=5");
    let audio_port = st.active_modem().and_then(|m| m.port_audio);
    st.voice.start_bridge(audio_port, st.baud_rate());
    if let Ok(mut p) = st.incoming_call_pending.lock() { *p = None; }
    if let Ok(mut d) = st.call_direction_state.lock() { *d = "Исходящий".into(); }
    if let Ok(mut guard) = st.active_call_start.lock() { *guard = Some((Instant::now(), num.clone())); }
    st.empty_clcc_streak.store(0, Ordering::Relaxed);
    st.call_answered_state.store(false, Ordering::Relaxed);
    st.call_active_state.store(true, Ordering::Relaxed);
    let status = match dial_res {
        Ok(_) => format!("Набор {num} · ожидание ответа (^CONN: / AT+CLCC)..."),
        Err(e) => format!("Локальный аудиомост ({e})"),
    };
    st.for_each_store(|s| {
        s.set_call_active(true);
        s.set_call_duration_text("Вызов · 00:00 (0 с)".into());
        s.set_call_clcc_state("Набор номера...".into());
        s.set_voice_status(status.clone().into());
    });
}

fn hangup_active_call(st: &AppRuntime) {
    let _ = st.send_at_active("AT+CHUP");
    st.voice.stop_bridge();
    st.empty_clcc_streak.store(0, Ordering::Relaxed);
    if let Ok(mut p) = st.incoming_call_pending.lock() { *p = None; }
    let dir = st.call_direction_state.lock()
        .map(|mut d| std::mem::replace(&mut *d, "Исходящий".into()))
        .unwrap_or_else(|_| "Исходящий".into());
    if let Ok(mut guard) = st.active_call_start.lock() {
        if let Some((started, num)) = guard.take() {
            let dur = started.elapsed().as_secs() as u32;
            let (imei, label) = st.active_modem().map(|m| (m.imei, m.label)).unwrap_or_else(|| ("OFFLINE".into(), "Локально".into()));
            let _ = st.db.insert_call(&imei, &label, &num, &dir, dur);
        }
    }
    st.call_answered_state.store(false, Ordering::Relaxed);
    st.call_active_state.store(false, Ordering::Relaxed);
    st.for_each_store(|s| {
        s.set_call_active(false);
        s.set_call_duration_text("00:00".into());
        s.set_call_clcc_state("Ожидание".into());
        s.set_voice_status("Вызов завершён (AT+CHUP)".into());
    });
    st.refresh_calls_and_wavs_all();
}
