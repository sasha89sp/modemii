use std::path::Path;

#[cfg(target_os = "windows")]
const SND_ASYNC: u32 = 0x0001;
#[cfg(target_os = "windows")]
const SND_NODEFAULT: u32 = 0x0002;
#[cfg(target_os = "windows")]
const SND_FILENAME: u32 = 0x0002_0000;

#[cfg(target_os = "windows")]
#[link(name = "winmm")]
extern "system" {
    fn PlaySoundW(psz_sound: *const u16, hmod: isize, fdw_sound: u32) -> i32;
}

/// Plays a configured `.wav` file from `UserData/Sounds/` or falls back to the Windows chime.
/// Returns a short diagnostic description for logging and UI feedback.
pub fn play_alert_sound(sounds_dir: &Path, configured_file: &str, kind: &str) -> String {
    #[cfg(target_os = "windows")]
    {
        let trimmed = configured_file.trim();
        let use_wav = !trimmed.is_empty()
            && !trimmed.eq_ignore_ascii_case("Системный звук Windows");

        if use_wav {
            let candidate = {
                let direct = Path::new(trimmed);
                if direct.is_absolute() && direct.exists() {
                    Some(direct.to_path_buf())
                } else {
                    let in_sounds = sounds_dir.join(trimmed);
                    in_sounds.exists().then_some(in_sounds)
                }
            };
            if let Some(wav_path) = candidate {
                let wide: Vec<u16> = wav_path
                    .to_string_lossy()
                    .encode_utf16()
                    .chain(std::iter::once(0))
                    .collect();
                let ok = unsafe { PlaySoundW(wide.as_ptr(), 0, SND_FILENAME | SND_ASYNC | SND_NODEFAULT) };
                if ok != 0 {
                    return format!("Воспроизведён WAV ({kind}): {}", wav_path.display());
                }
            }
        }

        huawei_e173_studio::platform::windows::alerts::play_alert_beep();
        return format!("Воспроизведён системный сигнал Windows ({kind})");
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = (sounds_dir, configured_file);
        format!("Звуковые сигналы недоступны на этой платформе ({kind})")
    }
}
