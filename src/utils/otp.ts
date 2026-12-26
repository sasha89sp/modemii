/**
 * Extracts a likely one-time verification code (OTP, 4–8 digits) from SMS text.
 * Prefers digits near Russian/English keywords (`код`, `пароль`, `code`, `otp`, `pin`, `pass`).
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

  // Avoid matching phone numbers (+7..., 89...) or years like 2026 inside timestamps.
  const candidates = text.match(/(?<![+\d\-:])\b(\d{4,6})\b(?![\d\-:])/g);
  if (!candidates) return null;
  const filtered = candidates.filter((c) => !/^20\d{2}$/.test(c));
  return filtered[0] ?? null;
}
