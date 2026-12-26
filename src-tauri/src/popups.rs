use crate::dto::PopupAlertDto;
use crate::state::AppState;
use tauri::{AppHandle, Wry};

/// Shows a desktop always-on-top notification directly from Rust (works even if main WebView2
/// is suspended in the tray), plays the configured alert sound, and auto-dismisses SMS alerts.
pub fn trigger_rust_popup(app: &AppHandle<Wry>, st: &AppState, alert: PopupAlertDto) {
    let (should_show_popup, should_play_sound, sounds_dir, sound_file, corner, timeout_sec, list) = {
        let Ok(mut g) = st.inner.lock() else {
            return;
        };
        let is_sms = alert.kind == "sms";
        let show = if is_sms {
            g.settings.sms_popup_enabled
        } else {
            g.settings.call_ringtone_enabled
        };
        let play = if is_sms {
            g.settings.sms_sound_enabled
        } else {
            g.settings.call_ringtone_enabled
        };
        let file = if is_sms {
            g.settings.sms_sound_file.clone()
        } else {
            g.settings.call_ringtone_file.clone()
        };
        let corner = if g.settings.popup_corner.is_empty() {
            "bottom-right".to_string()
        } else {
            g.settings.popup_corner.clone()
        };
        let timeout_sec = if g.settings.sms_popup_timeout_sec >= 3 {
            g.settings.sms_popup_timeout_sec
        } else {
            10
        };
        if show {
            g.popups.retain(|p| p.id != alert.id);
            g.popups.push(alert.clone());
            if g.popups.len() > 4 {
                let overflow = g.popups.len() - 4;
                g.popups.drain(0..overflow);
            }
        }
        (
            show,
            play,
            g.storage.sounds_dir(),
            file,
            corner,
            timeout_sec,
            g.popups.clone(),
        )
    };

    if should_play_sound {
        let kind = alert.kind.clone();
        std::thread::spawn(move || {
            let _ = crate::sound::play_alert_sound(&sounds_dir, &sound_file, &kind);
        });
    }

    if should_show_popup {
        sync_popup_overlay(app, &list, &corner);
        if alert.kind == "sms" {
            let app_clone = app.clone();
            let id = alert.id.clone();
            let inner = st.inner.clone();
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_secs(timeout_sec as u64));
                let (remaining, corner) = {
                    let Ok(mut g) = inner.lock() else {
                        return;
                    };
                    let before = g.popups.len();
                    g.popups.retain(|p| p.id != id);
                    if g.popups.len() == before {
                        return;
                    }
                    let c = if g.settings.popup_corner.is_empty() {
                        "bottom-right".to_string()
                    } else {
                        g.settings.popup_corner.clone()
                    };
                    (g.popups.clone(), c)
                };
                sync_popup_overlay(&app_clone, &remaining, &corner);
            });
        }
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn position_popup_window(
    app: &AppHandle<Wry>,
    win: &tauri::WebviewWindow<Wry>,
    logical_w: f64,
    logical_h: f64,
    corner: &str,
) {
    use tauri::{LogicalSize, PhysicalPosition};

    let _ = win.set_size(LogicalSize::new(logical_w, logical_h));

    if let Some(mon) = win
        .current_monitor()
        .ok()
        .flatten()
        .or_else(|| app.primary_monitor().ok().flatten())
    {
        let scale = mon.scale_factor().max(1.0);
        let wa = mon.work_area();
        let win_w_px = (logical_w * scale).round() as i32;
        let win_h_px = (logical_h * scale).round() as i32;
        let margin_px = (12.0 * scale).round() as i32;

        let (x, y) = match corner {
            "top-right" => (
                wa.position.x + wa.size.width as i32 - win_w_px - margin_px,
                wa.position.y + margin_px,
            ),
            "top-left" => (wa.position.x + margin_px, wa.position.y + margin_px),
            "bottom-left" => (
                wa.position.x + margin_px,
                wa.position.y + wa.size.height as i32 - win_h_px - margin_px,
            ),
            _ => (
                wa.position.x + wa.size.width as i32 - win_w_px - margin_px,
                wa.position.y + wa.size.height as i32 - win_h_px - margin_px,
            ),
        };
        let _ = win.set_position(PhysicalPosition::new(x, y));
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn resize_popup_overlay(app: &AppHandle<Wry>, height: f64, corner: &str) {
    use tauri::Manager;
    if let Some(win) = app.get_webview_window("popups") {
        let clamped_h = height.clamp(120.0, 640.0);
        position_popup_window(app, &win, 344.0, clamped_h, corner);
    }
}

#[cfg(any(target_os = "android", target_os = "ios"))]
pub fn resize_popup_overlay(_app: &AppHandle<Wry>, _height: f64, _corner: &str) {}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn sync_popup_overlay(app: &AppHandle<Wry>, popups: &[PopupAlertDto], corner: &str) {
    use tauri::{Emitter, Manager, WebviewUrl, WebviewWindowBuilder};

    if popups.is_empty() {
        if let Some(win) = app.get_webview_window("popups") {
            let _ = win.hide();
        }
        return;
    }

    let win = match app.get_webview_window("popups") {
        Some(w) => w,
        None => {
            let created = WebviewWindowBuilder::new(
                app,
                "popups",
                WebviewUrl::App("index.html#popup-overlay".into()),
            )
            .title("Уведомления Huawei E173 Studio")
            .decorations(false)
            .transparent(true)
            .always_on_top(true)
            .skip_taskbar(true)
            .resizable(false)
            .focusable(false)
            .shadow(false)
            .inner_size(344.0, 192.0)
            .visible(false)
            .build();
            match created {
                Ok(w) => w,
                Err(_) => return,
            }
        }
    };

    let logical_w = 344.0_f64;
    let est_h: f64 = popups
        .iter()
        .map(|p| {
            let extra_lines = (p.body.chars().count() / 36).min(4) as f64;
            148.0 + extra_lines * 18.0
        })
        .sum::<f64>()
        + ((popups.len().saturating_sub(1)) as f64 * 8.0)
        + 16.0;
    let logical_h = est_h.clamp(168.0, 640.0);
    position_popup_window(app, &win, logical_w, logical_h, corner);

    let _ = win.show();
    let _ = win.emit("asrx://popup-sync", popups);
}

#[cfg(any(target_os = "android", target_os = "ios"))]
pub fn sync_popup_overlay(_app: &AppHandle<Wry>, _popups: &[PopupAlertDto], _corner: &str) {}
