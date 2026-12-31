/**
 * Extracts a likely one-time verification code (OTP, 4–8 digits) from SMS text.
 * Prefers digits near Russian/English keywords (`код`, `пароль`, `code`, `otp`, `pin`, `pass`).
 * Ignores service short numbers (`0890`, `0500`, `0611`, etc.) and phone prompt contexts
 * in keywordless fallback matching.
 */
export function extractOtpCode(text: string): string | null {
  if (!text) return null;
  const keywordRegex =
    /(?:код|парол[ья]|подтверждени[яе]|проверочн\w*|code|otp|pin|pass(?:word)?|token)[^\d]{0,18}(\d{4,8})\b/i;
  const kwMatch = text.match(keywordRegex);
  if (kwMatch?.[1]) return kwMatch[1];

  const reverseRegex =
    /\b(\d{4,8})[^\d]{0,14}(?:код|парол[ья]|подтверждени[яе]|code|otp)\b/i;
  const revMatch = text.match(reverseRegex);
  if (revMatch?.[1]) return revMatch[1];

  // Fallback without explicit OTP keyword: avoid years (20xx), leading-zero service numbers (0890),
  // and numbers immediately preceded by phone/call prompts ("позвоните нам: 0890", "тел: ...").
  const re = /(?<![+\d\-:])\b(\d{4,6})\b(?![\d\-:])/g;
  const callContextRegex =
    /(?:позвон\w*|звон\w*|тел(?:ефон)?|горяч\w*\s+лини\w*|справк\w*|call|phone)[\s:.\-а-яёa-z]{0,18}$/i;

  let m: RegExpExecArray | null;
  while ((m = re.exec(text)) !== null) {
    const candidate = m[1];
    if (/^20\d{2}$/.test(candidate)) continue;
    if (candidate.startsWith('0')) continue;
    const prefix = text.slice(Math.max(0, m.index - 28), m.index);
    if (callContextRegex.test(prefix)) continue;
    return candidate;
  }
  return null;
}
