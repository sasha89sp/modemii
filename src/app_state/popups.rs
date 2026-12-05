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
            let _ = st_acc.send_at_active("ATA");
            let _ = st_acc.send_at_active("AT^DDSETEX=2");
            let audio_port = st_acc.active_modem().and_then(|m| m.port_audio);
            st_acc.voice.start_bridge(audio_port, st_acc.baud_rate());
            if let Ok(mut guard) = st_acc.active_call_start.lock() {
                *guard = Some((std::time::Instant::now(), sender_acc.clone()));
            }
            st_acc.call_answered_state.store(true, Ordering::Relaxed);
            st_acc.call_active_state.store(true, Ordering::Relaxed);
            st_acc.for_each_store(|s| {
                s.set_call_active(true);
                s.set_call_duration_text("Разговор · 00:00 (0 с)".into());
                s.set_call_clcc_state("Разговор (ATA)".into());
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
            st_rej.call_answered_state.store(false, Ordering::Relaxed);
            st_rej.call_active_state.store(false, Ordering::Relaxed);
            st_rej.for_each_store(|s| {
                s.set_call_active(false);
                s.set_call_duration_text("00:00".into());
            });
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
        BuilderModuleConfig { id: "network".into(), enabled: true, span: 3 },
        BuilderModuleConfig { id: "ussd".into(), enabled: true, span: 1 },
        BuilderModuleConfig { id: "sms".into(), enabled: true, span: 2 },
        BuilderModuleConfig { id: "calls".into(), enabled: true, span: 3 },
        BuilderModuleConfig { id: "multimodem".into(), enabled: false, span: 3 },
        BuilderModuleConfig { id: "scenarios".into(), enabled: false, span: 2 },
        BuilderModuleConfig { id: "contacts".into(), enabled: false, span: 1 },
        BuilderModuleConfig { id: "terminal".into(), enabled: false, span: 2 },
        BuilderModuleConfig { id: "debug".into(), enabled: false, span: 2 },
    ]
}

pub fn merge_builder_with_defaults(saved: &[BuilderModuleConfig]) -> Vec<BuilderModuleConfig> {
    if saved.is_empty() {
        return default_builder_items();
    }
    let mut out = Vec::new();
    for s in saved {
        out.push(s.clone());
    }
    for def in default_builder_items() {
        if !out.iter().any(|x| x.id == def.id) {
            out.push(BuilderModuleConfig {
                id: def.id,
                enabled: false,
                span: def.span,
            });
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
