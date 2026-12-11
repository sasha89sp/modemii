use super::AppRuntime;
use crate::core::events::ModemEvent;
use crate::core::storage::BuilderModuleConfig;
use crate::core::voice_service::VoiceService;
use crate::core::webdav::{SyncMode, WebDavClient, WebDavConfig};
use crate::{BuilderCellData, BuilderRowData, FluentTheme, PopupWindow};
use chrono::Local;
use slint::{ComponentHandle, ModelRc, VecModel};
use std::cell::RefCell;
use std::sync::atomic::Ordering;

thread_local! {
    static ACTIVE_POPUP: RefCell<Option<PopupWindow>> = const { RefCell::new(None) };
}

impl AppRuntime {
    pub fn trigger_webdav_auto_sync(&self) {
        let local_s = match self.settings.lock() {
            Ok(s) => s.clone(),
            Err(_) => return,
        };
        if !local_s.webdav_auto_sync
            || local_s.webdav_url.trim().is_empty()
            || local_s.webdav_user.trim().is_empty()
        {
            return;
        }
        let cfg = WebDavConfig {
            base_url: local_s.webdav_url.clone(),
            remote_dir: local_s.webdav_remote_dir.clone(),
            username: local_s.webdav_user.clone(),
            app_password: self.unprotect_setting_secret(&local_s.webdav_pass_obf),
        };
        let inc_db = local_s.webdav_include_db;
        let st_bg = self.clone();
        self.spawn_async(async move {
            let client = WebDavClient::new(cfg);
            let (wd_state, msg) = match client
                .sync_bundle_safe(&st_bg.storage, &st_bg.db, &local_s, inc_db, SyncMode::Upload)
                .await
            {
                Ok(outcome) => (
                    if outcome.db_conflict_detected { "error" } else { "ok" },
                    format!("WebDAV OK ({})", Local::now().format("%H:%M")),
                ),
                Err(e) => ("error", format!("Авто-WebDAV ошибка: {e}")),
            };
            st_bg.event_bus.publish(ModemEvent::WebDavSynced {
                timestamp: Local::now().format("%H:%M:%S").to_string(),
                status: msg.clone(),
            });
            let _ = slint::invoke_from_event_loop(move || {
                st_bg.set_webdav_status_all(wd_state, &msg);
            });
        });
    }

    /// Creates a full portable snapshot backup (`settings.json` + `VACUUM INTO` DB + Excel)
    /// and optionally uploads it to WebDAV `backups/<stamp>/`.
    pub fn trigger_scheduled_backup(&self, manual: bool) {
        let dir = match self.storage.create_scheduled_full_backup(&self.db) {
            Ok(d) => d,
            Err(e) => {
                let err_msg = format!("Ошибка бэкапа: {e}");
                self.db.log_system("ERR", "Backup", &err_msg);
                self.for_each_store(|s| s.set_scheduled_backup_status(err_msg.clone().into()));
                return;
            }
        };
        let now_epoch = super::now_epoch_secs() as i64;
        let stamp_txt = Local::now().format("%d.%m %H:%M").to_string();
        let (upload_wd, wd_url, wd_user, wd_pass_obf, wd_dir) = self
            .settings
            .lock()
            .map(|mut s| {
                s.last_scheduled_backup_epoch = now_epoch;
                (
                    s.scheduled_backup_upload_webdav,
                    s.webdav_url.clone(),
                    s.webdav_user.clone(),
                    s.webdav_pass_obf.clone(),
                    s.webdav_remote_dir.clone(),
                )
            })
            .unwrap_or((false, String::new(), String::new(), String::new(), String::new()));
        let _ = self.save_settings_now();

        let dir_name = dir
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("scheduled")
            .to_string();
        let prefix = if manual { "Ручной бэкап" } else { "Автобэкап" };
        let base_msg = format!("{prefix} OK ({stamp_txt}) → {dir_name}");
        self.db.log_system("INFO", "Backup", &base_msg);
        self.for_each_store(|s| s.set_scheduled_backup_status(base_msg.clone().into()));
        self.apply_settings_all();

        if upload_wd && !wd_url.trim().is_empty() && !wd_user.trim().is_empty() {
            let cfg = WebDavConfig {
                base_url: wd_url,
                remote_dir: wd_dir,
                username: wd_user,
                app_password: self.unprotect_setting_secret(&wd_pass_obf),
            };
            let st_bg = self.clone();
            self.spawn_async(async move {
                let client = WebDavClient::new(cfg);
                let msg = match client.upload_backup_folder(&dir).await {
                    Ok(n) => format!("{prefix} + WebDAV OK ({stamp_txt}, {n} ф.)"),
                    Err(e) => format!("{prefix} сохранён локально, WebDAV ошибка: {e}"),
                };
                st_bg.db.log_system("INFO", "Backup", &msg);
                let _ = slint::invoke_from_event_loop(move || {
                    st_bg.for_each_store(|s| s.set_scheduled_backup_status(msg.clone().into()));
                });
            });
        }
    }

    /// Plays configured custom WAV alert (scaled by 0..100% volume) or falls back to Windows beep.
    pub fn play_notification_sound(&self, is_call: bool, ignore_enabled_flag: bool) {
        let (enabled, file, volume, out_dev) = self
            .settings
            .lock()
            .map(|s| {
                if is_call {
                    (
                        s.call_ringtone_enabled,
                        s.call_ringtone_file.clone(),
                        s.call_ringtone_volume,
                        s.audio_output_device.clone(),
                    )
                } else {
                    (
                        s.sms_sound_enabled,
                        s.sms_sound_file.clone(),
                        s.sms_sound_volume,
                        s.audio_output_device.clone(),
                    )
                }
            })
            .unwrap_or((true, String::new(), 80, String::new()));

        if !ignore_enabled_flag && !enabled {
            return;
        }
        if !file.trim().is_empty() {
            if VoiceService::play_wav_on_speaker(
                &self.storage.sounds_dir(),
                file.trim(),
                volume,
                &out_dev,
            )
            .is_ok()
            {
                return;
            }
        }
        crate::platform::play_alert_beep();
    }

    pub fn show_popup(
        &self,
        kind: &str,
        headline: &str,
        sender: &str,
        body: &str,
        modem_label: &str,
    ) {
        self.play_notification_sound(kind == "call", false);

        let Ok(popup) = PopupWindow::new() else { return };
        apply_system_accent_to_theme(&popup.global::<FluentTheme>());
        popup.global::<FluentTheme>().set_dark(self.effective_dark_theme());
        popup.set_kind(kind.into());
        popup.set_headline(headline.into());
        popup.set_sender_text(sender.into());
        popup.set_body_text(body.into());
        popup.set_modem_label(modem_label.into());

        let wp_acc = popup.as_weak();
        let st_acc = self.clone();
        let sender_acc = sender.to_string();
        popup.on_accept_call(move || {
            let mut raw_num = sender_acc.clone();
            if let Ok(mut guard) = st_acc.incoming_call_pending.lock() {
                if let Some(ref mut pending) = *guard {
                    raw_num = pending.2.clone();
                    pending.4 = true;
                }
            }
            if let Ok(mut dir) = st_acc.call_direction_state.lock() {
                *dir = "Входящий".into();
            }
            let _ = st_acc.send_at_active("ATA");
            let _ = st_acc.send_at_active("AT^DDSETEX=2");
            let _ = st_acc.send_at_active("AT+CLVL=5");
            let audio_port = st_acc.active_modem().and_then(|m| m.port_audio);
            st_acc.voice.start_bridge(audio_port, st_acc.baud_rate());
            if let Ok(mut guard) = st_acc.active_call_start.lock() {
                *guard = Some((std::time::Instant::now(), raw_num));
            }
            st_acc.empty_clcc_streak.store(0, Ordering::Relaxed);
            st_acc.call_answered_state.store(true, Ordering::Relaxed);
            st_acc.call_active_state.store(true, Ordering::Relaxed);
            st_acc.for_each_store(|s| {
                s.set_call_active(true);
                s.set_call_duration_text("Разговор · 00:00 (0 с)".into());
                s.set_call_clcc_state("Разговор (ATA · Входящий)".into());
            });
            if let Some(mw) = st_acc
                .main_weak
                .lock()
                .ok()
                .and_then(|g| g.clone())
                .and_then(|w| w.upgrade())
            {
                mw.set_active_tab("calls".into());
                let _ = mw.show();
            }
            if let Some(p) = wp_acc.upgrade() {
                let _ = p.hide();
            }
        });

        let wp_rej = popup.as_weak();
        let st_rej = self.clone();
        popup.on_reject_call(move || {
            let _ = st_rej.send_at_active("AT+CHUP");
            st_rej.voice.stop_bridge();
            if let Ok(mut guard) = st_rej.incoming_call_pending.lock() {
                if let Some((imei, label, num, _, false)) = guard.take() {
                    let _ = st_rej.db.insert_call(&imei, &label, &num, "Пропущенный", 0);
                }
            }
            if let Ok(mut dir) = st_rej.call_direction_state.lock() {
                *dir = "Исходящий".into();
            }
            st_rej.call_answered_state.store(false, Ordering::Relaxed);
            st_rej.call_active_state.store(false, Ordering::Relaxed);
            st_rej.for_each_store(|s| {
                s.set_call_active(false);
                s.set_call_duration_text("00:00".into());
            });
            st_rej.refresh_calls_and_wavs_all();
            if let Some(p) = wp_rej.upgrade() {
                let _ = p.hide();
            }
        });

        let wp_sil = popup.as_weak();
        popup.on_silence_call(move || {
            if let Some(p) = wp_sil.upgrade() {
                let _ = p.hide();
            }
        });

        let wp_open = popup.as_weak();
        let st_open = self.clone();
        let target_tab = if kind == "call" { "calls" } else { "sms" }.to_string();
        popup.on_open_app(move || {
            st_open.in_tray.store(false, Ordering::Relaxed);
            st_open.touch_activity();
            if let Some(mw) = st_open
                .main_weak
                .lock()
                .ok()
                .and_then(|g| g.clone())
                .and_then(|w| w.upgrade())
            {
                mw.set_active_tab(target_tab.clone().into());
                let _ = mw.show();
            }
            if let Some(p) = wp_open.upgrade() {
                let _ = p.hide();
            }
        });

        let wp_mr = popup.as_weak();
        popup.on_mark_read(move || {
            if let Some(p) = wp_mr.upgrade() {
                let _ = p.hide();
            }
        });

        let wp_dis = popup.as_weak();
        popup.on_dismiss(move || {
            if let Some(p) = wp_dis.upgrade() {
                let _ = p.hide();
            }
        });

        let _ = popup.show();
        ACTIVE_POPUP.with(|cell| {
            *cell.borrow_mut() = Some(popup);
        });
    }
}

pub fn module_title(id: &str) -> &'static str {
    match id {
        "network" => "Модем и сеть",
        "multimodem" => "Мультимодем",
        "sms" => "SMS",
        "ussd" => "USSD",
        "calls" => "Звонки",
        "scenarios" => "Сценарии и Excel",
        "contacts" => "Контакты",
        "terminal" => "AT-терминал",
        "debug" => "Отладка и диагностика",
        "webdav" => "WebDAV",
        "settings" => "Настройки",
        "builder" => "Конструктор рабочего стола",
        _ => "Модуль",
    }
}

pub fn default_builder_items() -> Vec<BuilderModuleConfig> {
    vec![
        BuilderModuleConfig::with_rect("network", true, 2, 16, 16, 560, 420, 1),
        BuilderModuleConfig::with_rect("ussd", true, 1, 592, 16, 460, 420, 2),
        BuilderModuleConfig::with_rect("sms", true, 2, 16, 452, 560, 520, 3),
        BuilderModuleConfig::with_rect("calls", true, 2, 592, 452, 460, 520, 4),
        BuilderModuleConfig::with_rect("multimodem", false, 3, 16, 16, 860, 400, 5),
        BuilderModuleConfig::with_rect("scenarios", false, 2, 48, 48, 620, 480, 6),
        BuilderModuleConfig::with_rect("contacts", false, 1, 80, 80, 500, 460, 7),
        BuilderModuleConfig::with_rect("terminal", false, 2, 112, 112, 560, 400, 8),
        BuilderModuleConfig::with_rect("debug", false, 2, 144, 144, 620, 480, 9),
    ]
}

/// Tiles all currently enabled mini-windows into a tidy 2-column grid with snap alignment.
pub fn auto_tile_builder_items(items: &mut [BuilderModuleConfig]) {
    let mut col = 0i32;
    let mut y_cursor = 16i32;
    let mut row_max_h = 0i32;
    let col_w = 500i32;
    let gap = 16i32;
    let mut z = 1i32;
    for it in items.iter_mut() {
        if it.width < 320 {
            it.width = col_w;
        }
        if it.height < 260 {
            it.height = 440;
        }
        if !it.enabled {
            continue;
        }
        it.minimized = false;
        it.width = col_w;
        it.height = it.height.clamp(380, 540);
        it.x = 16 + col * (col_w + gap);
        it.y = y_cursor;
        it.z_order = z;
        z += 1;
        row_max_h = row_max_h.max(it.height);
        col += 1;
        if col >= 2 {
            col = 0;
            y_cursor += row_max_h + gap;
            row_max_h = 0;
        }
    }
}

pub fn merge_builder_with_defaults(saved: &[BuilderModuleConfig]) -> Vec<BuilderModuleConfig> {
    if saved.is_empty() {
        return default_builder_items();
    }
    let mut out: Vec<BuilderModuleConfig> = saved.to_vec();
    let needs_legacy_layout = out.iter().any(|m| m.enabled && m.width < 320);
    for (idx, it) in out.iter_mut().enumerate() {
        if it.z_order <= 0 {
            it.z_order = (idx as i32) + 1;
        }
        if it.width < 320 {
            it.width = 500;
        }
        if it.height < 240 {
            it.height = 440;
        }
    }
    if needs_legacy_layout {
        auto_tile_builder_items(&mut out);
    }
    for def in default_builder_items() {
        if !out.iter().any(|x| x.id == def.id) {
            let mut add = def;
            add.enabled = false;
            out.push(add);
        }
    }
    out
}

/// Applies the Windows system accent color (DWM AccentColor / ColorizationColor) to FluentTheme.
pub fn apply_system_accent_to_theme(theme: &FluentTheme<'_>) {
    if let Some((r, g, b)) = crate::platform::read_system_accent_rgb() {
        let brighten = |c: u8, d: u8| c.saturating_add(d);
        let darken = |c: u8, d: u8| c.saturating_sub(d);
        theme.set_accent(slint::Color::from_rgb_u8(r, g, b));
        theme.set_accent_hover(slint::Color::from_rgb_u8(
            brighten(r, 16),
            brighten(g, 16),
            brighten(b, 16),
        ));
        theme.set_accent_pressed(slint::Color::from_rgb_u8(
            darken(r, 16),
            darken(g, 16),
            darken(b, 16),
        ));
        theme.set_accent_soft_dark(slint::Color::from_argb_u8(45, r, g, b));
        theme.set_accent_soft_light(slint::Color::from_argb_u8(32, r, g, b));
        theme.set_accent_text_dark(slint::Color::from_rgb_u8(
            brighten(r, 64),
            brighten(g, 64),
            brighten(b, 64),
        ));
        theme.set_accent_text_light(slint::Color::from_rgb_u8(
            darken(r, 18),
            darken(g, 18),
            darken(b, 18),
        ));
    }
}

/// Packs enabled builder modules into 1/2/3-column horizontal grid rows (or 1-column on narrow screens).
pub fn pack_builder_rows(
    items: &[BuilderModuleConfig],
    single_column: bool,
) -> Vec<BuilderRowData> {
    if single_column {
        return items
            .iter()
            .filter(|m| m.enabled)
            .map(|it| BuilderRowData {
                cells: ModelRc::new(VecModel::from(vec![BuilderCellData {
                    id: it.id.clone().into(),
                    span: 3,
                }])),
            })
            .collect();
    }

    let mut rows = Vec::new();
    let mut cur: Vec<BuilderCellData> = Vec::new();
    let mut cur_span = 0i32;

    let flush = |cur: &mut Vec<BuilderCellData>, rows: &mut Vec<BuilderRowData>| {
        if cur.is_empty() {
            return;
        }
        let cells = std::mem::take(cur);
        rows.push(BuilderRowData {
            cells: ModelRc::new(VecModel::from(cells)),
        });
    };

    for it in items.iter().filter(|m| m.enabled) {
        let sp = (it.span as i32).clamp(1, 3);
        if !cur.is_empty() && (cur_span + sp > 3 || cur.len() >= 3) {
            flush(&mut cur, &mut rows);
            cur_span = 0;
        }
        cur.push(BuilderCellData {
            id: it.id.clone().into(),
            span: sp,
        });
        cur_span += sp;
    }
    flush(&mut cur, &mut rows);
    rows
}
