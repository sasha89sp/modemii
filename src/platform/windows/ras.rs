use anyhow::Result;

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

/// Windows RAS Dial-Up controller (`rasapi32.dll` wrapper).
pub fn dial(_profile: &RasProfile) -> Result<()> {
    Ok(())
}

pub fn hangup(_entry_name: &str) -> Result<()> {
    Ok(())
}
