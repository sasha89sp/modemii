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
}

export const DEFAULT_STEP_COLUMNS: StepColumnPrefs = {
  note: true,
  command: true,
  status: true,
  param2: true,
  param3: true,
  result: true,
};

export function formatTalkDuration(totalSec: number): string {
  const s = Math.max(0, Math.floor(totalSec || 0));
  const m = Math.floor(s / 60);
  const rem = s % 60;
  return `${m}:${String(rem).padStart(2, '0')}`;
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
