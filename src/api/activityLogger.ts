import type { ActivityEventDto, ActivityPageDto, LogTag } from '../types/models';
import { sanitizeClientLogText } from '../utils/sanitize';

const MAX_LOCAL_RING = 10_000;
const DEFAULT_LIMIT = 200;

export function nowTimeStr(): string {
  return new Date().toTimeString().slice(0, 8);
}

class ClientActivityLogger {
  private sessionId = `sess_${new Date().toISOString().replace(/[:.TZ-]/g, '').slice(0, 14)}`;
  private nextSeq = 1;
  private ring: ActivityEventDto[] = [];
  private listeners = new Set<() => void>();
  private tauriForwarder: ((ev: Omit<ActivityEventDto, 'seq' | 'sessionId' | 'ts'>) => Promise<void>) | null = null;

  constructor() {
    const inTauri = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
    if (!inTauri) {
      this.seedInitial();
    }
  }

  private seedInitial() {
    this.pushLocal('RX', 'МТС-1 (COM22)', '', 'COM22', 'USSD *100# → Баланс: 18,19р', 310, null);
    this.pushLocal('DIAG', 'МТС-1 (COM22)', '', 'COM22', 'USSD *100# raw: TX AT+CUSD=1,"AA180C3602",15 | RX OK | +CUSD: 0,"0411...",72', 312, null);
    this.pushLocal('TX', 'МТС-1 (COM22)', '', 'COM22', 'USSD *100# (DCS 15)', 12, null);
    this.pushLocal('RX', 'МТС-1 (COM22)', '', 'COM22', '^CEND:1,13,29,16', 4, null);
    this.pushLocal('TX', 'МТС-1 (COM22)', '', 'COM22', 'AT+CHUP', 9, null);
    this.pushLocal('URC', 'МТС-1 (COM22)', '', 'COM22', '^CONN: собеседник ответил (call_id=1), AT^DDSETEX=2 + CLVL=5', 0, null);
    this.pushLocal('TX', 'МТС-1 (COM22)', '', 'COM22', 'ATD+78633092360;', 18, null);
    this.pushLocal('INFO', 'SMS', '', 'COM22', 'Выгружено с модемов: прочитано 1, новых +1, очищено слотов: 1', 120, null);
    this.pushLocal('ERR', 'Нет-1 (COM4)', 'COM4', 'COM4', '+CME ERROR: 10 (SIM not inserted)', 42, 'CME_10');
  }

  setSessionId(sid: string) {
    if (sid) this.sessionId = sid;
  }

  getSessionId(): string {
    return this.sessionId;
  }

  attachTauriForwarder(fn: (ev: Omit<ActivityEventDto, 'seq' | 'sessionId' | 'ts'>) => Promise<void>) {
    this.tauriForwarder = fn;
  }

  subscribe(listener: () => void): () => void {
    this.listeners.add(listener);
    return () => {
      this.listeners.delete(listener);
    };
  }

  private emit() {
    this.listeners.forEach((fn) => fn());
  }

  private pushLocal(
    tag: string,
    source: string,
    activePort: string,
    sourcePort: string,
    rawMessage: string,
    durationMs: number | null,
    errorCode: string | null,
  ): ActivityEventDto {
    const ev: ActivityEventDto = {
      seq: this.nextSeq++,
      sessionId: this.sessionId,
      ts: nowTimeStr(),
      tag: tag.toUpperCase(),
      source,
      activePort,
      sourcePort,
      message: sanitizeClientLogText(rawMessage),
      durationMs,
      errorCode,
    };
    this.ring.push(ev);
    if (this.ring.length > MAX_LOCAL_RING) {
      this.ring.shift();
    }
    return ev;
  }

  log(
    tag: Exclude<LogTag, 'ALL'>,
    source: string,
    message: string,
    opts?: { activePort?: string; sourcePort?: string; durationMs?: number | null; errorCode?: string | null },
  ): ActivityEventDto {
    const ev = this.pushLocal(
      tag,
      source,
      opts?.activePort ?? '',
      opts?.sourcePort ?? '',
      message,
      opts?.durationMs ?? null,
      opts?.errorCode ?? null,
    );
    this.emit();
    if (this.tauriForwarder) {
      void this.tauriForwarder({
        tag: ev.tag,
        source: ev.source,
        activePort: ev.activePort,
        sourcePort: ev.sourcePort,
        message: ev.message,
        durationMs: ev.durationMs,
        errorCode: ev.errorCode,
      });
    }
    return ev;
  }

  async track<T>(
    source: string,
    actionLabel: string,
    fn: () => Promise<T>,
    opts?: { activePort?: string; sourcePort?: string; tag?: Exclude<LogTag, 'ALL'>; backendLogged?: boolean },
  ): Promise<T> {
    const start = performance.now();
    try {
      const result = await fn();
      const durationMs = Math.round(performance.now() - start);
      if (!(this.tauriForwarder !== null && opts?.backendLogged)) {
        this.log(opts?.tag ?? 'INFO', source, actionLabel, {
          activePort: opts?.activePort,
          sourcePort: opts?.sourcePort,
          durationMs,
        });
      }
      return result;
    } catch (err) {
      const durationMs = Math.round(performance.now() - start);
      const msg = err instanceof Error ? err.message : String(err);
      this.log('ERR', source, `${actionLabel}: ${msg}`, {
        activePort: opts?.activePort,
        sourcePort: opts?.sourcePort,
        durationMs,
        errorCode: 'IPC_ERR',
      });
      throw err;
    }
  }

  query(scope: 'session' | 'history', tagFilter: LogTag, offset = 0, limit = DEFAULT_LIMIT): ActivityPageDto {
    const filtered = [...this.ring]
      .reverse()
      .filter((e) => scope === 'history' || e.sessionId === this.sessionId)
      .filter((e) => tagFilter === 'ALL' || e.tag === tagFilter);

    const errorCount = filtered.filter((e) => e.tag === 'ERR').length;
    const warnCount = filtered.filter((e) => e.tag === 'WARN').length;
    const items = filtered.slice(offset, offset + limit);

    return {
      sessionId: this.sessionId,
      totalCount: filtered.length,
      errorCount,
      warnCount,
      offset,
      limit,
      hasMore: offset + items.length < filtered.length,
      items,
    };
  }

  clearSession() {
    this.ring = this.ring.filter((e) => e.sessionId !== this.sessionId);
    this.emit();
  }

  formatTextBundle(scope: 'session' | 'history', version: string, extraHeader = ''): string {
    const page = this.query(scope, 'ALL', 0, DEFAULT_LIMIT);
    const lines = [
      `=== Huawei E173 Studio v${version} — Unified Observability Bundle ===`,
      `Session: ${this.sessionId}`,
      `Scope: ${scope}`,
      `Exported: ${new Date().toISOString()}`,
    ];
    if (extraHeader.trim()) {
      lines.push(sanitizeClientLogText(extraHeader.trim()));
    }
    lines.push('--- EVENTS (NEWEST FIRST) ---');
    for (const ev of page.items) {
      const dur = ev.durationMs !== null ? ` [${ev.durationMs}ms]` : '';
      const err = ev.errorCode ? ` (${ev.errorCode})` : '';
      lines.push(
        `[${ev.ts}] ${ev.tag.padEnd(5)} ${ev.source.padEnd(14)} active=${ev.activePort} src=${ev.sourcePort}${dur}${err} ${ev.message}`,
      );
    }
    return lines.join('\n');
  }
}

export const activityLogger = new ClientActivityLogger();
