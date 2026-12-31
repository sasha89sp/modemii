import { isTauriRuntime, tauriBridge } from '../api/tauriBridge';

/**
 * Copies text reliably in both Tauri desktop (native Win32 CF_UNICODETEXT via Rust)
 * and standard browsers / WebView preview (navigator.clipboard with execCommand fallback).
 */
export async function copyTextReliable(text: string): Promise<boolean> {
  if (!text) return false;

  if (isTauriRuntime()) {
    try {
      const res = await tauriBridge.clipboardCopyText(text);
      if (res?.ok) return true;
    } catch {
      // fall through to WebView clipboard API
    }
  }

  try {
    if (navigator.clipboard?.writeText) {
      await navigator.clipboard.writeText(text);
      return true;
    }
  } catch {
    // fall through to execCommand fallback
  }

  try {
    const ta = document.createElement('textarea');
    ta.value = text;
    ta.setAttribute('readonly', '');
    ta.style.position = 'fixed';
    ta.style.top = '-9999px';
    ta.style.left = '-9999px';
    document.body.appendChild(ta);
    ta.select();
    const ok = document.execCommand('copy');
    document.body.removeChild(ta);
    return ok;
  } catch {
    return false;
  }
}

/**
 * Extracts the last 6 digits from a phone number or call popup subtitle.
 */
export function extractLastSixDigits(raw: string): string | null {
  if (!raw) return null;
  // Strip parenthesized modem tags like " (МТС-1 · COM22)" if subtitle was passed.
  const withoutTag = raw.replace(/\s*\([^)]*\)\s*$/, '').trim();
  const digits = withoutTag.replace(/\D/g, '');
  if (digits.length < 6) return null;
  return digits.slice(-6);
}
