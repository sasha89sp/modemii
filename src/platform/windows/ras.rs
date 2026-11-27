use anyhow::{anyhow, Result};
use std::os::windows::process::CommandExt;
use std::process::Command;

const CREATE_NO_WINDOW: u32 = 0x08000000;

#[derive(Debug, Clone)]
pub struct RasProfile {
    pub entry_name: String,
    pub dial_number: String,
    pub apn: String,
    pub username: String,
    pub password: String,
}

impl Default for RasProfile {
    fn default() -> Self {
        Self {
            entry_name: "HuaweiE173_RAS".into(),
            dial_number: "*99#".into(),
            apn: "internet.mts.ru".into(),
            username: String::new(),
            password: String::new(),
        }
    }
}

/// Windows RAS Dial-Up controller invoking `rasdial.exe` silently (zero console window).
pub fn dial(profile: &RasProfile) -> Result<String> {
    let mut cmd = Command::new("rasdial.exe");
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd.arg(&profile.entry_name);
    if !profile.username.trim().is_empty() {
        cmd.arg(&profile.username);
        cmd.arg(&profile.password);
    }
    if !profile.dial_number.trim().is_empty() {
        cmd.arg(format!("/PHONE:{}", profile.dial_number.trim()));
    }

    let output = cmd.output()?;
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();

    if output.status.success() {
        Ok(if stdout.is_empty() {
            format!("RAS подключено ({})", profile.entry_name)
        } else {
            stdout
        })
    } else {
        let detail = if !stderr.is_empty() { stderr } else { stdout };
        Err(anyhow!(
            "RAS ошибка ({}): {}. Убедитесь, что профиль '{}' создан в Сетевых подключениях Windows.",
            output.status,
            detail,
            profile.entry_name
        ))
    }
}

pub fn hangup(entry_name: &str) -> Result<String> {
    let mut cmd = Command::new("rasdial.exe");
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd.arg(entry_name).arg("/DISCONNECT");
    let output = cmd.output()?;
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if output.status.success() {
        Ok(if stdout.is_empty() {
            "RAS отключено".into()
        } else {
            stdout
        })
    } else {
        Err(anyhow!("RAS отключение: {}", stdout))
    }
}
