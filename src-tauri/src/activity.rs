use crate::dto::{
    ActivityEventDto, ActivityPageDto, ExportBundleResultDto, ScreenshotResultDto, APP_VERSION,
};
use chrono::Local;
use std::collections::VecDeque;
use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::time::Instant;

pub const MAX_RING_ENTRIES: usize = 10_000;
const DEFAULT_PAGE_LIMIT: usize = 200;

#[derive(Debug, Clone)]
pub struct VisualMarkEntry {
    pub idx: u32,
    pub ts: String,
    pub tab: String,
    pub modem_label: String,
    pub active_port: String,
    pub note: String,
    pub path: String,
}

/// Masks sensitive credentials, PINs, NCK unlock codes, tokens, and Authorization headers
/// before any event is persisted or exported.
pub fn sanitize_log_text(input: &str) -> String {
    let mut out = input.to_string();

    // 1. Mask AT commands containing PIN/PUK or NCK unlock codes.
    out = mask_at_quoted_param(&out, "AT+CPIN=");
    out = mask_at_quoted_param(&out, "AT^CARDLOCK=");
    out = mask_at_quoted_param(&out, "AT+CLCK=");

    // 2. Mask Authorization headers (case-insensitive).
    out = mask_header_value(&out, "authorization:");
    out = mask_header_value(&out, "proxy-authorization:");

    // 3. Mask common key=value / key: value secrets.
    let secret_keys = [
        "pin",
        "puk",
        "nck",
        "password",
        "passwd",
        "pass",
        "ras_pass",
        "webdav_pass",
        "master_pass",
        "master_password",
        "token",
        "access_token",
        "refresh_token",
        "secret",
    ];
    for key in secret_keys {
        out = mask_kv_secret(&out, key);
    }

    out
}

fn mask_at_quoted_param(text: &str, prefix: &str) -> String {
    let upper = text.to_ascii_uppercase();
    let needle = prefix.to_ascii_uppercase();
    let mut result = String::with_capacity(text.len());
    let mut cursor = 0usize;

    while let Some(rel) = upper[cursor..].find(&needle) {
        let start = cursor + rel;
        let after_prefix = start + prefix.len();
        result.push_str(&text[cursor..after_prefix]);

        let rest = &text[after_prefix..];
        let end_rel = rest
            .find(|c: char| c == ' ' || c == ';' || c == '|' || c == '\r' || c == '\n')
            .unwrap_or(rest.len());
        let val = &rest[..end_rel];
        if val.starts_with('"') && val.ends_with('"') && val.len() >= 2 {
            result.push_str("\"***\"");
        } else {
            result.push_str("***");
        }
        cursor = after_prefix + end_rel;
    }
    result.push_str(&text[cursor..]);
    result
}

fn mask_header_value(text: &str, header_lower: &str) -> String {
    let lower = text.to_ascii_lowercase();
    let mut result = String::with_capacity(text.len());
    let mut cursor = 0usize;

    while let Some(rel) = lower[cursor..].find(header_lower) {
        let start = cursor + rel;
        let after_hdr = start + header_lower.len();
        result.push_str(&text[cursor..after_hdr]);
        let rest = &text[after_hdr..];
        let end_rel = rest
            .find(|c: char| c == '\r' || c == '\n' || c == '|' || c == ';')
            .unwrap_or(rest.len());
        result.push_str(" ***");
        cursor = after_hdr + end_rel;
    }
    result.push_str(&text[cursor..]);
    result
}

fn mask_kv_secret(text: &str, key_lower: &str) -> String {
    let lower = text.to_ascii_lowercase();
    let mut result = String::with_capacity(text.len());
    let mut cursor = 0usize;

    while let Some(rel) = lower[cursor..].find(key_lower) {
        let start = cursor + rel;
        let prev_ok = start == 0
            || !lower.as_bytes()[start - 1].is_ascii_alphanumeric()
                && lower.as_bytes()[start - 1] != b'_';
        let after_key = start + key_lower.len();

        if !prev_ok || after_key >= text.len() {
            result.push_str(&text[cursor..after_key]);
            cursor = after_key;
            continue;
        }

        let rest = &text[after_key..];
        let trimmed = rest.trim_start();
        let ws_len = rest.len() - trimmed.len();
        let sep = trimmed.chars().next();
        if sep != Some('=') && sep != Some(':') {
            result.push_str(&text[cursor..after_key]);
            cursor = after_key;
            continue;
        }

        result.push_str(&text[cursor..after_key + ws_len + 1]);
        let val_start = &trimmed[1..];
        let lead_ws = val_start.len() - val_start.trim_start().len();
        result.push_str(&val_start[..lead_ws]);
        let actual_val = &val_start[lead_ws..];

        let val_end = if let Some(stripped) = actual_val.strip_prefix('"') {
            stripped.find('"').map(|i| i + 2).unwrap_or(actual_val.len())
        } else if let Some(stripped) = actual_val.strip_prefix('\'') {
            stripped.find('\'').map(|i| i + 2).unwrap_or(actual_val.len())
        } else {
            actual_val
                .find(|c: char| c.is_whitespace() || c == ',' || c == ';' || c == '|' || c == '&')
                .unwrap_or(actual_val.len())
        };

        result.push_str("***");
        cursor = after_key + ws_len + 1 + lead_ws + val_end;
    }

    result.push_str(&text[cursor..]);
    result
}

pub struct ActivityMonitor {
    pub session_id: String,
    pub session_started_at: String,
    pub session_started_instant: Instant,
    pub logs_dir: PathBuf,
    pub screenshots_dir: PathBuf,
    pub ring_path: PathBuf,
    next_seq: u64,
    ring: VecDeque<ActivityEventDto>,
    pub visual_marks: Vec<VisualMarkEntry>,
}

impl ActivityMonitor {
    pub fn new(data_dir: &Path) -> Self {
        let logs_dir = data_dir.join("Logs");
        let screenshots_dir = logs_dir.join("screenshots");
        let ring_path = logs_dir.join("activity-ring.jsonl");
        let now = Local::now();
        let session_id = format!("sess_{}", now.format("%Y%m%d_%H%M%S"));
        let session_started_at = now.format("%Y-%m-%d %H:%M:%S.%3f").to_string();

        let mut ring = VecDeque::new();
        let mut next_seq = 1u64;

        if ring_path.exists() {
            if let Ok(file) = fs::File::open(&ring_path) {
                for line in BufReader::new(file).lines().map_while(Result::ok) {
                    if let Ok(ev) = serde_json::from_str::<ActivityEventDto>(&line) {
                        if ev.seq >= next_seq {
                            next_seq = ev.seq + 1;
                        }
                        ring.push_back(ev);
                    }
                }
            }
            while ring.len() > MAX_RING_ENTRIES {
                ring.pop_front();
            }
        }

        Self {
            session_id,
            session_started_at,
            session_started_instant: Instant::now(),
            logs_dir,
            screenshots_dir,
            ring_path,
            next_seq,
            ring,
            visual_marks: Vec::new(),
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn record(
        &mut self,
        tag: &str,
        source: &str,
        active_port: &str,
        source_port: &str,
        raw_message: &str,
        duration_ms: Option<u64>,
        error_code: Option<String>,
    ) -> ActivityEventDto {
        let ev = ActivityEventDto {
            seq: self.next_seq,
            session_id: self.session_id.clone(),
            ts: Local::now().format("%H:%M:%S").to_string(),
            tag: tag.to_ascii_uppercase(),
            source: source.to_string(),
            active_port: active_port.to_string(),
            source_port: source_port.to_string(),
            message: sanitize_log_text(raw_message),
            duration_ms,
            error_code,
        };
        self.next_seq += 1;
        self.ring.push_back(ev.clone());

        if self.ring.len() > MAX_RING_ENTRIES {
            self.ring.pop_front();
            let _ = self.rewrite_ring();
        } else {
            let _ = self.append_ring(&ev);
        }
        ev
    }

    pub fn query(
        &self,
        scope: &str,
        tag_filter: &str,
        offset: usize,
        limit: usize,
    ) -> ActivityPageDto {
        let eff_limit = if limit == 0 {
            DEFAULT_PAGE_LIMIT
        } else {
            limit.min(2_000)
        };
        let filter_upper = tag_filter.trim().to_ascii_uppercase();
        let all_tags = filter_upper.is_empty() || filter_upper == "ALL";
        let full_history = scope == "history";

        let mut total_count = 0usize;
        let mut error_count = 0usize;
        let mut warn_count = 0usize;
        let mut items = Vec::with_capacity(eff_limit.min(256));

        for ev in self.ring.iter().rev() {
            if !full_history && ev.session_id != self.session_id {
                continue;
            }
            if !all_tags && ev.tag != filter_upper {
                continue;
            }
            if total_count >= offset && items.len() < eff_limit {
                items.push(ev.clone());
            }
            total_count += 1;
            if ev.tag == "ERR" {
                error_count += 1;
            } else if ev.tag == "WARN" {
                warn_count += 1;
            }
        }
        let has_more = offset + items.len() < total_count;

        ActivityPageDto {
            session_id: self.session_id.clone(),
            total_count,
            error_count,
            warn_count,
            offset,
            limit: eff_limit,
            has_more,
            items,
        }
    }

    /// Returns all matching events newest-first without the 500-row UI pagination cap.
    pub fn all_events_for_report(&self, scope: &str) -> Vec<ActivityEventDto> {
        self.ring
            .iter()
            .rev()
            .filter(|ev| scope == "history" || ev.session_id == self.session_id)
            .cloned()
            .collect()
    }

    pub fn session_summary_counts(&self) -> (usize, usize, usize, u64) {
        let mut total = 0usize;
        let mut errs = 0usize;
        let mut warns = 0usize;
        for ev in &self.ring {
            if ev.session_id == self.session_id {
                total += 1;
                if ev.tag == "ERR" {
                    errs += 1;
                } else if ev.tag == "WARN" {
                    warns += 1;
                }
            }
        }
        (total, errs, warns, self.session_started_instant.elapsed().as_secs())
    }

    pub fn record_visual_mark(
        &mut self,
        tab: &str,
        modem_label: &str,
        active_port: &str,
        note: &str,
    ) -> Result<ScreenshotResultDto, String> {
        fs::create_dir_all(&self.screenshots_dir)
            .map_err(|e| format!("Не удалось создать папку скриншотов: {e}"))?;
        let now = Local::now();
        let ts_exact = now.format("%Y-%m-%d %H:%M:%S.%3f").to_string();
        let fname = format!("mark_f8_{}.png", now.format("%Y%m%d_%H%M%S_%3f"));
        let path = self.screenshots_dir.join(fname);
        let path_str = path.to_string_lossy().to_string();
        let idx = (self.visual_marks.len() as u32) + 1;
        let safe_tab = if tab.trim().is_empty() { "unknown" } else { tab.trim() };
        let safe_note = if note.trim().is_empty() {
            "Визуальная отметка F8 (защита от чёрных кадров WebView2)".to_string()
        } else {
            sanitize_log_text(note.trim())
        };

        self.visual_marks.push(VisualMarkEntry {
            idx,
            ts: ts_exact.clone(),
            tab: safe_tab.to_string(),
            modem_label: modem_label.to_string(),
            active_port: active_port.to_string(),
            note: safe_note.clone(),
            path: path_str.clone(),
        });

        self.record(
            "MARK",
            "F8",
            active_port,
            "",
            &format!(
                "[F8 #{idx} · {ts_exact}] вкладка={safe_tab} | модем={modem_label} | {safe_note} | file={path_str}"
            ),
            Some(1),
            None,
        );

        Ok(ScreenshotResultDto {
            saved: true,
            path: path_str,
            note: format!("F8 #{idx} · {ts_exact} · вкладка «{safe_tab}»"),
        })
    }

    pub fn write_report_file(
        &self,
        content: &str,
        entries_written: usize,
    ) -> Result<ExportBundleResultDto, String> {
        fs::create_dir_all(&self.logs_dir)
            .map_err(|e| format!("Не удалось создать папку логов: {e}"))?;
        let fname = format!("unified_dump_{}.txt", Local::now().format("%Y%m%d_%H%M%S"));
        let target = self.logs_dir.join(fname);
        fs::write(&target, content.as_bytes())
            .map_err(|e| format!("Не удалось записать дамп: {e}"))?;
        Ok(ExportBundleResultDto {
            path: target.to_string_lossy().to_string(),
            entries_written,
            size_bytes: content.len() as u64,
        })
    }

    pub fn clear_session(&mut self) {
        let sid = self.session_id.clone();
        self.ring.retain(|ev| ev.session_id != sid);
        let _ = self.rewrite_ring();
    }

    pub fn record_screenshot(&mut self, note: &str) -> Result<ScreenshotResultDto, String> {
        fs::create_dir_all(&self.screenshots_dir)
            .map_err(|e| format!("Не удалось создать папку скриншотов: {e}"))?;
        let fname = format!("screen_{}.png", Local::now().format("%Y%m%d_%H%M%S"));
        let path = self.screenshots_dir.join(fname);
        let path_str = path.to_string_lossy().to_string();

        // Stage 1: guard against WebView2 black-frame captures when desktop capture runs in Stage 2.
        let safe_note = if note.trim().is_empty() {
            "Зарегистрирован запрос скриншота F9 (нативный захват окна подключается на Этапе 2 без чёрных кадров WebView2)."
        } else {
            note.trim()
        };

        self.record("INFO", "Monitor", "", "", &format!("F9 скриншот: {path_str} ({safe_note})"), Some(1), None);

        Ok(ScreenshotResultDto {
            saved: true,
            path: path_str,
            note: safe_note.to_string(),
        })
    }

    pub fn export_unified_bundle(
        &self,
        scope: &str,
        extra_header: &str,
    ) -> Result<ExportBundleResultDto, String> {
        fs::create_dir_all(&self.logs_dir)
            .map_err(|e| format!("Не удалось создать папку логов: {e}"))?;
        let fname = format!("unified_dump_{}.txt", Local::now().format("%Y%m%d_%H%M%S"));
        let target = self.logs_dir.join(fname);

        let page = self.query(scope, "ALL", 0, DEFAULT_PAGE_LIMIT);
        let mut content = String::new();
        content.push_str(&format!(
            "=== Huawei E173 Studio v{APP_VERSION} — Unified Observability Bundle ===\n"
        ));
        content.push_str(&format!("Session: {}\n", self.session_id));
        content.push_str(&format!("Scope: {scope}\n"));
        content.push_str(&format!("Exported: {}\n", Local::now().to_rfc3339()));
        content.push_str(&sanitize_log_text(extra_header));
        content.push_str("\n--- EVENTS (NEWEST FIRST) ---\n");

        for ev in &page.items {
            let dur = ev
                .duration_ms
                .map(|d| format!(" [{d}ms]"))
                .unwrap_or_default();
            let err = ev
                .error_code
                .as_deref()
                .map(|c| format!(" ({c})"))
                .unwrap_or_default();
            content.push_str(&format!(
                "[{}] {:<5} {:<14} active={} src={}{}{} {}\n",
                ev.ts, ev.tag, ev.source, ev.active_port, ev.source_port, dur, err, ev.message
            ));
        }

        fs::write(&target, content.as_bytes())
            .map_err(|e| format!("Не удалось записать дамп: {e}"))?;

        Ok(ExportBundleResultDto {
            path: target.to_string_lossy().to_string(),
            entries_written: page.items.len(),
            size_bytes: content.len() as u64,
        })
    }

    fn append_ring(&self, ev: &ActivityEventDto) -> std::io::Result<()> {
        fs::create_dir_all(&self.logs_dir)?;
        let line = serde_json::to_string(ev).unwrap_or_default();
        let mut f = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.ring_path)?;
        writeln!(f, "{line}")
    }

    fn rewrite_ring(&self) -> std::io::Result<()> {
        fs::create_dir_all(&self.logs_dir)?;
        let tmp = self.ring_path.with_extension("jsonl.tmp");
        {
            let mut f = fs::File::create(&tmp)?;
            for ev in &self.ring {
                if let Ok(line) = serde_json::to_string(ev) {
                    writeln!(f, "{line}")?;
                }
            }
            f.sync_all()?;
        }
        fs::rename(tmp, &self.ring_path)
    }
}

#[cfg(test)]
mod tests {
    use super::sanitize_log_text;

    #[test]
    fn masks_sensitive_values() {
        let raw = "TX AT+CPIN=\"1234\"; AT^CARDLOCK=87654321; webdav_pass=MySecret99 Authorization: Bearer abc.def.ghi";
        let clean = sanitize_log_text(raw);
        assert!(!clean.contains("1234"));
        assert!(!clean.contains("87654321"));
        assert!(!clean.contains("MySecret99"));
        assert!(!clean.contains("abc.def.ghi"));
    }
}
