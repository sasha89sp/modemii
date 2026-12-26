/**
 * Client-side credential sanitizer mirroring src-tauri/src/activity.rs::sanitize_log_text.
 * Masks PIN, PUK, NCK, AT+CPIN=/AT^CARDLOCK=, passwords, tokens, and Authorization headers.
 */
export function sanitizeClientLogText(input: string): string {
  if (!input) return '';
  let out = input;

  // Mask AT commands carrying PIN/PUK/NCK codes
  out = out.replace(
    /(AT\+(?:CPIN|CLCK)=|AT\^CARDLOCK=)("[^"]*"|[^\s;|]+)/gi,
    (_match, prefix: string, value: string) =>
      value.startsWith('"') && value.endsWith('"') ? `${prefix}"***"` : `${prefix}***`,
  );

  // Mask Authorization / Proxy-Authorization headers
  out = out.replace(
    /((?:proxy-)?authorization\s*:\s*)([^\r\n;|]+)/gi,
    '$1***',
  );

  // Mask common key=value / key: value secrets
  out = out.replace(
    /\b(pin|puk|nck|password|passwd|pass|ras_pass|webdav_pass|master_pass|master_password|token|access_token|refresh_token|secret)(\s*[:=]\s*)("[^"]*"|'[^']*'|[^\s,;|&]+)/gi,
    '$1$2***',
  );

  return out;
}

export function sanitizePhoneNumber(raw: string): string {
  const cleaned = raw.replace(/[^\d+*#]/g, '');
  if (cleaned.startsWith('+7+7')) {
    return '+7' + cleaned.slice(4);
  }
  if (cleaned.startsWith('++')) {
    return '+' + cleaned.replace(/^\++/, '');
  }
  return cleaned;
}
