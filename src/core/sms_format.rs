//! Formatting, OTP extraction, and sender filtering for SMS forwarding.

pub const DEFAULT_FORWARD_TEMPLATE: &str = "[{modem}] {sender}: {text}";

/// Extracts the first standalone 4..=8 digit verification code from SMS text.
/// Mirrors the frontend helper in `src/utils/otp.ts` without requiring a regex crate.
pub fn extract_otp_code(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    while i < len {
        if bytes[i].is_ascii_digit() {
            let start = i;
            while i < len && bytes[i].is_ascii_digit() {
                i += 1;
            }
            let token_len = i - start;
            let left_ok = start == 0 || !bytes[start - 1].is_ascii_alphanumeric();
            let right_ok = i == len || !bytes[i].is_ascii_alphanumeric();
            if left_ok && right_ok && (4..=8).contains(&token_len) {
                return Some(text[start..i].to_string());
            }
        } else {
            i += 1;
        }
    }
    None
}

/// Checks whether a sender matches a comma-separated filter list.
/// - `mode == "only"`: whitelist (only matching senders pass; empty list passes all).
/// - `mode == "ignore"` (default): blacklist (matching senders are skipped).
pub fn sender_matches_filter(sender: &str, mode: &str, list_csv: &str) -> bool {
    let tokens: Vec<String> = list_csv
        .split(',')
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty())
        .collect();
    if tokens.is_empty() {
        return true;
    }

    let sender_lc = sender.trim().to_lowercase();
    let sender_digits: String = sender_lc.chars().filter(|c| c.is_ascii_digit()).collect();

    let hit = tokens.iter().any(|tok| {
        if sender_lc.contains(tok) {
            return true;
        }
        let tok_digits: String = tok.chars().filter(|c| c.is_ascii_digit()).collect();
        !tok_digits.is_empty()
            && !sender_digits.is_empty()
            && tok_digits.len() >= 3
            && sender_digits.ends_with(&tok_digits)
    });

    if mode == "only" {
        hit
    } else {
        !hit
    }
}

/// Formats an SMS message using the configured template and content mode.
/// - `content_mode == "full_text"` (default): renders the template with full body.
/// - `content_mode == "otp_only"`: returns only the 4–8 digit code when found;
///   otherwise falls back to the full formatted message.
pub fn format_sms_forward_text(
    template: &str,
    modem_label: &str,
    sender: &str,
    body: &str,
    content_mode: &str,
) -> String {
    if content_mode == "otp_only" {
        if let Some(code) = extract_otp_code(body) {
            return code;
        }
    }

    let tpl = if template.trim().is_empty() {
        DEFAULT_FORWARD_TEMPLATE
    } else {
        template.trim()
    };
    let modem = if modem_label.trim().is_empty() {
        "Modem"
    } else {
        modem_label.trim()
    };
    let time_str = chrono::Local::now().format("%H:%M").to_string();
    tpl.replace("{modem}", modem)
        .replace("{sender}", sender.trim())
        .replace("{text}", body.trim())
        .replace("{time}", &time_str)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_extract_otp_code() {
        assert_eq!(extract_otp_code("Код подтверждения: 482910"), Some("482910".into()));
        assert_eq!(extract_otp_code("PIN 1234 никому не сообщайте"), Some("1234".into()));
        assert_eq!(extract_otp_code("Заказ №1234567890 отменён"), None);
        assert_eq!(extract_otp_code("Баланс 85.20р"), None);
        assert_eq!(extract_otp_code("Код abc1234def не код"), None);
    }

    #[test]
    fn test_sender_filters() {
        assert!(sender_matches_filter("900", "ignore", ""));
        assert!(!sender_matches_filter("900", "ignore", "900, MTC"));
        assert!(sender_matches_filter("Tinkoff", "ignore", "900, MTC"));
        assert!(sender_matches_filter("+79991234567", "only", "4567, 900"));
        assert!(!sender_matches_filter("MegaFon", "only", "4567, 900"));
    }

    #[test]
    fn test_format_modes() {
        assert_eq!(
            format_sms_forward_text("[{modem}] {sender}: {text}", "МТС-1", "900", "Код 5544", "full_text"),
            "[МТС-1] 900: Код 5544"
        );
        assert_eq!(
            format_sms_forward_text("[{modem}] {sender}: {text}", "МТС-1", "900", "Код 5544", "otp_only"),
            "5544"
        );
        assert_eq!(
            format_sms_forward_text("[{modem}] {sender}: {text}", "МТС-1", "900", "Пополнение 50р", "otp_only"),
            "[МТС-1] 900: Пополнение 50р"
        );
    }
}
