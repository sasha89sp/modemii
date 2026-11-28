use windows_sys::Win32::Foundation::POINT;
use windows_sys::Win32::Graphics::Gdi::{MonitorFromPoint, MONITOR_DEFAULTTONULL};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};

/// Ensures a saved window top-left coordinate falls on an active monitor.
/// If a secondary monitor was disconnected, snaps the window back onto the primary display.
pub fn ensure_visible_on_monitor(x: i32, y: i32, w: u32, h: u32) -> (i32, i32) {
    let center = POINT {
        x: x.saturating_add((w / 2) as i32),
        y: y.saturating_add((h / 2).min(60) as i32),
    };
    let top_left = POINT {
        x: x.saturating_add(24),
        y: y.saturating_add(24),
    };
    unsafe {
        let mon_tl = MonitorFromPoint(top_left, MONITOR_DEFAULTTONULL);
        let mon_c = MonitorFromPoint(center, MONITOR_DEFAULTTONULL);
        if !mon_tl.is_null() || !mon_c.is_null() {
            return (x, y);
        }
        let sw = GetSystemMetrics(SM_CXSCREEN).max(640);
        let sh = GetSystemMetrics(SM_CYSCREEN).max(480);
        let fx = ((sw - w as i32) / 2).max(40);
        let fy = ((sh - h as i32) / 2).max(40);
        (fx, fy)
    }
}
