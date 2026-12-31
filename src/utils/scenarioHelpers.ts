import type {
  ScenarioItemDto,
  ScenarioStepDto,
  TaskPresetsStore,
} from '../types/models';

export const SCENARIO_STEP_TYPES = [
  'Номер USSD',
  'Произв. USSD',
  'Баланс',
  'Отпр. SMS',
  'Пауза (с)',
  'Звонок+WAV/DTMF',
  'DTMF',
  'Контакт',
] as const;

export const SCENARIO_STEP_HINTS: Record<string, [string, string, string]> = {
  'Номер USSD': ['USSD-код (*111*0887#)', 'DCS (DCS 15 / DCS 72)', '—'],
  'Произв. USSD': ['USSD-код (*100#)', 'DCS (DCS 15 / DCS 72)', '—'],
  'Баланс': ['USSD-код (*100#)', 'Ожидание SMS (с, авто 20)', 'Фильтр отправителя (опц.)'],
  'Отпр. SMS': ['Номер получателя (+7...)', 'Текст SMS', 'Мин. баланс (₽, опц.)'],
  'Пауза (с)': ['Секунды (1–600, напр. 2)', '—', '—'],
  'Звонок+WAV/DTMF': [
    'Номер абонента (напр. 0890)',
    'Длит. (1–1800 с, 180 = 3 мин)',
    '12:mob.wav,28:da.wav или vad:da.wav || sms:35 | vad:mob.wav,vad:da.wav',
  ],
  'DTMF': ['Цифры DTMF (напр. 12#)', '—', '—'],
  'Контакт': ['Имя контакта (напр. Иван МТС)', 'Номер (+79001234567)', 'SIM или SQLite'],
};

export const SCENARIO_STEP_LABELS: Record<string, [string, string, string, string]> = {
  'Номер USSD': ['USSD-код запроса', 'Кодировка (DCS)', '—', 'Заметка (подпись шага)'],
  'Произв. USSD': ['USSD-код', 'Кодировка (DCS)', '—', 'Заметка (подпись шага)'],
  'Баланс': ['USSD баланса', 'Ждать ответную SMS (сек)', 'Фильтр отправителя SMS', 'Заметка (подпись шага)'],
  'Отпр. SMS': ['Номер получателя', 'Текст сообщения', 'Мин. баланс (₽, опц.)', 'Заметка (подпись шага)'],
  'Пауза (с)': ['Длительность паузы (сек)', '—', '—', 'Заметка (подпись шага)'],
  'Звонок+WAV/DTMF': ['Номер абонента', 'Макс. длительность звонка (с)', 'Сценарий аудио / DTMF (авто)', 'Заметка (подпись шага)'],
  'DTMF': ['Цифры DTMF (* # 0-9)', '—', '—', 'Заметка (подпись шага)'],
  'Контакт': ['Имя контакта', 'Номер телефона', 'Хранилище', 'Заметка (подпись шага)'],
};

export type StepStatus = 'idle' | 'running' | 'ok' | 'warn' | 'error' | 'skipped';

export interface StepRunState {
  status: StepStatus;
  command?: string;
  text: string;
}

export interface StepColumnPrefs {
  note: boolean;
  command: boolean;
  status: boolean;
  param2: boolean;
  param3: boolean;
  result: boolean;
  lastRunAt: boolean;
}

export const DEFAULT_STEP_COLUMNS: StepColumnPrefs = {
  note: true,
  command: true,
  status: true,
  param2: true,
  param3: true,
  result: true,
  lastRunAt: true,
};

export function formatTalkDuration(totalSec: number): string {
  const s = Math.max(0, Math.floor(totalSec || 0));
  const m = Math.floor(s / 60);
  const rem = s % 60;
  return `${m}:${String(rem).padStart(2, '0')}`;
}

export function parseSecondsListInput(raw: string): number[] {
  const matches = raw.match(/\d+/g);
  if (!matches) return [];
  const seen = new Set<number>();
  for (const m of matches) {
    const n = Math.max(0, Math.min(1800, Number(m)));
    if (Number.isFinite(n)) seen.add(n);
  }
  return Array.from(seen).sort((a, b) => a - b);
}

export interface CallTimelineChip {
  kind: 'timedWav' | 'vadWav' | 'timedDtmf' | 'fallback';
  raw: string;
  label: string;
  sec?: number;
  file?: string;
  branchIdx: number;
  tokenIdx: number;
}

function splitCallBranches(spec: string): { primary: string; fallbackHead: string | null; fallbackBody: string | null } {
  const idx = spec.indexOf('||');
  if (idx === -1) return { primary: spec.trim(), fallbackHead: null, fallbackBody: null };
  const primary = spec.slice(0, idx).trim();
  const rest = spec.slice(idx + 2).trim();
  const pipeIdx = rest.indexOf('|');
  if (pipeIdx === -1) return { primary, fallbackHead: null, fallbackBody: rest };
  return {
    primary,
    fallbackHead: rest.slice(0, pipeIdx).trim(),
    fallbackBody: rest.slice(pipeIdx + 1).trim(),
  };
}

function classifyBranchTokens(branchStr: string, branchIdx: number): CallTimelineChip[] {
  const tokens = branchStr
    .split(',')
    .map((t) => t.trim())
    .filter(Boolean);
  return tokens.map((tok, tokenIdx) => {
    const low = tok.toLowerCase();
    if (
      low.startsWith('vad:') ||
      low.startsWith('silence:') ||
      low.startsWith('тишина:') ||
      low.startsWith('пауза:')
    ) {
      const parts = tok.split(':');
      const file = parts[parts.length - 1]?.trim() || tok;
      return {
        kind: 'vadWav',
        raw: tok,
        label: `После тишины · ${file}`,
        file,
        branchIdx,
        tokenIdx,
      };
    }
    const colonIdx = tok.indexOf(':');
    if (colonIdx > 0) {
      const secNum = Number(tok.slice(0, colonIdx).trim());
      const payload = tok.slice(colonIdx + 1).trim();
      if (Number.isFinite(secNum) && secNum >= 0 && payload) {
        if (payload.toLowerCase().endsWith('.wav')) {
          return {
            kind: 'timedWav',
            raw: tok,
            label: `${secNum}с · ${payload}`,
            sec: secNum,
            file: payload,
            branchIdx,
            tokenIdx,
          };
        }
        return {
          kind: 'timedDtmf',
          raw: tok,
          label: `${secNum}с · DTMF ${payload}`,
          sec: secNum,
          branchIdx,
          tokenIdx,
        };
      }
    }
    if (low.endsWith('.wav')) {
      return {
        kind: 'timedWav',
        raw: tok,
        label: `3с · ${tok}`,
        sec: 3,
        file: tok,
        branchIdx,
        tokenIdx,
      };
    }
    return {
      kind: 'timedDtmf',
      raw: tok,
      label: `3с · DTMF ${tok}`,
      sec: 3,
      branchIdx,
      tokenIdx,
    };
  });
}

export function parseCallTimelineChips(spec: string): { items: CallTimelineChip[]; maxSec: number } {
  const { primary, fallbackHead, fallbackBody } = splitCallBranches(spec);
  const items: CallTimelineChip[] = [];
  if (primary) items.push(...classifyBranchTokens(primary, 0));
  if (fallbackHead || fallbackBody) {
    const waitMatch = (fallbackHead ?? '').match(/sms\s*:\s*(\d+)/i);
    const waitLabel = waitMatch ? `Если нет SMS (${waitMatch[1]}с)` : 'Запасная ветка';
    items.push({
      kind: 'fallback',
      raw: fallbackHead ?? '',
      label: `↻ ${waitLabel}`,
      branchIdx: 1,
      tokenIdx: -1,
    });
    if (fallbackBody) items.push(...classifyBranchTokens(fallbackBody, 1));
  }
  const maxSec = items.reduce((m, it) => (typeof it.sec === 'number' && it.sec > m ? it.sec : m), 0);
  return { items, maxSec };
}

export function findMissingWavFiles(
  spec: string,
  availableFiles: ReadonlyArray<{ name: string }>,
): string[] {
  const trimmed = spec.trim();
  if (!trimmed) return [];
  const available = new Set(availableFiles.map((f) => f.name.trim().toLowerCase()).filter(Boolean));
  const { items } = parseCallTimelineChips(trimmed);
  const missing: string[] = [];
  const seen = new Set<string>();
  for (const item of items) {
    if (!item.file) continue;
    const clean = item.file.trim();
    const key = clean.toLowerCase();
    if (!available.has(key) && !seen.has(key)) {
      seen.add(key);
      missing.push(clean);
    }
  }
  return missing;
}

function sortBranchTokens(tokens: string[]): string[] {
  const parsed = tokens.map((tok, origIdx) => {
    const colonIdx = tok.indexOf(':');
    const secStr = colonIdx > 0 ? tok.slice(0, colonIdx).trim() : '';
    const isTimed = /^\d+$/.test(secStr);
    return {
      tok,
      origIdx,
      isTimed,
      sec: isTimed ? Number(secStr) : Number.POSITIVE_INFINITY,
    };
  });
  parsed.sort((a, b) => {
    if (a.isTimed && b.isTimed) return a.sec !== b.sec ? a.sec - b.sec : a.origIdx - b.origIdx;
    if (a.isTimed !== b.isTimed) return a.isTimed ? -1 : 1;
    return a.origIdx - b.origIdx;
  });
  return parsed.map((p) => p.tok);
}

export function appendCallTimelineTokens(spec: string, newTokens: string[]): string {
  const cleanNew = newTokens.map((t) => t.trim()).filter(Boolean);
  if (cleanNew.length === 0) return spec;
  const { primary, fallbackHead, fallbackBody } = splitCallBranches(spec);
  const existing = primary
    ? primary.split(',').map((t) => t.trim()).filter(Boolean)
    : [];
  const merged = [...existing];
  for (const tok of cleanNew) {
    // Allow same file at different seconds; avoid exact duplicate sec+file token if already present.
    if (/^\d+:/.test(tok) && merged.includes(tok)) continue;
    merged.push(tok);
  }
  const nextPrimary = sortBranchTokens(merged).join(',');
  if (fallbackHead || fallbackBody !== null) {
    return fallbackHead
      ? `${nextPrimary} || ${fallbackHead} | ${fallbackBody ?? ''}`.trim()
      : `${nextPrimary} || ${fallbackBody ?? ''}`.trim();
  }
  return nextPrimary;
}

export function removeCallTimelineToken(spec: string, branchIdx: number, tokenIdx: number): string {
  const { primary, fallbackHead, fallbackBody } = splitCallBranches(spec);
  const pTokens = primary ? primary.split(',').map((t) => t.trim()).filter(Boolean) : [];
  const fTokens = fallbackBody ? fallbackBody.split(',').map((t) => t.trim()).filter(Boolean) : [];

  if (branchIdx === 0) {
    const nextP = pTokens.filter((_, idx) => idx !== tokenIdx).join(',');
    if (fallbackHead || fallbackBody !== null) {
      return fallbackHead
        ? `${nextP} || ${fallbackHead} | ${fTokens.join(',')}`.trim()
        : `${nextP} || ${fTokens.join(',')}`.trim();
    }
    return nextP;
  }
  if (branchIdx === 1 && tokenIdx === -1) {
    return pTokens.join(',');
  }
  const nextF = fTokens.filter((_, idx) => idx !== tokenIdx).join(',');
  if (!nextF) return pTokens.join(',');
  return fallbackHead
    ? `${pTokens.join(',')} || ${fallbackHead} | ${nextF}`.trim()
    : `${pTokens.join(',')} || ${nextF}`.trim();
}

export function formatStepShortLabel(step: ScenarioStepDto): string {
  const note = step.note?.trim();
  if (note) return note;
  const p1 = step.param1?.trim() || '';
  if (step.stepType === 'Пауза (с)') return `Пауза ${p1 || '2'}с`;
  if (step.stepType === 'Контакт') return `Контакт: ${p1 || '—'}`;
  if (step.stepType === 'Звонок+WAV/DTMF') return `Звонок ${p1 || '—'}`;
  if (step.stepType === 'Отпр. SMS') return `SMS ${p1 || '—'}`;
  if (step.stepType === 'Баланс') {
    const p2 = step.param2?.trim();
    return p2 ? `Баланс ${p1 || '*100#'} (≤${p2}с)` : `Баланс ${p1 || '*100#'}`;
  }
  return p1 ? `${step.stepType} ${p1}` : step.stepType;
}

export function normalizeStepFieldsOnTypeChange(
  _prevType: string,
  nextType: string,
  curP1: string,
  curP2: string,
  curP3: string,
): { stepType: string; p1: string; p2: string; p3: string } {
  const p1 = curP1.trim();
  const p2 = curP2.trim();
  const p3 = curP3.trim();
  const isStorageTag = /^(SQLite|SIM)$/i.test(p3);
  const isDcsTag = /^DCS\s*(15|72)$/i.test(p2);

  switch (nextType) {
    case 'Номер USSD':
    case 'Произв. USSD':
      return {
        stepType: nextType,
        p1: p1 || (nextType === 'Номер USSD' ? '*111*0887#' : '*100#'),
        p2: isDcsTag ? p2.toUpperCase() : 'DCS 15',
        p3: '',
      };
    case 'Баланс':
      return {
        stepType: nextType,
        p1: p1 || '*100#',
        p2: /^\d+$/.test(p2) ? p2 : '20',
        p3: isStorageTag ? '' : p3,
      };
    case 'Отпр. SMS':
      return {
        stepType: nextType,
        p1,
        p2: isDcsTag ? '' : p2,
        p3: isStorageTag ? '' : p3,
      };
    case 'Пауза (с)':
      return {
        stepType: nextType,
        p1: /^\d+$/.test(p1) ? p1 : '3',
        p2: '',
        p3: '',
      };
    case 'Звонок+WAV/DTMF': {
      const cleanP3 = isStorageTag ? '' : p3;
      return {
        stepType: nextType,
        p1,
        p2: /^\d+$/.test(p2) ? p2 : '60',
        p3: cleanP3,
      };
    }
    case 'DTMF':
      return {
        stepType: nextType,
        p1: /^[0-9*#]+$/.test(p1) ? p1 : '',
        p2: '',
        p3: '',
      };
    case 'Контакт':
      return {
        stepType: nextType,
        p1,
        p2: isDcsTag ? '' : p2,
        p3: isStorageTag ? (p3.toUpperCase() === 'SIM' ? 'SIM' : 'SQLite') : 'SQLite',
      };
    default:
      return { stepType: nextType, p1, p2, p3: isStorageTag ? '' : p3 };
  }
}

export function summarizeCallTimeline(spec: string): string {
  const trimmed = spec.trim();
  if (!trimmed) return '';
  const { items } = parseCallTimelineChips(trimmed);
  if (items.length === 0) return trimmed;
  if (items.length <= 2) {
    return items.map((it) => it.raw || it.label).join(', ');
  }
  const wavItems = items.filter((it) => it.kind === 'timedWav' || it.kind === 'vadWav');
  const uniqueFiles = Array.from(
    new Set(wavItems.map((it) => it.file?.trim()).filter((f): f is string => Boolean(f))),
  );
  const timedSecs = items
    .map((it) => it.sec)
    .filter((s): s is number => typeof s === 'number');
  if (wavItems.length === items.length && uniqueFiles.length === 1 && timedSecs.length > 0) {
    const minS = Math.min(...timedSecs);
    const maxS = Math.max(...timedSecs);
    const rangeStr = minS === maxS ? `${minS}с` : `${minS}–${maxS}с`;
    return `${items.length}× WAV (${rangeStr}): ${uniqueFiles[0]}`;
  }
  const head = items
    .slice(0, 2)
    .map((it) => it.raw || it.label)
    .join(', ');
  return `${items.length} шагов аудио: ${head} (+${items.length - 2})`;
}

function buildStepParamsParts(
  step: ScenarioStepDto,
  showP2: boolean,
  showP3: boolean,
  compactTimeline: boolean,
): string {
  const p1 = step.param1?.trim() ?? '';
  let p2 = showP2 ? (step.param2?.trim() ?? '') : '';
  let p3 = showP3 ? (step.param3?.trim() ?? '') : '';

  if (step.stepType === 'Пауза (с)' || step.stepType === 'DTMF') {
    p2 = '';
    p3 = '';
  } else if (step.stepType === 'Номер USSD' || step.stepType === 'Произв. USSD') {
    p3 = '';
  } else if (step.stepType === 'Звонок+WAV/DTMF') {
    if (p2 && /^\d+$/.test(p2)) p2 = `${p2}с`;
    if (/^(SQLite|SIM)$/i.test(p3)) {
      p3 = '';
    } else if (p3) {
      p3 = compactTimeline
        ? summarizeCallTimeline(p3)
        : p3.replace(/,\s*/g, ', ');
    }
  } else if (step.stepType === 'Баланс') {
    if (p2 && /^\d+$/.test(p2)) p2 = `SMS ≤${p2}с`;
    if (/^(SQLite|SIM)$/i.test(p3)) p3 = '';
  }

  return [p1, p2, p3].filter(Boolean).join(' · ') || '—';
}

export function formatStepParamsSummary(
  step: ScenarioStepDto,
  showP2: boolean,
  showP3: boolean,
): string {
  return buildStepParamsParts(step, showP2, showP3, true);
}

export function formatStepParamsFull(
  step: ScenarioStepDto,
  showP2: boolean,
  showP3: boolean,
): string {
  return buildStepParamsParts(step, showP2, showP3, false);
}

export function formatStepHint(scenarioName: string, step: ScenarioStepDto): string {
  const params = [step.param1, step.param2, step.param3].filter(Boolean).join(' · ');
  return `${scenarioName} → ${step.stepType}${params ? `: ${params}` : ''}`;
}

function csvCell(raw: string): string {
  const s = String(raw ?? '');
  if (s.includes(';') || s.includes('"') || s.includes('\n') || s.includes('\r')) {
    return `"${s.replace(/"/g, '""')}"`;
  }
  return s;
}

export function exportStepsToCsv(steps: ScenarioStepDto[]): string {
  const header = ['Тип', 'Вкл', 'Параметр1', 'Параметр2', 'Параметр3', 'Заметка'].join(';');
  const lines = steps.map((s) =>
    [
      csvCell(s.stepType),
      s.enabled === false ? '0' : '1',
      csvCell(s.param1),
      csvCell(s.param2),
      csvCell(s.param3),
      csvCell(s.note ?? ''),
    ].join(';'),
  );
  return `\uFEFF${[header, ...lines].join('\r\n')}`;
}

function splitCsvLine(line: string, sep: string): string[] {
  const out: string[] = [];
  let cur = '';
  let inQuotes = false;
  for (let i = 0; i < line.length; i += 1) {
    const ch = line[i];
    if (ch === '"') {
      if (inQuotes && line[i + 1] === '"') {
        cur += '"';
        i += 1;
      } else {
        inQuotes = !inQuotes;
      }
    } else if (ch === sep && !inQuotes) {
      out.push(cur.trim());
      cur = '';
    } else {
      cur += ch;
    }
  }
  out.push(cur.trim());
  return out;
}

function normalizeImportedStepType(raw: string): string {
  const low = raw.trim().toLowerCase();
  if (low.includes('номер')) return 'Номер USSD';
  if (low.includes('баланс')) return 'Баланс';
  if (low.includes('ussd')) return 'Произв. USSD';
  if (low.includes('sms') || low.includes('смс')) return 'Отпр. SMS';
  if (low.includes('пауз') || low.includes('pause')) return 'Пауза (с)';
  if (low.includes('звон') || low.includes('call')) return 'Звонок+WAV/DTMF';
  if (low.includes('контакт') || low.includes('contact')) return 'Контакт';
  if (low.includes('dtmf')) return 'DTMF';
  return SCENARIO_STEP_TYPES.includes(raw as (typeof SCENARIO_STEP_TYPES)[number])
    ? raw
    : 'Произв. USSD';
}

export function parseStepsFromCsv(text: string): ScenarioStepDto[] {
  const clean = text.replace(/^\uFEFF/, '');
  const lines = clean
    .split(/\r?\n/)
    .map((l) => l.trim())
    .filter(Boolean);
  if (lines.length === 0) return [];

  const first = lines[0];
  const sep = first.split(';').length >= first.split(',').length ? ';' : ',';
  const headCols = splitCsvLine(first, sep).map((c) => c.toLowerCase());
  const isHeader =
    headCols.some((c) => c.includes('тип') || c.includes('type') || c.includes('параметр') || c.includes('target') || c.includes('номер') || c.includes('код'));

  const startIdx = isHeader ? 1 : 0;
  const ts = Date.now();
  const result: ScenarioStepDto[] = [];

  for (let i = startIdx; i < lines.length; i += 1) {
    const cols = splitCsvLine(lines[i], sep);
    if (cols.length === 0) continue;

    // Detect legacy TaskPresets CSV format: [checked, target, paramA, paramB, delaySec, note]
    const looksLegacy =
      isHeader && headCols.some((c) => c.includes('пауза') || c.includes('примечание'));
    if (looksLegacy && cols.length >= 2) {
      const hasCheck = cols[0] === '0' || cols[0] === '1' || cols[0].toLowerCase() === 'true' || cols[0].toLowerCase() === 'false';
      const offset = hasCheck ? 1 : 0;
      const enabled = hasCheck ? cols[0] !== '0' && cols[0].toLowerCase() !== 'false' : true;
      const target = cols[offset] ?? '';
      const pA = cols[offset + 1] ?? '';
      const pB = cols[offset + 2] ?? '';
      const note = cols[offset + 4] ?? cols[offset + 3] ?? '';
      if (!target) continue;
      const guessType = target.startsWith('*') && target.endsWith('#')
        ? 'Произв. USSD'
        : pB.toUpperCase().includes('SIM') || pB.toUpperCase().includes('SQLITE')
          ? 'Контакт'
          : pA && Number.isFinite(Number(pA)) && !pA.startsWith('+')
            ? 'Звонок+WAV/DTMF'
            : 'Отпр. SMS';
      result.push({
        id: `st_${ts}_${i}`,
        stepType: guessType,
        param1: target,
        param2: pA,
        param3: pB,
        enabled,
        note,
      });
      continue;
    }

    if (cols.length >= 2) {
      const stepType = normalizeImportedStepType(cols[0]);
      const enabled = cols[1] !== '0' && cols[1].toLowerCase() !== 'false';
      const param1 = cols[2] ?? '';
      const param2 = cols[3] ?? '';
      const param3 = cols[4] ?? '';
      const note = cols[5] ?? '';
      result.push({
        id: `st_${ts}_${i}`,
        stepType,
        param1: param1 || (stepType === 'Пауза (с)' ? '2' : ''),
        param2,
        param3,
        enabled,
        note,
      });
    }
  }
  return result;
}

export function migrateLegacyTaskPresetsToScenarios(
  raw: TaskPresetsStore | null | undefined,
  existingIds: Set<string>,
): ScenarioItemDto[] {
  if (!raw || !Array.isArray(raw.profiles)) return [];
  const added: ScenarioItemDto[] = [];

  for (const profile of raw.profiles) {
    if (!profile || !Array.isArray(profile.rows) || profile.rows.length === 0) continue;
    const scId = `sc_migr_${profile.id}`;
    if (existingIds.has(scId)) continue;

    const steps: ScenarioStepDto[] = [];
    for (const row of profile.rows) {
      const target = (row.target ?? '').trim();
      if (!target) continue;
      const enabled = row.checked !== false;
      const note = row.note ?? '';
      if (profile.kind === 'calls') {
        steps.push({
          id: row.id,
          stepType: 'Звонок+WAV/DTMF',
          param1: target,
          param2: String(Math.max(1, Math.min(1800, Number(row.paramA) || 15))),
          param3: row.paramB ?? '',
          enabled,
          note,
        });
      } else if (profile.kind === 'ussd') {
        steps.push({
          id: row.id,
          stepType: 'Произв. USSD',
          param1: target,
          param2: (row.paramA ?? '').includes('72') ? 'DCS 72' : 'DCS 15',
          param3: '',
          enabled,
          note,
        });
      } else if (profile.kind === 'sms') {
        steps.push({
          id: row.id,
          stepType: 'Отпр. SMS',
          param1: target,
          param2: row.paramA ?? '',
          param3: '',
          enabled,
          note,
        });
      } else if (profile.kind === 'contacts') {
        steps.push({
          id: row.id,
          stepType: 'Контакт',
          param1: target,
          param2: row.paramA ?? '',
          param3: (row.paramB ?? '').toUpperCase().includes('SIM') ? 'SIM' : 'SQLite',
          enabled,
          note,
        });
      }
      if ((row.delaySec ?? 0) > 0) {
        steps.push({
          id: `${row.id}_pause`,
          stepType: 'Пауза (с)',
          param1: String(Math.min(600, Math.round(row.delaySec))),
          param2: '',
          param3: '',
          enabled,
          note: 'Пауза после шага',
        });
      }
    }

    if (steps.length > 0) {
      added.push({
        id: scId,
        name: `Пресет: ${profile.name}`,
        opFilter: '',
        autoStart: false,
        continueOnErr: true,
        steps,
      });
    }
  }
  return added;
}
