use super::AppRuntime;
use crate::core::events::ModemSnapshot;
use crate::core::serial_session::SerialSession;
use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::time::Duration;

impl AppRuntime {
    /// Offloads SMS from SM + ME across all ready modems (or filtered `target_ids`) into SQLite,
    /// deletes offloaded & stuck slots when `delete_sms_from_modem` is enabled, and refreshes UI.
    pub fn offload_sms_for_modems(&self, target_ids: Option<&[String]>, manual: bool) {
        let all_modems = self.modems.lock().map(|g| g.clone()).unwrap_or_default();
        let ready_modems: Vec<ModemSnapshot> = all_modems
            .into_iter()
            .filter(|m| {
                m.sim_ready
                    && !m.port_at.is_empty()
                    && match target_ids {
                        Some(ids) => ids.iter().any(|id| id == &m.modem_id || id == &m.imei),
                        None => true,
                    }
            })
            .collect();

        if ready_modems.is_empty() {
            if manual {
                let _ = slint::invoke_from_event_loop({
                    let st = self.clone();
                    move || {
                        st.for_each_store(|s| {
                            s.set_sms_status(
                                "Готовые SIM-модемы не подключены — показаны SMS из SQLite".into(),
                            );
                        });
                        st.refresh_sms_all();
                    }
                });
            }
            return;
        }

        let (del_after, show_pop) = self
            .settings
            .lock()
            .map(|s| (s.delete_sms_from_modem, s.sms_popup_enabled))
            .unwrap_or((true, true));
        let active_id = self.active_modem().map(|m| m.modem_id);

        let mut total_read = 0usize;
        let mut total_added = 0usize;
        let mut total_deleted = 0usize;
        let mut any_error: Option<String> = None;
        let mut newest_preview: Option<(String, String, String)> = None;
        let mut active_counts: Option<(Option<(u32, u32)>, Option<(u32, u32)>)> = None;
        let mut active_diag: Option<(String, String)> = None;
        let mut sim_full_notes: Vec<String> = Vec::new();

        for modem in ready_modems {
            let voice_same = self.voice.state.active.load(Ordering::Relaxed)
                && modem.port_audio.as_deref() == Some(modem.port_at.as_str());
            if voice_same {
                continue;
            }

            let per_res: anyhow::Result<()> = (|| {
                let _com = self.com_lock.lock();
                let mut sess = SerialSession::open(&modem.port_at, self.baud_rate())?;
                let bundle = sess.sync_sms_all_storages_with_raw()?;
                total_read += bundle.decoded.len();

                let mut all_saved = true;
                for (_storage, _indices, part) in bundle.decoded {
                    match self.db.insert_sms_if_new(
                        &modem.imei,
                        "inbox",
                        &part.sender,
                        &part.body,
                        &part.timestamp,
                        true,
                        &part.pdu_hash,
                    ) {
                        Ok(inserted) => {
                            if inserted {
                                total_added += 1;
                                newest_preview = Some((
                                    part.sender,
                                    part.body,
                                    modem.label.clone(),
                                ));
                            }
                        }
                        Err(e) => {
                            all_saved = false;
                            self.db
                                .log_system("ERR", &modem.label, &format!("Ошибка записи SMS в SQLite: {e}"));
                        }
                    }
                }

                if del_after && all_saved && !bundle.raw_slots.is_empty() {
                    let mut by_storage: HashMap<String, Vec<u32>> = HashMap::new();
                    for (storage, idx) in bundle.raw_slots {
                        by_storage.entry(storage).or_default().push(idx);
                    }
                    for (storage, indices) in by_storage {
                        if !storage.is_empty() && sess.select_sms_storage(&storage).is_err() {
                            continue;
                        }
                        for idx in indices {
                            if let Ok(resp) = sess.delete_sms_index(idx) {
                                if !resp.contains("ERROR") && !resp.contains("+CMS ERROR") {
                                    total_deleted += 1;
                                }
                            }
                        }
                    }
                    let _ = sess.select_sms_storage("ME");
                }

                let counts = sess.query_sms_storage_usage();
                if let Some((used, total)) = counts.0 {
                    if total > 0 && used.saturating_mul(100) / total >= 80 {
                        let note = format!(
                            "{}: SIM-память SMS заполнена ({used} из {total})",
                            modem.label
                        );
                        self.db.log_system("WARN", &modem.label, &note);
                        sim_full_notes.push(note);
                    }
                }

                if Some(modem.modem_id.clone()) == active_id || active_counts.is_none() {
                    active_counts = Some(counts);
                    active_diag = Some(sess.query_sms_diagnostics());
                }
                Ok(())
            })();

            if let Err(e) = per_res {
                let err_txt = format!("{}: {e}", modem.label);
                self.db.log_system("WARN", &modem.label, &format!("Выгрузка SMS: {e}"));
                any_error = Some(err_txt);
            }
        }

        if total_added > 0 || total_deleted > 0 {
            self.db.log_system(
                "INFO",
                "SMS",
                &format!(
                    "Выгружено с модемов: прочитано {total_read}, новых +{total_added}, очищено слотов: {total_deleted}"
                ),
            );
        }

        let st_ui = self.clone();
        let sim_warn_joined = sim_full_notes.join(" · ");
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(counts) = active_counts {
                if let Ok(mut u) = st_ui.sms_storage_usage.lock() {
                    *u = counts;
                }
            }
            if let Some((cnmi, cpms)) = active_diag {
                if let Ok(mut d) = st_ui.sms_diag_state.lock() {
                    d.0 = cnmi.clone();
                    d.1 = cpms.clone();
                }
                st_ui.for_each_store(|s| {
                    s.set_sms_diag_cnmi(cnmi.clone().into());
                    s.set_sms_diag_cpms(cpms.clone().into());
                });
            }
            let status = if let Some(err) = any_error {
                format!("Синхр. SMS: +{total_added} новых (ошибка: {err})")
            } else if total_deleted > 0 {
                format!(
                    "Выгружено в SQLite: +{total_added} новых (очищено слотов: {total_deleted})"
                )
            } else if manual || total_added > 0 {
                format!("Синхронизация SIM+Модем завершена (прочитано {total_read}, +{total_added} новых)")
            } else {
                String::new()
            };
            if !status.is_empty() {
                st_ui.for_each_store(|s| s.set_sms_status(status.clone().into()));
            }
            st_ui.for_each_store(|s| s.set_sms_sim_warning(sim_warn_joined.clone().into()));
            st_ui.refresh_sms_all();
            st_ui.refresh_debug_all();

            if show_pop {
                if let Some((sender, body, m_lbl)) = newest_preview {
                    let sender_disp = match st_ui.db.lookup_contact_name(&sender) {
                        Some(name) if !name.trim().is_empty() => format!("{name} ({sender})"),
                        _ => sender,
                    };
                    st_ui.show_popup("sms", "Новое SMS", &sender_disp, &body, &m_lbl);
                }
            }
        });
    }

    /// Runs once per attached `(imei, imsi)` session when `auto_sync_sms_on_attach` is enabled.
    pub fn try_auto_offload_attached_modems(&self, modems: &[ModemSnapshot]) {
        let enabled = self
            .settings
            .lock()
            .map(|s| s.auto_sync_sms_on_attach)
            .unwrap_or(true);
        if !enabled {
            return;
        }

        let mut target_ids = Vec::new();
        if let Ok(mut guard) = self.sms_auto_offloaded_keys.lock() {
            for m in modems.iter().filter(|m| m.sim_ready && !m.port_at.is_empty()) {
                let key = format!("{}:{}", m.imei, m.imsi);
                if guard.insert(key) {
                    target_ids.push(m.modem_id.clone());
                }
            }
        }
        if !target_ids.is_empty() {
            self.offload_sms_for_modems(Some(&target_ids), false);
        }
    }

    /// Attempts `AT+CPIN=` at most once per modem session when SIM PIN is required and enabled in settings.
    pub fn try_auto_unlock_sim_pins(&self, modems: &[ModemSnapshot]) {
        let (enabled, pin_obf) = self
            .settings
            .lock()
            .map(|s| (s.auto_unlock_sim_pin, s.sim_pin_obf.clone()))
            .unwrap_or((false, String::new()));
        if !enabled {
            return;
        }
        let pin = self.unprotect_setting_secret(&pin_obf);
        if pin.trim().is_empty() {
            return;
        }

        let mut any_unlocked = false;
        for m in modems.iter().filter(|m| m.sim_pin_required && !m.port_at.is_empty()) {
            let claimed = self
                .pin_attempted_keys
                .lock()
                .map(|mut g| g.insert(m.imei.clone()))
                .unwrap_or(false);
            if !claimed {
                continue;
            }
            let unlock_res = {
                let _com = self.com_lock.lock();
                SerialSession::open(&m.port_at, self.baud_rate())
                    .and_then(|mut sess| sess.unlock_sim_pin(&pin))
            };
            match unlock_res {
                Ok(true) => {
                    any_unlocked = true;
                    self.db.log_operation(&m.label, "Авто-PIN SIM", "SIM разблокирована");
                    self.db
                        .log_system("INFO", &m.label, "Автоматический ввод PIN-кода SIM выполнен успешно");
                }
                Ok(false) => {
                    self.db.log_operation(&m.label, "Авто-PIN SIM", "Отклонён модемом (повтор заблокирован)");
                    self.db.log_system(
                        "WARN",
                        &m.label,
                        "Неверный PIN-код SIM! Повторная автопопытка отключена до переподключения во избежание PUK",
                    );
                }
                Err(e) => {
                    self.db
                        .log_system("WARN", &m.label, &format!("Ошибка авто-PIN SIM: {e}"));
                }
            }
        }
        if any_unlocked {
            self.rescan_flag.store(true, Ordering::SeqCst);
        }
    }

    pub fn check_pending_missed_call(&self, sess: &mut SerialSession) {
        let pending_elapsed = self
            .incoming_call_pending
            .lock()
            .ok()
            .and_then(|g| g.as_ref().filter(|p| !p.4).map(|p| p.3.elapsed()));
        let Some(elapsed) = pending_elapsed else {
            return;
        };
        if elapsed < Duration::from_secs(6) {
            return;
        }
        let ended = if elapsed >= Duration::from_secs(45) {
            true
        } else if let Ok(None) = sess.query_call_state_clcc() {
            self.empty_clcc_streak.fetch_add(1, Ordering::Relaxed) + 1 >= 2
        } else {
            self.empty_clcc_streak.store(0, Ordering::Relaxed);
            false
        };
        if ended {
            self.log_pending_missed_call("Входящий звонок пропущен (абонент сбросил)");
        }
    }

    pub fn log_pending_missed_call(&self, reason: &str) {
        self.empty_clcc_streak.store(0, Ordering::Relaxed);
        let taken = self
            .incoming_call_pending
            .lock()
            .ok()
            .and_then(|mut g| g.take());
        if let Some((imei, label, num, _, false)) = taken {
            let _ = self.db.insert_call(&imei, &label, &num, "Пропущенный", 0);
            self.db.log_system("INFO", &label, &format!("{reason}: {num}"));
            if let Ok(mut dir) = self.call_direction_state.lock() {
                *dir = "Исходящий".into();
            }
            let st_u = self.clone();
            let _ = slint::invoke_from_event_loop(move || {
                st_u.refresh_calls_and_wavs_all();
                st_u.refresh_debug_all();
            });
        }
    }

    pub fn finalize_ended_call(
        &self,
        modem_opt: Option<&ModemSnapshot>,
        duration_sec: u32,
        reason: &str,
    ) {
        self.voice.stop_bridge();
        self.empty_clcc_streak.store(0, Ordering::Relaxed);
        if let Ok(mut pending) = self.incoming_call_pending.lock() {
            *pending = None;
        }
        let direction = self
            .call_direction_state
            .lock()
            .map(|mut d| {
                let cur = d.clone();
                *d = "Исходящий".into();
                cur
            })
            .unwrap_or_else(|_| "Исходящий".into());
        let mut logged_num = String::new();
        let mut fallback_dur = duration_sec;
        if let Ok(mut guard) = self.active_call_start.lock() {
            if let Some((started, num)) = guard.take() {
                logged_num = num;
                if fallback_dur == 0 {
                    fallback_dur = started.elapsed().as_secs() as u32;
                }
            }
        }
        let (imei, label) = modem_opt
            .map(|m| (m.imei.as_str(), m.label.as_str()))
            .unwrap_or(("OFFLINE", "Модем"));
        if !logged_num.is_empty() {
            let _ = self
                .db
                .insert_call(imei, label, &logged_num, &direction, fallback_dur);
        }
        self.call_answered_state.store(false, Ordering::Relaxed);
        self.call_active_state.store(false, Ordering::Relaxed);
        self.db.log_system(
            "URC",
            label,
            &format!("{reason} (длит. {fallback_dur} с)"),
        );
        let status_line = format!("{reason} ({fallback_dur} с)");
        let st_u = self.clone();
        let _ = slint::invoke_from_event_loop(move || {
            st_u.for_each_store(|s| {
                s.set_call_active(false);
                s.set_call_duration_text("00:00".into());
                s.set_call_clcc_state("Завершён".into());
                s.set_voice_status(status_line.clone().into());
            });
            st_u.refresh_calls_and_wavs_all();
            st_u.refresh_debug_all();
        });
    }
}
