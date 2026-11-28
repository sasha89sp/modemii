use crate::platform::SystemColorScheme;
use std::ptr::{null, null_mut};
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ,
};

fn read_hkcu_dword(subkey: &str, value_name: &str) -> Option<u32> {
    let sub: Vec<u16> = subkey.encode_utf16().chain(std::iter::once(0)).collect();
    let val: Vec<u16> = value_name.encode_utf16().chain(std::iter::once(0)).collect();
    let mut hkey: HKEY = null_mut();
    unsafe {
        if RegOpenKeyExW(HKEY_CURRENT_USER, sub.as_ptr(), 0, KEY_READ, &mut hkey) != 0 {
            return None;
        }
        let mut data: u32 = 0;
        let mut len: u32 = std::mem::size_of::<u32>() as u32;
        let mut kind: u32 = 0;
        let rc = RegQueryValueExW(
            hkey,
            val.as_ptr(),
            null(),
            &mut kind,
            &mut data as *mut u32 as *mut u8,
            &mut len,
        );
        RegCloseKey(hkey);
        if rc == 0 {
            Some(data)
        } else {
            None
        }
    }
}

/// Reads Windows 10/11 system app theme (`AppsUseLightTheme`: 0 = Dark, 1 = Light).
pub fn read_system_color_scheme() -> SystemColorScheme {
    match read_hkcu_dword(
        "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize",
        "AppsUseLightTheme",
    ) {
        Some(1) => SystemColorScheme::Light,
        _ => SystemColorScheme::Dark,
    }
}

/// Reads Windows DWM accent color as `(r, g, b)` if available.
pub fn read_system_accent_rgb() -> Option<(u8, u8, u8)> {
    // AccentColor is stored as ABGR DWORD in HKCU\Software\Microsoft\Windows\DWM
    let abgr = read_hkcu_dword("Software\\Microsoft\\Windows\\DWM", "AccentColor")?;
    let r = (abgr & 0xFF) as u8;
    let g = ((abgr >> 8) & 0xFF) as u8;
    let b = ((abgr >> 16) & 0xFF) as u8;
    Some((r, g, b))
}
