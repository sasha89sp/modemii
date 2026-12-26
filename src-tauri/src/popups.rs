use crate::dto::PopupAlertDto;
use tauri::{AppHandle, Wry};

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn sync_popup_overlay(app: &AppHandle<Wry>, popups: &[PopupAlertDto], corner: &str) {
    use tauri::{Emitter, LogicalSize, Manager, PhysicalPosition, WebviewUrl, WebviewWindowBuilder};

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
            .inner_size(340.0, 180.0)
            .visible(false)
            .build();
            match created {
                Ok(w) => w,
                Err(_) => return,
            }
        }
    };

    let logical_w = 340.0_f64;
    let logical_h = (popups.len() as f64 * 132.0 + 16.0).clamp(140.0, 560.0);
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
            "top-right" => (wa.position.x + wa.size.width as i32 - win_w_px - margin_px, wa.position.y + margin_px),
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

    let _ = win.show();
    let _ = win.emit("asrx://popup-sync", popups);
}

#[cfg(any(target_os = "android", target_os = "ios"))]
pub fn sync_popup_overlay(_app: &AppHandle<Wry>, _popups: &[PopupAlertDto], _corner: &str) {}
