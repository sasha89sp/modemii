use anyhow::{anyhow, Result};
use argon2::Argon2;
use base64::Engine;
use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{ChaCha20Poly1305, Nonce};

const DPAPI_PREFIX: &str = "dpapi:";
const ARGON2_PREFIX: &str = "argon2:";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SecretMode {
    Dpapi,
    MasterPassword,
}

impl SecretMode {
    pub fn from_str_mode(s: &str) -> Self {
        if s.eq_ignore_ascii_case("master_password") {
            Self::MasterPassword
        } else {
            Self::Dpapi
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Dpapi => "dpapi",
            Self::MasterPassword => "master_password",
        }
    }
}

/// Encrypts a secret according to the selected `SecretMode` (DPAPI on Windows or Argon2 + ChaCha20Poly1305).
/// Never stores plaintext in `settings.json`.
pub fn protect_secret(plain: &str, mode: SecretMode, master_password: Option<&str>) -> Result<String> {
    if plain.is_empty() {
        return Ok(String::new());
    }
    match mode {
        SecretMode::MasterPassword => {
            let mp = master_password.unwrap_or("").trim();
            if mp.is_empty() {
                return Err(anyhow!(
                    "Введите мастер-пароль для шифрования секретов (Argon2 + ChaCha20)."
                ));
            }
            encrypt_argon2_chacha20(plain, mp)
        }
        SecretMode::Dpapi => {
            #[cfg(target_os = "windows")]
            {
                dpapi_protect(plain)
            }
            #[cfg(not(target_os = "windows"))]
            {
                let fallback_mp = master_password.unwrap_or("huawei-e173-portable-default");
                encrypt_argon2_chacha20(plain, fallback_mp)
            }
        }
    }
}

/// Decrypts a secret from `dpapi:`, `argon2:`, or legacy obfuscated format (backward-compatible).
pub fn unprotect_secret(stored: &str, master_password: Option<&str>) -> Result<String> {
    let s = stored.trim();
    if s.is_empty() {
        return Ok(String::new());
    }
    if let Some(b64) = s.strip_prefix(DPAPI_PREFIX) {
        #[cfg(target_os = "windows")]
        {
            dpapi_unprotect(b64)
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = b64;
            Err(anyhow!(
                "Секрет зашифрован Windows DPAPI — введите пароль заново."
            ))
        }
    } else if let Some(b64) = s.strip_prefix(ARGON2_PREFIX) {
        let mp = master_password.unwrap_or("").trim();
        if mp.is_empty() {
            return Err(anyhow!(
                "Требуется мастер-пароль для расшифровки сохранённых секретов."
            ));
        }
        decrypt_argon2_chacha20(b64, mp)
    } else {
        // Legacy pre-v1.5.0 migration fallback
        Ok(crate::core::storage::decode_secret(s))
    }
}

pub fn encrypt_argon2_chacha20(plain: &str, master_password: &str) -> Result<String> {
    let mut salt = [0u8; 16];
    let mut nonce_bytes = [0u8; 12];
    getrandom::getrandom(&mut salt).map_err(|e| anyhow!("RNG salt error: {e}"))?;
    getrandom::getrandom(&mut nonce_bytes).map_err(|e| anyhow!("RNG nonce error: {e}"))?;

    let mut key = [0u8; 32];
    Argon2::default()
        .hash_password_into(master_password.as_bytes(), &salt, &mut key)
        .map_err(|e| anyhow!("Argon2 KDF error: {e}"))?;

    let cipher = ChaCha20Poly1305::new_from_slice(&key)
        .map_err(|e| anyhow!("ChaCha20 key init error: {e}"))?;
    let ciphertext = cipher
        .encrypt(Nonce::from_slice(&nonce_bytes), plain.as_bytes())
        .map_err(|_| anyhow!("Ошибка шифрования ChaCha20Poly1305"))?;

    let mut blob = Vec::with_capacity(16 + 12 + ciphertext.len());
    blob.extend_from_slice(&salt);
    blob.extend_from_slice(&nonce_bytes);
    blob.extend_from_slice(&ciphertext);

    let encoded = base64::engine::general_purpose::STANDARD.encode(blob);
    Ok(format!("{ARGON2_PREFIX}{encoded}"))
}

pub fn decrypt_argon2_chacha20(b64: &str, master_password: &str) -> Result<String> {
    let blob = base64::engine::general_purpose::STANDARD
        .decode(b64.trim())
        .map_err(|_| anyhow!("Повреждённый формат зашифрованного секрета"))?;
    if blob.len() <= 28 {
        return Err(anyhow!("Недостаточная длина зашифрованного секрета"));
    }
    let salt = &blob[..16];
    let nonce_bytes = &blob[16..28];
    let ciphertext = &blob[28..];

    let mut key = [0u8; 32];
    Argon2::default()
        .hash_password_into(master_password.as_bytes(), salt, &mut key)
        .map_err(|e| anyhow!("Argon2 KDF error: {e}"))?;

    let cipher = ChaCha20Poly1305::new_from_slice(&key)
        .map_err(|e| anyhow!("ChaCha20 key init error: {e}"))?;
    let plain = cipher
        .decrypt(Nonce::from_slice(nonce_bytes), ciphertext)
        .map_err(|_| anyhow!("Неверный мастер-пароль или повреждённый секрет"))?;
    String::from_utf8(plain).map_err(|_| anyhow!("Некорректная UTF-8 строка секрета"))
}

#[cfg(target_os = "windows")]
mod win_dpapi {
    use super::DPAPI_PREFIX;
    use anyhow::{anyhow, Result};
    use base64::Engine;
    use std::ptr::{null, null_mut};

    #[repr(C)]
    struct DataBlob {
        cb_data: u32,
        pb_data: *mut u8,
    }

    const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x1;

    #[link(name = "crypt32")]
    extern "system" {
        fn CryptProtectData(
            p_data_in: *const DataBlob,
            sz_data_descr: *const u16,
            p_optional_entropy: *const DataBlob,
            pv_reserved: *mut core::ffi::c_void,
            p_prompt_struct: *mut core::ffi::c_void,
            dw_flags: u32,
            p_data_out: *mut DataBlob,
        ) -> i32;

        fn CryptUnprotectData(
            p_data_in: *const DataBlob,
            ppsz_data_descr: *mut *mut u16,
            p_optional_entropy: *const DataBlob,
            pv_reserved: *mut core::ffi::c_void,
            p_prompt_struct: *mut core::ffi::c_void,
            dw_flags: u32,
            p_data_out: *mut DataBlob,
        ) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn LocalFree(h_mem: *mut core::ffi::c_void) -> *mut core::ffi::c_void;
    }

    pub fn dpapi_protect(plain: &str) -> Result<String> {
        let mut input_bytes = plain.as_bytes().to_vec();
        let in_blob = DataBlob {
            cb_data: input_bytes.len() as u32,
            pb_data: input_bytes.as_mut_ptr(),
        };
        let mut out_blob = DataBlob {
            cb_data: 0,
            pb_data: null_mut(),
        };
        let ok = unsafe {
            CryptProtectData(
                &in_blob,
                null(),
                null(),
                null_mut(),
                null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out_blob,
            )
        };
        if ok == 0 || out_blob.pb_data.is_null() {
            return Err(anyhow!("Windows DPAPI CryptProtectData failed"));
        }
        let slice = unsafe {
            std::slice::from_raw_parts(out_blob.pb_data, out_blob.cb_data as usize).to_vec()
        };
        unsafe {
            LocalFree(out_blob.pb_data as *mut core::ffi::c_void);
        }
        let encoded = base64::engine::general_purpose::STANDARD.encode(slice);
        Ok(format!("{DPAPI_PREFIX}{encoded}"))
    }

    pub fn dpapi_unprotect(b64: &str) -> Result<String> {
        let mut cipher = base64::engine::general_purpose::STANDARD
            .decode(b64.trim())
            .map_err(|_| anyhow!("Некорректный формат DPAPI-секрета"))?;
        let in_blob = DataBlob {
            cb_data: cipher.len() as u32,
            pb_data: cipher.as_mut_ptr(),
        };
        let mut out_blob = DataBlob {
            cb_data: 0,
            pb_data: null_mut(),
        };
        let ok = unsafe {
            CryptUnprotectData(
                &in_blob,
                null_mut(),
                null(),
                null_mut(),
                null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out_blob,
            )
        };
        if ok == 0 || out_blob.pb_data.is_null() {
            return Err(anyhow!(
                "Секрет DPAPI привязан к другому ПК/пользователю — введите пароль заново."
            ));
        }
        let slice = unsafe {
            std::slice::from_raw_parts(out_blob.pb_data, out_blob.cb_data as usize).to_vec()
        };
        unsafe {
            LocalFree(out_blob.pb_data as *mut core::ffi::c_void);
        }
        String::from_utf8(slice).map_err(|_| anyhow!("Ошибка UTF-8 при расшифровке DPAPI"))
    }
}

#[cfg(target_os = "windows")]
use win_dpapi::{dpapi_protect, dpapi_unprotect};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_argon2_chacha20_roundtrip_and_wrong_password() {
        let enc = encrypt_argon2_chacha20("MySuperSecret123!", "MasterPass#2026").unwrap();
        assert!(enc.starts_with(ARGON2_PREFIX));
        assert!(!enc.contains("MySuperSecret123!"));

        let dec = unprotect_secret(&enc, Some("MasterPass#2026")).unwrap();
        assert_eq!(dec, "MySuperSecret123!");

        assert!(unprotect_secret(&enc, Some("WrongPassword")).is_err());
        assert!(unprotect_secret(&enc, None).is_err());
    }
}
