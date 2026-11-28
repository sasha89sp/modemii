use crate::platform::AutostartMode;
use anyhow::{anyhow, Result};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::ptr::{null, null_mut};
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
    HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_OPTION_NON_VOLATILE, REG_SZ,
};

const CREATE_NO_WINDOW: u32 = 0x08000000;
const RUN_SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const VALUE_NAME: &str = "HuaweiE173Studio";
const SHORTCUT_NAME: &str = "HuaweiE173Studio.lnk";

#[derive(Debug, Clone)]
pub struct AutostartStatus {
    pub mode: AutostartMode,
    pub needs_repair: bool,
    pub detail: String,
}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn startup_shortcut_path() -> Option<PathBuf> {
    let appdata = std::env::var_os("APPDATA")?;
    Some(
        PathBuf::from(appdata)
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs")
            .join("Startup")
            .join(SHORTCUT_NAME),
    )
}

fn current_exe_path() -> PathBuf {
    std::env::current_exe().unwrap_or_else(|_| PathBuf::from("HuaweiE173Studio.exe"))
}

fn expected_registry_cmd(exe: &Path) -> String {
    format!("\"{}\" --minimized", exe.display())
}

fn read_registry_run_value() -> Option<String> {
    let subkey = to_wide(RUN_SUBKEY);
    let val_name = to_wide(VALUE_NAME);
    let mut hkey: HKEY = null_mut();
    unsafe {
        if RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_READ, &mut hkey) != 0 {
            return None;
        }
        let mut buf = vec![0u16; 1024];
        let mut bytes: u32 = (buf.len() * 2) as u32;
        let mut kind: u32 = 0;
        let res = RegQueryValueExW(
            hkey,
            val_name.as_ptr(),
            null_mut(),
            &mut kind,
            buf.as_mut_ptr() as *mut u8,
            &mut bytes,
        );
        RegCloseKey(hkey);
        if res != 0 {
            return None;
        }
        let len = (bytes as usize / 2).min(buf.len());
        let s = String::from_utf16_lossy(&buf[..len]);
        Some(s.trim_end_matches('\0').to_string())
    }
}

fn remove_registry_run() {
    let subkey = to_wide(RUN_SUBKEY);
    let val_name = to_wide(VALUE_NAME);
    let mut hkey: HKEY = null_mut();
    unsafe {
        if RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_WRITE, &mut hkey) == 0 {
            let _ = RegDeleteValueW(hkey, val_name.as_ptr());
            RegCloseKey(hkey);
        }
    }
}

fn set_registry_run(exe: &Path) -> Result<()> {
    let subkey = to_wide(RUN_SUBKEY);
    let val_name = to_wide(VALUE_NAME);
    let cmd_wide = to_wide(&expected_registry_cmd(exe));
    let mut hkey: HKEY = null_mut();
    unsafe {
        let rc = RegCreateKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            null(),
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            null(),
            &mut hkey,
            null_mut(),
        );
        if rc != 0 {
            return Err(anyhow!("RegCreateKeyExW failed with code {rc}"));
        }
        let rc2 = RegSetValueExW(
            hkey,
            val_name.as_ptr(),
            0,
            REG_SZ,
            cmd_wide.as_ptr() as *const u8,
            (cmd_wide.len() * 2) as u32,
        );
        RegCloseKey(hkey);
        if rc2 != 0 {
            return Err(anyhow!("RegSetValueExW failed with code {rc2}"));
        }
    }
    Ok(())
}

fn remove_startup_shortcut() {
    if let Some(p) = startup_shortcut_path() {
        let _ = std::fs::remove_file(p);
    }
}

fn read_shortcut_target(lnk: &Path) -> Option<String> {
    let escaped = lnk.display().to_string().replace('\'', "''");
    let ps = format!(
        "$s=(New-Object -ComObject WScript.Shell).CreateShortcut('{escaped}'); Write-Output $s.TargetPath"
    );
    let out = Command::new("powershell")
        .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &ps])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let target = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if target.is_empty() {
        None
    } else {
        Some(target)
    }
}

fn create_startup_shortcut(exe: &Path) -> Result<()> {
    let lnk = startup_shortcut_path().ok_or_else(|| anyhow!("Не найдена папка shell:startup"))?;
    let lnk_esc = lnk.display().to_string().replace('\'', "''");
    let exe_esc = exe.display().to_string().replace('\'', "''");
    let work_esc = exe
        .parent()
        .map(|p| p.display().to_string())
        .unwrap_or_default()
        .replace('\'', "''");
    let ps = format!(
        "$w=New-Object -ComObject WScript.Shell; $s=$w.CreateShortcut('{lnk_esc}'); $s.TargetPath='{exe_esc}'; $s.Arguments='--minimized'; $s.WorkingDirectory='{work_esc}'; $s.Save()"
    );
    let status = Command::new("powershell")
        .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &ps])
        .creation_flags(CREATE_NO_WINDOW)
        .status()?;
    if !status.success() {
        return Err(anyhow!("Не удалось создать ярлык в shell:startup"));
    }
    Ok(())
}

/// Inspects current Windows autostart state and detects if `.exe` was moved since registration.
pub fn inspect_autostart() -> AutostartStatus {
    let exe = current_exe_path();
    let expected_exe = exe.display().to_string().to_lowercase();

    if let Some(reg_val) = read_registry_run_value() {
        let moved = !reg_val.to_lowercase().contains(&expected_exe);
        return AutostartStatus {
            mode: AutostartMode::RegistryRun,
            needs_repair: moved,
            detail: if moved {
                format!("Реестр HKCU\\Run указывает на старый путь ({reg_val}) — нажмите «Исправить».")
            } else {
                "Активен через реестр HKCU\\...\\Run (--minimized)".into()
            },
        };
    }

    if let Some(lnk) = startup_shortcut_path() {
        if lnk.exists() {
            let target = read_shortcut_target(&lnk).unwrap_or_default();
            let moved = !target.is_empty() && target.to_lowercase() != expected_exe;
            return AutostartStatus {
                mode: AutostartMode::StartupShortcut,
                needs_repair: moved,
                detail: if moved {
                    format!("Ярлык shell:startup указывает на старый путь ({target}) — нажмите «Исправить».")
                } else {
                    "Активен через ярлык .lnk в shell:startup (--minimized)".into()
                },
            };
        }
    }

    AutostartStatus {
        mode: AutostartMode::Disabled,
        needs_repair: false,
        detail: "Автозапуск отключён (по умолчанию)".into(),
    }
}

/// Applies one mutually exclusive Windows autostart mode (`Disabled`, `RegistryRun`, `StartupShortcut`).
pub fn apply_autostart(mode: AutostartMode) -> Result<AutostartStatus> {
    let exe = current_exe_path();
    match mode {
        AutostartMode::Disabled => {
            remove_registry_run();
            remove_startup_shortcut();
        }
        AutostartMode::RegistryRun => {
            remove_startup_shortcut();
            set_registry_run(&exe)?;
        }
        AutostartMode::StartupShortcut => {
            remove_registry_run();
            create_startup_shortcut(&exe)?;
        }
    }
    Ok(inspect_autostart())
}
