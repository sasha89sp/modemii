#[link(name = "user32")]
extern "system" {
    fn MessageBeep(utype: u32) -> i32;
}

/// Plays a standard Windows notification chime (MB_ICONASTERISK) without blocking.
pub fn play_alert_beep() {
    unsafe {
        let _ = MessageBeep(0x00000040);
    }
}
