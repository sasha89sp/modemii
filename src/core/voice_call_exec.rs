use crate::core::audio_bridge::DEFAULT_VAD_RMS_THRESHOLD;
use crate::core::db::Database;
use crate::core::events::{ModemSnapshot, UrcEvent};
use crate::core::scenarios::CallTimelineAction;
use crate::core::serial_session::SerialSession;
use crate::core::voice_service::VoiceService;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

pub const MAX_VOICE_CALL_SEC: u32 = 1800;
const ANSWER_WAIT_SEC: u64 = 25;
const DEFAULT_UNLOCK_KEYWORDS: &[&str] = &[
    "разблок",
    "снят",
    "доступ",
    "восстанов",
    "активир",
    "открыт",
];
const DEFAULT_REJECT_KEYWORDS: &[&str] = &[
    "не удал",
    "невозмож",
    "огранич",
    "ошибк",
    "отказ",
    "не выполн",
    "недостат",
    "недоступ",
    "заблок",
    "не найден",
    "превыш",
];

#[derive(Debug, Clone)]
pub struct VoiceCallOptions {
    pub vad_threshold: u32,
    pub default_vad_max_wait_sec: u32,
    pub mute_mic_during_call: bool,
    pub delayed_balance_sms_wait_sec: u32,
    pub balance_cusd_reset_before: bool,
    pub balance_ussd_retry_sec: u32,
    pub balance_post_call_cooldown_sec: u32,
}

impl Default for VoiceCallOptions {
    fn default() -> Self {
        Self {
            vad_threshold: DEFAULT_VAD_RMS_THRESHOLD,
            default_vad_max_wait_sec: 45,
            mute_mic_during_call: true,
            delayed_balance_sms_wait_sec: 120,
            balance_cusd_reset_before: false,
            balance_ussd_retry_sec: 0,
            balance_post_call_cooldown_sec: 0,
        }
    }
}

struct MicMuteGuard<'a> {
    voice: &'a VoiceService,
    prev: bool,
}

impl Drop for MicMuteGuard<'_> {
    fn drop(&mut self) {
        let _ = self.voice.set_mute_mic(self.prev);
    }
}

pub struct VoiceAttemptResult {
    pub answered: bool,
    pub remote_dropped: bool,
    pub elapsed_talk_sec: u32,
    pub peak_rms: u32,
    pub events: Vec<String>,
}

pub struct VoiceCallOutcome {
    pub summary: String,
    pub answered: bool,
    pub used_fallback: bool,
    pub stopped_by_user: bool,
    pub wav_errors: usize,
    pub sms_confirmed: Option<String>,
    pub total_talk_sec: u32,
    pub events: Vec<String>,
}

fn actions_have_wav(actions: &[CallTimelineAction]) -> bool {
    actions.iter().any(|a| {
        matches!(
            a,
            CallTimelineAction::PlayWav { .. } | CallTimelineAction::PlayWavAfterSilence { .. }
        )
    })
}

fn split_branches(
    timeline: &[CallTimelineAction],
) -> (Vec<CallTimelineAction>, Option<(u32, String, Vec<CallTimelineAction>)>) {
    let mut primary = Vec::new();
    let mut fallback = Vec::new();
    let mut fb_cfg: Option<(u32, String)> = None;

    for action in timeline {
        if let CallTimelineAction::FallbackIfNoSms { wait_sec, keyword } = action {
            if fb_cfg.is_none() {
                fb_cfg = Some((*wait_sec, keyword.clone()));
                continue;
            }
        }
        if fb_cfg.is_some() {
            fallback.push(action.clone());
        } else {
            primary.push(action.clone());
        }
    }

    let fb = fb_cfg.and_then(|(wait_sec, keyword)| {
        if fallback.is_empty() {
            None
        } else {
            Some((wait_sec.clamp(5, 90), keyword, fallback))
        }
    });
    (primary, fb)
}

fn max_sms_id(db: &Database) -> i64 {
    db.list_sms("inbox")
        .ok()
        .and_then(|list| list.into_iter().map(|m| m.id).max())
        .unwrap_or(0)
}

fn check_confirmation_sms(
    session: &mut SerialSession,
    db: &Database,
    modem_imei: &str,
    baseline_id: i64,
    keyword: &str,
    on_status: &mut dyn FnMut(&str),
) -> Option<String> {
    if let Ok(parts) = session.sync_sms_cmgl() {
        for (_indices, p) in parts {
            let _ = db.insert_sms_if_new(
                modem_imei,
                "inbox",
                &p.sender,
                &p.body,
                &p.timestamp,
                true,
                &p.pdu_hash,
            );
        }
    }
    let kw_trim = keyword.trim().to_lowercase();
    let list = db.list_sms("inbox").ok()?;
    for sms in list {
        if sms.id <= baseline_id {
            continue;
        }
        let haystack = format!("{} {}", sms.sender, sms.body).to_lowercase();
        let matched = if kw_trim == "*" {
            true
        } else if !kw_trim.is_empty() {
            kw_trim
                .split('|')
                .map(str::trim)
                .filter(|t| !t.is_empty())
                .any(|t| haystack.contains(t))
        } else {
            let has_pos = DEFAULT_UNLOCK_KEYWORDS.iter().any(|t| haystack.contains(t));
            if has_pos {
                if let Some(neg) = DEFAULT_REJECT_KEYWORDS.iter().find(|t| haystack.contains(**t)) {
                    let short_body: String = sms.body.chars().take(72).collect();
                    on_status(&format!(
                        "WARN: SMS отклонена как отказ (маркер «{neg}»): {}: {short_body}",
                        sms.sender
                    ));
                    false
                } else {
                    true
                }
            } else {
                false
            }
        };
        if matched {
            let short_body: String = sms.body.chars().take(72).collect();
            return Some(format!("{}: {}", sms.sender, short_body));
        }
    }
    None
}

#[allow(clippy::too_many_arguments)]
fn wait_for_confirmation_sms(
    session: &mut SerialSession,
    db: &Database,
    modem_imei: &str,
    baseline_id: i64,
    wait_sec: u32,
    keyword: &str,
    stop_flag: &AtomicBool,
    on_status: &mut dyn FnMut(&str),
) -> Option<String> {
    let deadline = Instant::now() + Duration::from_secs(wait_sec as u64);
    while Instant::now() < deadline {
        if stop_flag.load(Ordering::SeqCst) {
            return None;
        }
        if let Some(found) =
            check_confirmation_sms(session, db, modem_imei, baseline_id, keyword, on_status)
        {
            return Some(found);
        }
        let left = deadline.saturating_duration_since(Instant::now()).as_secs();
        on_status(&format!("Ожидание SMS подтверждения ({left}с)..."));
        std::thread::sleep(Duration::from_millis(2000));
    }
    check_confirmation_sms(session, db, modem_imei, baseline_id, keyword, on_status)
}

#[allow(clippy::too_many_arguments)]
fn run_single_voice_attempt(
    session: &mut SerialSession,
    modem: &ModemSnapshot,
    number: &str,
    duration_sec: u32,
    actions: &[CallTimelineAction],
    baud: u32,
    sounds_dir: &Path,
    voice: &VoiceService,
    db: &Database,
    stop_flag: &AtomicBool,
    opts: &VoiceCallOptions,
    branch_label: &str,
    on_status: &mut dyn FnMut(&str),
) -> anyhow::Result<VoiceAttemptResult> {
    let mut events = Vec::new();
    let _ = session.send_at(&format!("ATD{number};"), Duration::from_secs(3))?;
    on_status(&format!("{branch_label}: дозвон на {number}..."));

    let mut answered = false;
    let mut answered_via = "AT+CLCC";
    let mut remote_dropped = false;
    let mut last_clcc_state: Option<u8> = None;
    let wait_start = Instant::now();
    while wait_start.elapsed() < Duration::from_secs(ANSWER_WAIT_SEC) {
        if stop_flag.load(Ordering::SeqCst) {
            break;
        }
        for ev in session.poll_urcs() {
            match ev {
                UrcEvent::CallConnected { .. } => {
                    answered = true;
                    answered_via = "^CONN";
                }
                UrcEvent::CallEnded { .. } => remote_dropped = true,
                _ => {}
            }
        }
        if answered || remote_dropped {
            break;
        }
        match session.query_call_state_clcc() {
            Ok(Some((stat, _))) => {
                last_clcc_state = Some(stat);
                if stat == 0 {
                    answered = true;
                    answered_via = "AT+CLCC (stat=0)";
                    break;
                }
            }
            Ok(None) if wait_start.elapsed() > Duration::from_secs(3) => {
                last_clcc_state = None;
                remote_dropped = true;
                break;
            }
            _ => {}
        }
        std::thread::sleep(Duration::from_millis(500));
    }

    if stop_flag.load(Ordering::SeqCst) || remote_dropped || !answered {
        let _ = session.send_at("AT+CHUP", Duration::from_secs(2));
        let reason = if stop_flag.load(Ordering::SeqCst) {
            "остановлено".to_string()
        } else if remote_dropped {
            "отбой/занято".to_string()
        } else {
            format!(
                "нет ответа за {ANSWER_WAIT_SEC}с (clcc={})",
                last_clcc_state
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| "none".into())
            )
        };
        let msg = format!("{branch_label}: вызов завершён ({reason})");
        on_status(&msg);
        events.push(msg);
        return Ok(VoiceAttemptResult {
            answered: false,
            remote_dropped,
            elapsed_talk_sec: 0,
            peak_rms: 0,
            events,
        });
    }

    let ring_sec = wait_start.elapsed().as_secs();
    on_status(&format!(
        "{branch_label}: ответ подтверждён за {ring_sec}с ({answered_via})"
    ));

    let vad_thr = opts.vad_threshold.clamp(80, 5000);
    voice.state.set_vad_threshold(vad_thr);
    let _mic_guard = if opts.mute_mic_during_call && actions_have_wav(actions) {
        let prev = voice.set_mute_mic(true);
        on_status(&format!(
            "{branch_label}: микрофон ПК заглушен на время WAV-сценария (порог VAD={vad_thr})"
        ));
        Some(MicMuteGuard { voice, prev })
    } else {
        None
    };

    let _ = session.send_at("AT^DDSETEX=2", Duration::from_secs(2));
    voice.clear_tx_wav_queue();
    voice.start_bridge(modem.port_audio.clone(), baud);

    let total_dur = duration_sec.clamp(1, MAX_VOICE_CALL_SEC);
    let default_wait = opts.default_vad_max_wait_sec.clamp(5, 300);
    let mut fired_timed = vec![false; actions.len()];
    let vad_items: Vec<(String, u32, u32)> = actions
        .iter()
        .filter_map(|a| match a {
            CallTimelineAction::PlayWavAfterSilence {
                file_name,
                silence_ms,
                max_wait_sec,
            } => {
                let eff_wait = if *max_wait_sec == 30 || *max_wait_sec == 45 {
                    default_wait
                } else {
                    (*max_wait_sec).clamp(5, MAX_VOICE_CALL_SEC)
                };
                Some((file_name.clone(), (*silence_ms).clamp(400, 5000), eff_wait))
            }
            _ => None,
        })
        .collect();

    let mut vad_idx = 0usize;
    let mut vad_armed_at = Instant::now();
    let mut tx_guard_until = Instant::now() + Duration::from_millis(500);
    let mut vad_saw_speech = false;
    let mut call_peak_rms: u32 = 0;
    let talk_start = Instant::now();
    let mut tick: u32 = 0;

    while talk_start.elapsed() < Duration::from_secs(total_dur as u64) {
        if stop_flag.load(Ordering::SeqCst) {
            events.push(format!("{branch_label}: остановлено пользователем"));
            break;
        }

        // 1. Check URC hangup events every 250 ms
        let mut hangup_detected = false;
        for ev in session.poll_urcs() {
            if matches!(ev, UrcEvent::CallEnded { .. }) {
                hangup_detected = true;
            }
        }
        // 2. Fallback active poll via AT+CLCC every ~2 s
        if !hangup_detected && tick > 0 && tick % 8 == 0 {
            if let Ok(None) = session.query_call_state_clcc() {
                hangup_detected = true;
            }
        }
        if hangup_detected {
            remote_dropped = true;
            let s = talk_start.elapsed().as_secs();
            let msg = format!("{branch_label}: абонент завершил вызов на {s}с");
            on_status(&msg);
            events.push(msg);
            break;
        }

        let elapsed_sec = talk_start.elapsed().as_secs() as u32;
        call_peak_rms = call_peak_rms.max(voice.state.rx_peak_rms());
        if tick > 0 && tick % 8 == 0 {
            on_status(&format!(
                "{branch_label}: разговор {elapsed_sec}/{total_dur}с (пик RMS={call_peak_rms})"
            ));
        }

        // 3. Timed WAV / DTMF actions
        for (i, action) in actions.iter().enumerate() {
            if fired_timed[i] {
                continue;
            }
            match action {
                CallTimelineAction::PlayWav { at_sec, file_name } if elapsed_sec >= *at_sec => {
                    fired_timed[i] = true;
                    match voice.queue_wav_phrase(sounds_dir, file_name) {
                        Ok(bytes) => {
                            let msg = format!(
                                "{branch_label}: [{elapsed_sec}с] WAV {file_name} ({bytes} Б)"
                            );
                            on_status(&msg);
                            events.push(msg);
                            tx_guard_until = Instant::now() + Duration::from_millis(600);
                        }
                        Err(e) => {
                            let msg = format!(
                                "{branch_label}: [{elapsed_sec}с] ошибка WAV {file_name}: {e}"
                            );
                            on_status(&msg);
                            events.push(msg);
                        }
                    }
                }
                CallTimelineAction::SendDtmf { at_sec, digits } if elapsed_sec >= *at_sec => {
                    fired_timed[i] = true;
                    for ch in digits.chars() {
                        let _ = session.send_at(&format!("AT+VTS={ch}"), Duration::from_millis(400));
                    }
                    let msg = format!("{branch_label}: [{elapsed_sec}с] DTMF {digits}");
                    on_status(&msg);
                    events.push(msg);
                }
                _ => {}
            }
        }

        // 4. Sequential VAD (wait-for-bot-silence) WAV actions
        if vad_idx < vad_items.len() {
            let (ref file_name, silence_ms, max_wait_sec) = vad_items[vad_idx];
            let now = Instant::now();
            if now >= tx_guard_until && voice.tx_wav_queue_len() == 0 {
                if voice.state.has_rx_speech_started() {
                    vad_saw_speech = true;
                }
                let silence_ok = vad_saw_speech
                    && voice
                        .state
                        .ms_since_last_rx_voice()
                        .map(|ms| ms >= silence_ms as u64)
                        .unwrap_or(false);
                let timeout_ok = vad_armed_at.elapsed() >= Duration::from_secs(max_wait_sec as u64);

                if tick > 0 && tick % 20 == 0 && !silence_ok && !timeout_ok {
                    let cur_rms = voice.state.rx_rms.load(Ordering::Relaxed);
                    let peak_rms = voice.state.rx_peak_rms();
                    on_status(&format!(
                        "{branch_label}: VAD ожидание [{elapsed_sec}с] файл={file_name} речь={vad_saw_speech} rms={cur_rms} пик={peak_rms} порог={vad_thr}"
                    ));
                }

                if silence_ok || timeout_ok {
                    let peak_rms = voice.state.rx_peak_rms();
                    let trigger = if silence_ok {
                        format!("пауза ≥{silence_ms}мс, пик RMS={peak_rms}/{vad_thr}")
                    } else {
                        format!("таймаут {max_wait_sec}с, пик RMS={peak_rms}/{vad_thr}")
                    };
                    match voice.queue_wav_phrase(sounds_dir, file_name) {
                        Ok(bytes) => {
                            let msg = format!(
                                "{branch_label}: [{elapsed_sec}с] VAD ({trigger}) → WAV {file_name} ({bytes} Б)"
                            );
                            on_status(&msg);
                            events.push(msg);
                        }
                        Err(e) => {
                            let msg = format!(
                                "{branch_label}: [{elapsed_sec}с] ошибка VAD WAV {file_name}: {e}"
                            );
                            on_status(&msg);
                            events.push(msg);
                        }
                    }
                    vad_idx += 1;
                    vad_saw_speech = false;
                    voice.state.reset_vad();
                    vad_armed_at = Instant::now();
                    tx_guard_until = Instant::now() + Duration::from_millis(800);
                }
            } else {
                // While our own phrase plays, keep VAD disarmed so echo does not trigger the next phrase.
                vad_saw_speech = false;
                voice.state.reset_vad();
            }
        }

        std::thread::sleep(Duration::from_millis(250));
        tick = tick.wrapping_add(1);
    }

    call_peak_rms = call_peak_rms.max(voice.state.rx_peak_rms());
    let elapsed_talk = talk_start.elapsed().as_secs() as u32;
    voice.stop_bridge();
    let _ = session.send_at("AT+CHUP", Duration::from_secs(2));
    let _ = db.insert_call(&modem.imei, &modem.label, number, "Исходящий", elapsed_talk);
    let rms_msg = format!(
        "{branch_label}: завершён ({elapsed_talk}с), пик RMS за звонок = {call_peak_rms} (порог {vad_thr})"
    );
    on_status(&rms_msg);
    events.push(rms_msg);

    Ok(VoiceAttemptResult {
        answered,
        remote_dropped,
        elapsed_talk_sec: elapsed_talk,
        peak_rms: call_peak_rms,
        events,
    })
}

/// Executes a voice call with default VAD options (kept for compatibility with existing callers).
#[allow(clippy::too_many_arguments)]
pub fn execute_voice_call(
    session: &mut SerialSession,
    modem: &ModemSnapshot,
    number: &str,
    duration_sec: u32,
    timeline: &[CallTimelineAction],
    baud: u32,
    sounds_dir: &Path,
    voice: &VoiceService,
    db: &Database,
    stop_flag: &AtomicBool,
    on_status: &mut dyn FnMut(&str),
) -> anyhow::Result<VoiceCallOutcome> {
    execute_voice_call_with_opts(
        session,
        modem,
        number,
        duration_sec,
        timeline,
        baud,
        sounds_dir,
        voice,
        db,
        stop_flag,
        &VoiceCallOptions::default(),
        on_status,
    )
}

/// Executes a voice call with timed WAV/DTMF, configurable VAD (wait-for-silence), auto mic mute,
/// remote hangup detection, and optional Branch 2 auto-retry if no confirmation SMS arrives.
#[allow(clippy::too_many_arguments)]
pub fn execute_voice_call_with_opts(
    session: &mut SerialSession,
    modem: &ModemSnapshot,
    number: &str,
    duration_sec: u32,
    timeline: &[CallTimelineAction],
    baud: u32,
    sounds_dir: &Path,
    voice: &VoiceService,
    db: &Database,
    stop_flag: &AtomicBool,
    opts: &VoiceCallOptions,
    on_status: &mut dyn FnMut(&str),
) -> anyhow::Result<VoiceCallOutcome> {
    let (primary, fallback_opt) = split_branches(timeline);
    let baseline_sms_id = max_sms_id(db);

    let first = run_single_voice_attempt(
        session,
        modem,
        number,
        duration_sec,
        &primary,
        baud,
        sounds_dir,
        voice,
        db,
        stop_flag,
        opts,
        "Ветка 1",
        on_status,
    )?;

    let mut all_events = first.events;
    let mut total_talk_sec = first.elapsed_talk_sec;
    let mut any_answered = first.answered;
    let mut used_fallback = false;
    let mut sms_confirmed: Option<String> = None;

    if let Some((wait_sec, keyword, fallback_actions)) = fallback_opt {
        if !stop_flag.load(Ordering::SeqCst) {
            on_status(&format!("Проверка SMS подтверждения ({wait_sec}с)..."));
            sms_confirmed = wait_for_confirmation_sms(
                session,
                db,
                &modem.imei,
                baseline_sms_id,
                wait_sec,
                &keyword,
                stop_flag,
                on_status,
            );
            if let Some(ref sms_info) = sms_confirmed {
                all_events.push(format!("SMS подтверждение получено: {sms_info}"));
            } else if !stop_flag.load(Ordering::SeqCst) {
                used_fallback = true;
                all_events.push(format!(
                    "SMS не получена за {wait_sec}с — автоповтор по ветке 2"
                ));
                on_status("SMS не пришла — автоповтор по ветке 2...");
                std::thread::sleep(Duration::from_millis(2000));
                let baseline2 = max_sms_id(db);
                let second = run_single_voice_attempt(
                    session,
                    modem,
                    number,
                    duration_sec,
                    &fallback_actions,
                    baud,
                    sounds_dir,
                    voice,
                    db,
                    stop_flag,
                    opts,
                    "Ветка 2",
                    on_status,
                )?;
                any_answered = any_answered || second.answered;
                total_talk_sec = total_talk_sec.saturating_add(second.elapsed_talk_sec);
                all_events.extend(second.events);
                if !stop_flag.load(Ordering::SeqCst) && second.answered {
                    sms_confirmed = wait_for_confirmation_sms(
                        session,
                        db,
                        &modem.imei,
                        baseline2,
                        wait_sec.min(25),
                        &keyword,
                        stop_flag,
                        on_status,
                    );
                    if let Some(ref sms_info) = sms_confirmed {
                        all_events.push(format!("SMS после ветки 2: {sms_info}"));
                    }
                }
            }
        }
    }

    let stopped_by_user = stop_flag.load(Ordering::SeqCst);
    let wav_errors = all_events
        .iter()
        .filter(|e| e.contains("ошибка WAV") || e.contains("ошибка VAD WAV"))
        .count();

    let summary = if stopped_by_user {
        format!("Звонок {number} ({total_talk_sec}с) — остановлено пользователем")
    } else if let Some(ref sms_info) = sms_confirmed {
        format!(
            "Звонок {number} ({total_talk_sec}с{}) — SMS подтверждена: {sms_info}",
            if used_fallback { ", ветка 2" } else { "" }
        )
    } else if used_fallback {
        format!(
            "Звонок {number} ({total_talk_sec}с) — выполнены ветки 1 и 2, SMS не пришла"
        )
    } else {
        format!(
            "Звонок {number} ({total_talk_sec}с, {}, пик RMS={})",
            if first.remote_dropped && !first.answered {
                "отбой/занято"
            } else if first.remote_dropped {
                "отбой абонентом"
            } else if first.answered {
                "ответ подтверждён"
            } else {
                "нет ответа за 25с"
            },
            first.peak_rms
        )
    };

    Ok(VoiceCallOutcome {
        summary,
        answered: any_answered,
        used_fallback,
        stopped_by_user,
        wav_errors,
        sms_confirmed,
        total_talk_sec,
        events: all_events,
    })
}
