use anyhow::{anyhow, Result};
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;

const CREATE_NO_WINDOW: u32 = 0x08000000;

#[derive(Debug, Clone)]
pub struct RasProfile {
    pub entry_name: String,
    pub dial_number: String,
    pub apn: String,
    pub username: String,
    pub password: String,
    pub modem_device_name: String,
}

impl Default for RasProfile {
    fn default() -> Self {
        Self {
            entry_name: "HuaweiE173_RAS".into(),
            dial_number: "*99#".into(),
            apn: "internet.mts.ru".into(),
            username: String::new(),
            password: String::new(),
            modem_device_name: "HUAWEI Mobile Connect - 3G Modem".into(),
        }
    }
}

/// Generates a 100% portable `UserData/rasphone.pbk` file (zero writes to %APPDATA% or Registry).
pub fn ensure_portable_pbk(pbk_path: &Path, profile: &RasProfile) -> Result<()> {
    let content = format!(
        "[{entry}]\r\n\
         Encoding=1\r\n\
         Type=1\r\n\
         AutoLogon=0\r\n\
         UseRasCredentials=1\r\n\
         DialParamsUID=1001\r\n\
         BaseProtocol=1\r\n\
         VpnStrategy=0\r\n\
         ExcludedProtocols=0\r\n\
         LcpExtensions=1\r\n\
         DataEncryption=8\r\n\
         SwCompression=1\r\n\
         NegotiateMultilinkAlways=0\r\n\
         SkipNwcWarning=0\r\n\
         SkipDownLevelDialog=0\r\n\
         SkipDoubleDialDialog=0\r\n\
         DialMode=1\r\n\
         DialPercent=75\r\n\
         DialSeconds=120\r\n\
         HangUpPercent=10\r\n\
         HangUpSeconds=120\r\n\
         OverridePref=15\r\n\
         RedialAttempts=3\r\n\
         RedialSeconds=60\r\n\
         IdleDisconnectSeconds=0\r\n\
         RedialOnLinkFailure=1\r\n\
         PreviewUserPw=0\r\n\
         PreviewDomain=0\r\n\
         PreviewPhoneNumber=0\r\n\
         MEDIA=serial\r\n\
         Port=MODEM\r\n\
         Device={device}\r\n\
         ConnectBPS=115200\r\n\
         PhoneNumber={phone}\r\n",
        entry = profile.entry_name,
        device = profile.modem_device_name,
        phone = profile.dial_number.trim()
    );
    std::fs::write(pbk_path, content)?;
    Ok(())
}

/// Windows RAS Dial-Up controller invoking `rasdial.exe` silently with portable `/PHONEBOOK`.
pub fn dial(pbk_path: &Path, profile: &RasProfile) -> Result<String> {
    ensure_portable_pbk(pbk_path, profile)?;

    let mut cmd = Command::new("rasdial.exe");
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd.arg(&profile.entry_name);
    if !profile.username.trim().is_empty() {
        cmd.arg(profile.username.trim());
        cmd.arg(if profile.password.is_empty() {
            "*"
        } else {
            profile.password.as_str()
        });
    }
    if !profile.dial_number.trim().is_empty() {
        cmd.arg(format!("/PHONE:{}", profile.dial_number.trim()));
    }
    cmd.arg(format!("/PHONEBOOK:{}", pbk_path.display()));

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
        Err(anyhow!("RAS ошибка ({}): {}", output.status, detail))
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
