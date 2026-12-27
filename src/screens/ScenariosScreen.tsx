import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { ScenarioQuickPickers } from '../components/ScenarioQuickPickers';
import { ScenarioStepToolbar } from '../components/ScenarioStepToolbar';
import { ScenarioTabStrip } from '../components/ScenarioTabStrip';
import { ScenarioVadBar } from '../components/ScenarioVadBar';
import { WavRecorderPanel } from '../components/WavRecorderPanel';
import type {
  ContactDto,
  ExcelColumnDto,
  ScenarioItemDto,
  ScenarioProgressEventDto,
  ScenarioRunDto,
  ScenarioStepDto,
  UssdPresetDto,
  WavFileDto,
} from '../types/models';
import {
  DEFAULT_STEP_COLUMNS,
  exportStepsToCsv,
  parseStepsFromCsv,
  SCENARIO_STEP_HINTS,
  SCENARIO_STEP_TYPES,
  type StepColumnPrefs,
  type StepRunState,
  type StepStatus,
} from '../utils/scenarioHelpers';
import { buildScenarioTemplateSteps } from '../utils/scenarioTemplates';

interface ScenariosScreenProps {
  scenarios: ScenarioItemDto[];
  activeScenarioIdx: number;
  name: string;
  opFilter: string;
  autoStart: boolean;
  continueOnErr: boolean;
  steps: ScenarioStepDto[];
  running: boolean;
  progress: ScenarioProgressEventDto | null;
  excelPreset: string;
  excelPresets: string[];
  excelCols: ExcelColumnDto[];
  excelPresetCols?: Record<string, ExcelColumnDto[]>;
  runs: ScenarioRunDto[];
  wavFiles?: WavFileDto[];
  ussdPresets?: UssdPresetDto[];
  contacts?: ContactDto[];
  topBarPresetIds?: string[];
  busyStepId?: string | null;
  vadRmsThreshold?: number;
  vadMaxWaitSec?: number;
  muteMicInScenario?: boolean;
  stepRunStates?: Record<string, StepRunState>;
  onSaveVadSettings?: (next: {
    vadRmsThreshold: number;
    vadMaxWaitSec: number;
    muteMicInScenario: boolean;
  }) => void;
  onWavRecordStart?: (name: string) => Promise<void>;
  onWavRecordStop?: () => Promise<WavFileDto | null>;
  onImportWav?: (file: File) => Promise<void>;
  onRefreshWav?: () => Promise<void>;
  onPlayWav?: (name: string, volume?: number) => Promise<void>;
  onDeleteWav?: (name: string) => Promise<void>;
  onToggleTopBarPreset?: (id: string) => void;
  onExecuteStep?: (step: ScenarioStepDto, scenarioName: string) => Promise<string>;
  onSelectScenario: (index: number) => void;
  onCreateScenario: (name: string) => void;
  onDuplicateScenario: (index: number) => void;
  onMoveScenario?: (fromIndex: number, toIndex: number) => void;
  onDeleteScenario: (index: number) => void;
  onSaveHeader: (name: string, opFilter: string, autoStart: boolean, continueOnErr: boolean) => void;
  onSaveSteps: (steps: ScenarioStepDto[]) => void;
  onRun: () => void;
  onStop: () => void;
  onSaveExcel: (preset: string, presets: string[], cols: ExcelColumnDto[]) => void;
  onRebuildExcel: () => void;
  onNotify: (msg: string, variant?: 'cyan' | 'emerald' | 'amber' | 'rose') => void;
}

function usePointerReorder<T>(listKey: string, items: T[], onReorder: (next: T[]) => void) {
  const [dragState, setDragState] = useState<{ from: number; over: number } | null>(null);
  const stateRef = useRef<{ from: number; over: number } | null>(null);
  const cleanupRef = useRef<(() => void) | null>(null);
  const itemsRef = useRef(items);
  const onReorderRef = useRef(onReorder);
  itemsRef.current = items;
  onReorderRef.current = onReorder;

  const findTargetIndex = useCallback(
    (clientY: number, fallback: number) => {
      const rows = Array.from(document.querySelectorAll<HTMLElement>(`tr[data-drag-list="${listKey}"]`));
      if (rows.length === 0) return fallback;
      for (let i = 0; i < rows.length; i += 1) {
        const rect = rows[i].getBoundingClientRect();
        if (clientY < rect.top + rect.height / 2) return i;
      }
      return rows.length - 1;
    },
    [listKey],
  );

  const startDrag = useCallback(
    (from: number, e: React.PointerEvent, fromHandle: boolean) => {
      if (e.pointerType === 'mouse' && e.button !== 0) return;
      if (!fromHandle) {
        const target = e.target as HTMLElement | null;
        if (target?.closest('button, input, select, textarea, a, label')) return;
      }
      cleanupRef.current?.();
      const startY = e.clientY;
      let started = fromHandle;

      const begin = () => {
        started = true;
        const init = { from, over: from };
        stateRef.current = init;
        setDragState(init);
        document.body.style.userSelect = 'none';
      };

      if (fromHandle) {
        e.preventDefault();
        begin();
      }

      const onMove = (ev: PointerEvent) => {
        if (!started) {
          if (Math.abs(ev.clientY - startY) < 6) return;
          begin();
        }
        const cur = stateRef.current;
        if (!cur) return;
        const over = findTargetIndex(ev.clientY, cur.over);
        if (over !== cur.over) {
          const next = { from: cur.from, over };
          stateRef.current = next;
          setDragState(next);
        }
      };

      const cleanup = () => {
        window.removeEventListener('pointermove', onMove);
        window.removeEventListener('pointerup', finish);
        window.removeEventListener('pointercancel', finish);
        document.body.style.userSelect = '';
        if (cleanupRef.current === cleanup) cleanupRef.current = null;
      };

      const finish = () => {
        cleanup();
        const cur = stateRef.current;
        stateRef.current = null;
        setDragState(null);
        if (cur && cur.from !== cur.over) {
          const copy = [...itemsRef.current];
          const [moved] = copy.splice(cur.from, 1);
          copy.splice(cur.over, 0, moved);
          onReorderRef.current(copy);
        }
      };

      cleanupRef.current = cleanup;
      window.addEventListener('pointermove', onMove);
      window.addEventListener('pointerup', finish);
      window.addEventListener('pointercancel', finish);
    },
    [findTargetIndex],
  );

  const rowClass = (idx: number) => {
    if (!dragState) return '';
    if (dragState.from === idx) return 'drag-row is-dragging';
    if (dragState.over === idx) {
      return dragState.from < dragState.over ? 'drag-row drag-over-below' : 'drag-row drag-over-above';
    }
    return 'drag-row';
  };

  return { startDrag, rowClass };
}

export function ScenariosScreen({
  scenarios,
  activeScenarioIdx,
  name,
  opFilter,
  autoStart,
  continueOnErr,
  steps,
  running,
  progress,
  excelPreset,
  excelPresets,
  excelCols,
  excelPresetCols = {},
  runs,
  wavFiles = [],
  ussdPresets = [],
  contacts = [],
  topBarPresetIds = [],
  busyStepId = null,
  vadRmsThreshold = 380,
  vadMaxWaitSec = 45,
  muteMicInScenario = true,
  stepRunStates,
  onSaveVadSettings,
  onWavRecordStart,
  onWavRecordStop,
  onImportWav,
  onRefreshWav,
  onPlayWav,
  onDeleteWav,
  onToggleTopBarPreset,
  onExecuteStep,
  onSelectScenario,
  onCreateScenario,
  onDuplicateScenario,
  onMoveScenario,
  onDeleteScenario,
  onSaveHeader,
  onSaveSteps,
  onRun,
  onStop,
  onSaveExcel,
  onRebuildExcel,
  onNotify,
}: ScenariosScreenProps) {
  const [stepType, setStepType] = useState('Произв. USSD');
  const [p1, setP1] = useState('*100#');
  const [p2, setP2] = useState('');
  const [p3, setP3] = useState('');
  const [noteInput, setNoteInput] = useState('');
  const [editingStepId, setEditingStepId] = useState<string | null>(null);
  const [stepSearch, setStepSearch] = useState('');
  const [stepCols, setStepCols] = useState<StepColumnPrefs>(DEFAULT_STEP_COLUMNS);
  const [localStepResults, setLocalStepResults] = useState<Record<string, StepRunState>>({});
  const [newScenarioName, setNewScenarioName] = useState('');
  const [newPreset, setNewPreset] = useState('');
  const [draftName, setDraftName] = useState(name);
  const [draftOp, setDraftOp] = useState(opFilter);
  const headerTimerRef = useRef<number | null>(null);
  const nameInputRef = useRef<HTMLInputElement | null>(null);
  const stepP1InputRef = useRef<HTMLInputElement | null>(null);
  const [draftTitles, setDraftTitles] = useState<Record<string, string>>({});
  const titleTimerRef = useRef<number | null>(null);
  const activeScenarioId = scenarios[activeScenarioIdx]?.id ?? 'sc_0';
  const scenPinId = `scen:${activeScenarioId}`;
  const stepResults = useMemo(
    () => ({ ...localStepResults, ...(stepRunStates ?? {}) }),
    [localStepResults, stepRunStates],
  );

  const focusRenameInput = useCallback(() => {
    window.setTimeout(() => {
      const el = nameInputRef.current;
      if (el) {
        el.scrollIntoView({ block: 'nearest', behavior: 'smooth' });
        el.focus();
        el.select();
      }
    }, 30);
  }, []);

  useEffect(() => {
    setDraftName(name);
    setDraftOp(opFilter);
  }, [activeScenarioIdx, name, opFilter]);

  useEffect(() => {
    const next: Record<string, string> = {};
    excelCols.forEach((c) => {
      next[c.key] = c.title;
    });
    setDraftTitles(next);
  }, [excelPreset, excelCols]);

  useEffect(() => {
    return () => {
      if (headerTimerRef.current !== null) window.clearTimeout(headerTimerRef.current);
      if (titleTimerRef.current !== null) window.clearTimeout(titleTimerRef.current);
    };
  }, []);

  const scheduleHeaderSave = (nextName: string, nextOp: string) => {
    if (headerTimerRef.current !== null) window.clearTimeout(headerTimerRef.current);
    headerTimerRef.current = window.setTimeout(() => {
      headerTimerRef.current = null;
      onSaveHeader(nextName, nextOp, autoStart, continueOnErr);
    }, 400);
  };

  const flushHeaderSave = (nextName = draftName, nextOp = draftOp) => {
    if (headerTimerRef.current !== null) {
      window.clearTimeout(headerTimerRef.current);
      headerTimerRef.current = null;
    }
    if (nextName !== name || nextOp !== opFilter) {
      onSaveHeader(nextName, nextOp, autoStart, continueOnErr);
    }
  };

  const scheduleExcelTitlesSave = (nextCols: ExcelColumnDto[]) => {
    if (titleTimerRef.current !== null) window.clearTimeout(titleTimerRef.current);
    titleTimerRef.current = window.setTimeout(() => {
      titleTimerRef.current = null;
      onSaveExcel(excelPreset, excelPresets, nextCols);
    }, 400);
  };

  const buildColsWithDraft = () =>
    excelCols.map((c) => ({ ...c, title: draftTitles[c.key] ?? c.title }));

  const stepDrag = usePointerReorder('scenario-steps', steps, onSaveSteps);
  const colDrag = usePointerReorder('excel-cols', excelCols, (next) =>
    onSaveExcel(excelPreset, excelPresets, next),
  );
  const hints = SCENARIO_STEP_HINTS[stepType] ?? ['Параметр 1', 'Параметр 2', 'Параметр 3'];
  const enabledCount = useMemo(() => steps.filter((s) => s.enabled !== false).length, [steps]);
  const filteredSteps = useMemo(() => {
    const q = stepSearch.trim().toLowerCase();
    return steps
      .map((step, index) => ({ step, index }))
      .filter(({ step }) => {
        if (!q) return true;
        return [step.stepType, step.param1, step.param2, step.param3, step.note ?? '']
          .join(' ')
          .toLowerCase()
          .includes(q);
      });
  }, [steps, stepSearch]);

  const resetStepForm = () => {
    setEditingStepId(null);
    setP1('*100#');
    setP2('');
    setP3('');
    setNoteInput('');
  };

  const handleSubmitStep = () => {
    const val1 =
      p1.trim() ||
      (stepType === 'Пауза (с)' ? '2' : stepType === 'Контакт' ? 'Контакт' : '*100#');
    const val3 = stepType === 'Контакт' && !p3.trim() ? 'SQLite' : p3;
    if (editingStepId) {
      const updated = steps.map((s) =>
        s.id === editingStepId
          ? { ...s, stepType, param1: val1, param2: p2, param3: val3, note: noteInput.trim() }
          : s,
      );
      onSaveSteps(updated);
      resetStepForm();
      onNotify('Шаг обновлён', 'emerald');
    } else {
      onSaveSteps([
        ...steps,
        {
          id: `st_${Date.now()}`,
          stepType,
          param1: val1,
          param2: p2,
          param3: val3,
          enabled: true,
          note: noteInput.trim(),
        },
      ]);
      setP2('');
      setP3('');
      setNoteInput('');
      onNotify('Шаг добавлен', 'emerald');
    }
  };

  const handleRunSingleStep = async (st: ScenarioStepDto) => {
    if (!onExecuteStep || busyStepId) return;
    const t0 = Date.now();
    const cmdLabel = st.param1 ? `${st.stepType}: ${st.param1}` : st.stepType;
    setLocalStepResults((prev) => ({
      ...prev,
      [st.id]: { status: 'running', command: cmdLabel, text: 'Выполняется…' },
    }));
    try {
      const res = await onExecuteStep(st, draftName || name || 'Сценарий');
      const sec = ((Date.now() - t0) / 1000).toFixed(1);
      setLocalStepResults((prev) => ({
        ...prev,
        [st.id]: { status: 'ok', command: `${cmdLabel} · ${sec}с`, text: res || 'OK' },
      }));
    } catch (err) {
      const sec = ((Date.now() - t0) / 1000).toFixed(1);
      const msg = err instanceof Error ? err.message : 'Ошибка выполнения шага';
      setLocalStepResults((prev) => ({
        ...prev,
        [st.id]: { status: 'error', command: `${cmdLabel} · ${sec}с`, text: msg },
      }));
    }
  };

  const handleAddEmptyStep = () => {
    const newId = `st_${Date.now()}`;
    const blank: ScenarioStepDto = {
      id: newId,
      stepType: 'Произв. USSD',
      param1: '',
      param2: 'DCS 15',
      param3: '',
      enabled: true,
      note: '',
    };
    onSaveSteps([...steps, blank]);
    setEditingStepId(newId);
    setStepType(blank.stepType);
    setP1('');
    setP2('DCS 15');
    setP3('');
    setNoteInput('');
    window.setTimeout(() => {
      const el = stepP1InputRef.current;
      if (el) {
        el.scrollIntoView({ block: 'nearest', behavior: 'smooth' });
        el.focus();
      }
    }, 40);
    onNotify('Добавлен пустой шаг — заполните параметры ниже', 'cyan');
  };

  const handleExportCsv = () => {
    const csv = exportStepsToCsv(steps);
    const blob = new Blob([csv], { type: 'text/csv;charset=utf-8;' });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    const safeName = (draftName || name || 'scenario').replace(/[^a-zA-Z0-9а-яА-Я_-]+/g, '_');
    a.download = `${safeName}.csv`;
    a.click();
    URL.revokeObjectURL(url);
    onNotify(`Экспортировано шагов: ${steps.length}`, 'emerald');
  };

  const handleImportCsv = (text: string) => {
    const imported = parseStepsFromCsv(text);
    if (imported.length === 0) {
      onNotify('CSV пустой или не распознан', 'amber');
      return;
    }
    onSaveSteps([...steps, ...imported]);
    onNotify(`Импортировано шагов из CSV: ${imported.length}`, 'emerald');
  };

  return (
    <>
      <div className="card">
        <div className="card-hdr">
          <div className="row wrap">
            <span className="card-title">Сценарии ({scenarios.length || 1})</span>
            <ScenarioTabStrip
              items={
                scenarios.length
                  ? scenarios
                  : [{ id: 'sc_0', name: name || 'Основной', opFilter, autoStart, continueOnErr, steps }]
              }
              activeIndex={activeScenarioIdx}
              onSelect={(idx) => {
                resetStepForm();
                onSelectScenario(idx);
              }}
              onMove={(from, to) => {
                onMoveScenario?.(from, to);
              }}
              onRenameRequest={(idx) => {
                if (idx !== activeScenarioIdx) {
                  resetStepForm();
                  onSelectScenario(idx);
                }
                focusRenameInput();
              }}
            />
          </div>
          <div className="row wrap" style={{ flex: '1 1 auto', justifyContent: 'flex-end', minWidth: 0 }}>
            <input
              className="input"
              style={{ flex: '0 1 160px', minWidth: 100, padding: '3px 7px' }}
              value={newScenarioName}
              onChange={(e) => setNewScenarioName(e.target.value)}
              placeholder="Новый сценарий..."
            />
            <button
              className="btn btn-xs"
              onClick={() => {
                onCreateScenario(newScenarioName);
                setNewScenarioName('');
                resetStepForm();
              }}
            >
              + Новый
            </button>
            <button
              type="button"
              className="btn btn-xs"
              title="Переименовать текущий сценарий"
              onClick={focusRenameInput}
            >
              ✎
            </button>
            <button className="btn btn-xs" onClick={() => onDuplicateScenario(activeScenarioIdx)}>
              Дублировать
            </button>
            <button
              className="btn btn-xs btn-danger"
              disabled={scenarios.length <= 1}
              onClick={() => {
                resetStepForm();
                onDeleteScenario(activeScenarioIdx);
              }}
            >
              Удалить
            </button>
            {onToggleTopBarPreset && (
              <button
                type="button"
                className={`btn btn-xs ${topBarPresetIds.includes(scenPinId) ? 'btn-active' : ''}`}
                title="Закрепить этот сценарий в верхнем баре быстрых кнопок"
                onClick={() => onToggleTopBarPreset(scenPinId)}
              >
                {topBarPresetIds.includes(scenPinId) ? '★ В баре' : '☆ В бар'}
              </button>
            )}
            {running ? (
              <button className="btn btn-xs btn-solid-danger" onClick={onStop}>
                ■ Стоп
              </button>
            ) : (
              <button className="btn btn-xs btn-primary" onClick={onRun} style={{ marginLeft: 'auto' }}>
                ▶ Запустить
              </button>
            )}
          </div>
        </div>

        {(running || progress) && (() => {
          const pText = progress?.text || (running ? 'Подготовка к запуску сценария...' : 'Готово');
          const isNoData = /НЕТ ДАННЫХ|не распознан|не получен|НЕ СОВПАЛ/i.test(pText);
          const isErr = /Ошибка|ERR:/i.test(pText);
          const textColor = isErr
            ? 'var(--rose)'
            : isNoData
              ? 'var(--amber-bright, var(--amber))'
              : 'var(--cyan-bright)';
          const barBg = isErr
            ? 'linear-gradient(90deg, #be123c 0%, #fb7185 100%)'
            : isNoData
              ? 'linear-gradient(90deg, #b45309 0%, #f59e0b 100%)'
              : 'linear-gradient(90deg, #0891b2 0%, #22d3ee 100%)';
          return (
            <div
              className="card-body"
              style={{ padding: '8px 12px', gap: 5, borderBottom: '1px solid var(--border-hairline)' }}
            >
              <div className="row-between wrap">
                <span className="mono" style={{ fontSize: 11.5, color: textColor }}>
                  {pText}
                </span>
                <span className="mono card-sub">{progress?.pct ?? 0}%</span>
              </div>
              <div style={{ width: '100%', height: 6, borderRadius: 99, background: 'var(--bg-well)', overflow: 'hidden' }}>
                <div
                  style={{
                    width: `${Math.max(0, Math.min(100, progress?.pct ?? (running ? 5 : 100)))}%`,
                    height: '100%',
                    background: barBg,
                    transition: 'width 0.16s ease',
                  }}
                />
              </div>
            </div>
          );
        })()}

        <div className="card-body flush">
          <table className="prop-table">
            <tbody>
              <tr>
                <td className="p-label">Название сценария</td>
                <td className="p-ctrl">
                  <div className="ctrl-box">
                    <input
                      ref={nameInputRef}
                      className="input"
                      value={draftName}
                      onChange={(e) => {
                        const v = e.target.value;
                        setDraftName(v);
                        scheduleHeaderSave(v, draftOp);
                      }}
                      onBlur={() => flushHeaderSave()}
                    />
                  </div>
                </td>
              </tr>
              <tr>
                <td className="p-label">Оператор автозапуска</td>
                <td className="p-ctrl">
                  <div className="ctrl-box">
                    <input
                      className="input"
                      value={draftOp}
                      onChange={(e) => {
                        const v = e.target.value;
                        setDraftOp(v);
                        scheduleHeaderSave(draftName, v);
                      }}
                      onBlur={() => flushHeaderSave()}
                      placeholder="МТС / пусто = любой"
                    />
                  </div>
                </td>
              </tr>
              <tr>
                <td className="p-label">
                  Автозапуск при регистрации SIM
                  <span className="p-hint">1 раз за сессию IMEI+IMSI</span>
                </td>
                <td className="p-ctrl">
                  <button
                    className={`switch ${autoStart ? 'on' : ''}`}
                    onClick={() => onSaveHeader(draftName, draftOp, !autoStart, continueOnErr)}
                    aria-label="Автозапуск при регистрации SIM"
                  />
                </td>
              </tr>
              <tr>
                <td className="p-label">Продолжать при ошибке шага</td>
                <td className="p-ctrl">
                  <button
                    className={`switch ${continueOnErr ? 'on' : ''}`}
                    onClick={() => onSaveHeader(draftName, draftOp, autoStart, !continueOnErr)}
                    aria-label="Продолжать при ошибке шага"
                  />
                </td>
              </tr>
              <tr>
                <td className="p-label">Файл экспорта Excel</td>
                <td className="p-ctrl mono" style={{ color: 'var(--cyan-bright)' }}>
                  UserData/Excel/scenario_results.xlsx
                </td>
              </tr>
            </tbody>
          </table>
        </div>
      </div>

      <div className="card">
        <div className="card-hdr">
          <span className="card-title">Шаги и задачи ({enabledCount}/{steps.length} вкл. · {SCENARIO_STEP_TYPES.length} типов)</span>
          <span className="card-sub">Перетащите строку за ⋮⋮ для смены порядка</span>
        </div>
        <ScenarioStepToolbar
          totalSteps={steps.length}
          enabledSteps={enabledCount}
          search={stepSearch}
          onSearchChange={setStepSearch}
          columns={stepCols}
          onToggleColumn={(k) => setStepCols((prev) => ({ ...prev, [k]: !prev[k] }))}
          onToggleAllEnabled={(val) => onSaveSteps(steps.map((s) => ({ ...s, enabled: val })))}
          onAddEmptyStep={handleAddEmptyStep}
          onSelectTemplate={(tplId) => {
            const tpl = buildScenarioTemplateSteps(tplId);
            if (!tpl) return;
            onSaveSteps([...steps, ...tpl.steps]);
            onNotify(`Добавлен шаблон «${tpl.label}» (${tpl.steps.length} шаг.)`, 'emerald');
          }}
          onImportCsv={handleImportCsv}
          onExportCsv={handleExportCsv}
        />
        <div className="table-wrap">
          <table className="data-table resp-table">
            <thead>
              <tr>
                <th style={{ width: 28 }} />
                <th style={{ width: 34 }}>Вкл</th>
                <th style={{ width: 32 }}>#</th>
                <th style={{ width: 132 }}>Тип</th>
                <th>Параметры</th>
                {stepCols.note && <th style={{ width: 120 }}>Заметка</th>}
                {stepCols.command && <th style={{ width: 168 }}>Команда / ход</th>}
                {stepCols.status && <th style={{ width: 126 }}>Статус</th>}
                {stepCols.result && <th style={{ width: 170 }}>Результат</th>}
                <th className="act" style={{ width: 142 }}>Управление</th>
              </tr>
            </thead>
            <tbody>
              {filteredSteps.length ? (
                filteredSteps.map(({ step: st, index: i }) => {
                  const isEnabled = st.enabled !== false;
                  const stepPinId = `step:${activeScenarioId}:${st.id}`;
                  const isPinned = topBarPresetIds.includes(stepPinId);
                  const sr = stepResults[st.id];
                  const shownParams = [
                    st.param1,
                    stepCols.param2 ? st.param2 : '',
                    stepCols.param3 ? st.param3 : '',
                  ]
                    .filter(Boolean)
                    .join(' · ');
                  const statusMeta: Record<StepStatus, { label: string; cls: string }> = {
                    idle: { label: '—', cls: '' },
                    running: { label: 'Выполняется…', cls: 'pill-cyan' },
                    ok: { label: 'Выполнено', cls: 'pill-emerald' },
                    warn: { label: 'Внимание', cls: 'pill-amber' },
                    error: { label: 'Не выполнено', cls: 'pill-rose' },
                    skipped: { label: 'Пропущено', cls: 'pill-muted' },
                  };
                  const stMeta = sr ? statusMeta[sr.status] : statusMeta.idle;
                  return (
                    <tr
                      key={st.id}
                      data-drag-list="scenario-steps"
                      style={{ opacity: isEnabled ? 1 : 0.55 }}
                      className={`${stepDrag.rowClass(i)} ${editingStepId === st.id ? 'row-active' : ''}`}
                      onPointerDown={(e) => stepDrag.startDrag(i, e, false)}
                    >
                      <td className="drag-handle-cell resp-check-cell">
                        <span
                          className="drag-handle"
                          title="Перетащите, чтобы изменить порядок"
                          onPointerDown={(e) => {
                            e.stopPropagation();
                            stepDrag.startDrag(i, e, true);
                          }}
                        >
                          ⋮⋮
                        </span>
                      </td>
                      <td className="resp-check-cell">
                        <input
                          type="checkbox"
                          checked={isEnabled}
                          onChange={() =>
                            onSaveSteps(
                              steps.map((x) => (x.id === st.id ? { ...x, enabled: !isEnabled } : x)),
                            )
                          }
                          title="Включать шаг в запуск сценария"
                          style={{ accentColor: 'var(--cyan)' }}
                        />
                      </td>
                      <td className="mono card-sub resp-check-cell">{i + 1}</td>
                      <td className="resp-title-cell">
                        <span className="pill pill-cyan">{st.stepType}</span>
                      </td>
                      <td data-label="Параметры" className="mono resp-stack" style={{ overflowWrap: 'anywhere' }}>
                        {shownParams || '—'}
                      </td>
                      {stepCols.note && (
                        <td data-label="Заметка" className="resp-stack" style={{ color: 'var(--text-secondary)', overflowWrap: 'anywhere' }}>
                          {st.note?.trim() || '—'}
                        </td>
                      )}
                      {stepCols.command && (
                        <td data-label="Команда / ход" className="mono resp-stack" style={{ fontSize: 11.2, color: 'var(--text-secondary)', overflowWrap: 'anywhere' }}>
                          {sr?.command || '—'}
                        </td>
                      )}
                      {stepCols.status && (
                        <td data-label="Статус" className="resp-stack" style={{ fontSize: 11.2 }}>
                          {sr ? (
                            <span className={`pill ${stMeta.cls}`}>{stMeta.label}</span>
                          ) : (
                            <span className="card-sub">—</span>
                          )}
                        </td>
                      )}
                      {stepCols.result && (
                        <td data-label="Результат" className="resp-stack" style={{ fontSize: 11.2, overflowWrap: 'anywhere' }}>
                          {sr?.text || <span className="card-sub">—</span>}
                        </td>
                      )}
                      <td className="act">
                        <div className="row-actions-inline">
                          {onExecuteStep && (
                            <button
                              type="button"
                              className="btn btn-xs btn-primary"
                              disabled={Boolean(busyStepId) || running}
                              title="Выполнить только этот шаг"
                              onClick={() => void handleRunSingleStep(st)}
                            >
                              {busyStepId === stepPinId || sr?.status === 'running' ? '…' : '▶'}
                            </button>
                          )}
                          {onToggleTopBarPreset && (
                            <button
                              type="button"
                              className={`btn btn-xs ${isPinned ? 'btn-active' : ''}`}
                              title="Закрепить этот шаг в верхнем баре"
                              onClick={() => onToggleTopBarPreset(stepPinId)}
                            >
                              {isPinned ? '★' : '☆'}
                            </button>
                          )}
                          <button
                            type="button"
                            className="btn btn-xs"
                            onClick={() => {
                              setEditingStepId(st.id);
                              setStepType(st.stepType);
                              setP1(st.param1);
                              setP2(st.param2);
                              setP3(st.param3);
                              setNoteInput(st.note ?? '');
                            }}
                          >
                            Ред.
                          </button>
                          <button
                            type="button"
                            className="btn btn-xs btn-solid-danger"
                            onClick={() => {
                              if (editingStepId === st.id) resetStepForm();
                              onSaveSteps(steps.filter((x) => x.id !== st.id));
                            }}
                          >
                            ×
                          </button>
                        </div>
                      </td>
                    </tr>
                  );
                })
              ) : (
                <tr>
                  <td
                    colSpan={
                      6 +
                      (stepCols.note ? 1 : 0) +
                      (stepCols.command ? 1 : 0) +
                      (stepCols.status ? 1 : 0) +
                      (stepCols.result ? 1 : 0)
                    }
                    className="table-empty-cell"
                  >
                    {stepSearch.trim()
                      ? 'По фильтру ничего не найдено'
                      : 'В сценарии пока нет шагов — нажмите «+ Пустой шаг», выберите шаблон выше или импортируйте CSV'}
                  </td>
                </tr>
              )}
            </tbody>
          </table>
        </div>
        <div className="card-body" style={{ borderTop: '1px solid var(--border-card)', gap: 8 }}>
          <div className="seg-group seg-wrap">
            {SCENARIO_STEP_TYPES.map((t) => (
              <button key={t} className={`seg-btn ${stepType === t ? 'active' : ''}`} onClick={() => setStepType(t)}>
                {t}
              </button>
            ))}
          </div>
          <div className="argus-grid grid-4" style={{ gap: 8 }}>
            <input ref={stepP1InputRef} className="input mono" value={p1} onChange={(e) => setP1(e.target.value)} placeholder={hints[0]} />
            <input
              className="input"
              value={p2}
              onChange={(e) => setP2(e.target.value)}
              placeholder={hints[1]}
              disabled={hints[1] === '—'}
            />
            <input
              className="input"
              value={p3}
              onChange={(e) => setP3(e.target.value)}
              placeholder={hints[2]}
              disabled={hints[2] === '—'}
            />
            <input
              className="input"
              value={noteInput}
              onChange={(e) => setNoteInput(e.target.value)}
              placeholder="Заметка / подпись в баре (опц.)"
            />
          </div>
          <div className="row wrap" style={{ gap: 6 }}>
            <button className="btn btn-primary" onClick={handleSubmitStep}>
              {editingStepId ? 'Сохранить шаг' : '+ Добавить шаг'}
            </button>
            {editingStepId && (
              <button className="btn" onClick={resetStepForm}>Отм.</button>
            )}
            <ScenarioQuickPickers
              stepType={stepType}
              ussdPresets={ussdPresets}
              contacts={contacts}
              onPickUssd={(preset) => {
                setP1(preset.code);
                if (stepType === 'Баланс') {
                  if (!p2.trim()) setP2('20');
                } else {
                  setP2(preset.dcs || 'DCS 15');
                }
                if (!noteInput.trim() && preset.title) {
                  setNoteInput(preset.title);
                }
              }}
              onPickContact={(contact) => {
                if (stepType === 'Контакт') {
                  setP1(contact.name);
                  setP2(contact.phone);
                  setP3(contact.source === 'SIM' ? 'SIM' : 'SQLite');
                } else {
                  setP1(contact.phone);
                  if (!noteInput.trim() && contact.name) {
                    setNoteInput(contact.name);
                  }
                }
              }}
            />
            {stepType === 'Контакт' && (
              <>
                <span className="card-sub">Хранилище:</span>
                <button type="button" className={`btn btn-xs ${p3.toUpperCase() === 'SQLITE' || !p3 ? 'btn-active' : ''}`} onClick={() => setP3('SQLite')}>
                  SQLite
                </button>
                <button type="button" className={`btn btn-xs ${p3.toUpperCase() === 'SIM' ? 'btn-active' : ''}`} onClick={() => setP3('SIM')}>
                  SIM
                </button>
              </>
            )}
          </div>
          {stepType === 'Звонок+WAV/DTMF' && (
            <div style={{ display: 'flex', flexDirection: 'column', gap: 6, fontSize: 11, minWidth: 0 }}>
              <div className="row wrap" style={{ gap: 6 }}>
                <span className="card-sub">Шаблоны 0890:</span>
                <button
                  type="button"
                  className="btn btn-xs"
                  onClick={() => {
                    setP1('0890');
                    setP2('90');
                    setP3('vad:da.wav');
                  }}
                >
                  1 шаг (по тишине)
                </button>
                <button
                  type="button"
                  className="btn btn-xs"
                  onClick={() => {
                    setP1('0890');
                    setP2('120');
                    setP3('vad:mob.wav,vad:da.wav');
                  }}
                >
                  2 шага (по тишине)
                </button>
                <button
                  type="button"
                  className="btn btn-xs"
                  onClick={() => {
                    setP1('0890');
                    setP2('120');
                    setP3('vad:da.wav || sms:35 | vad:mob.wav,vad:da.wav');
                  }}
                >
                  Авто: ветка 1 → SMS → ветка 2
                </button>
              </div>
              <WavRecorderPanel
                wavFiles={wavFiles}
                onRecordStart={onWavRecordStart}
                onRecordStop={onWavRecordStop}
                onImportWav={onImportWav}
                onRefreshWav={onRefreshWav}
                onPlayWav={onPlayWav}
                onDeleteWav={onDeleteWav}
                onAppendWav={(tok) => setP3((prev) => (prev.trim() ? `${prev.trim()},${tok}` : tok))}
                onNotify={onNotify}
              />
              <span className="card-sub">
                Формат: <span className="mono">12:mob.wav,28:da.wav</span> (по сек) · <span className="mono">vad:файл.wav</span> (после паузы бота) · <span className="mono">vad:1500:60:файл.wav</span> (пауза мс : макс. ожидание с) · <span className="mono">|| sms:35 | ...</span> (автоповтор если нет SMS с фильтром отказов). Лимит: 1800 с, контроль ответа и отбоя включён.
              </span>
              {onSaveVadSettings && (
                <div style={{ minWidth: 0 }}>
                  <ScenarioVadBar
                    vadRmsThreshold={vadRmsThreshold}
                    vadMaxWaitSec={vadMaxWaitSec}
                    muteMicInScenario={muteMicInScenario}
                    onSave={onSaveVadSettings}
                  />
                </div>
              )}
            </div>
          )}
        </div>
      </div>

      <div className="card">
        <div className="card-hdr">
          <span className="card-title">Конструктор колонок Excel (пресеты, перетаскивание, заголовки)</span>
          <div className="row wrap">
            <div className="seg-group seg-wrap">
              {excelPresets.map((p) => (
                <button
                  key={p}
                  className={`seg-btn ${excelPreset === p ? 'active' : ''}`}
                  onClick={() => onSaveExcel(p, excelPresets, excelPresetCols[p] ?? excelCols)}
                >
                  {p}
                </button>
              ))}
            </div>
            <input
              className="input"
              style={{ flex: '1 1 120px', minWidth: 0, padding: '3px 7px' }}
              value={newPreset}
              onChange={(e) => setNewPreset(e.target.value)}
              placeholder="Новый пресет..."
            />
            <button
              className="btn btn-xs"
              onClick={() => {
                const v = newPreset.trim();
                if (!v || excelPresets.includes(v)) return;
                onSaveExcel(v, [...excelPresets, v], excelCols);
                setNewPreset('');
              }}
            >
              + Пресет
            </button>
            <button
              className="btn btn-xs btn-danger"
              disabled={excelPresets.length <= 1}
              onClick={() => {
                if (excelPresets.length <= 1) return;
                const next = excelPresets.filter((x) => x !== excelPreset);
                onSaveExcel(next[0], next, excelPresetCols[next[0]] ?? excelCols);
              }}
            >
              - Пресет
            </button>
            <button className="btn btn-xs btn-primary" onClick={onRebuildExcel}>
              Пересобрать Excel
            </button>
          </div>
        </div>
        <div className="table-wrap">
          <table className="data-table resp-table">
            <thead>
              <tr>
                <th style={{ width: 32 }} />
                <th style={{ width: 52 }}>Вкл</th>
                <th style={{ width: 150 }}>Поле БД</th>
                <th>Заголовок колонки Excel</th>
                <th style={{ width: 64, textAlign: 'center' }}>Сохр.</th>
              </tr>
            </thead>
            <tbody>
              {excelCols.map((c, i) => (
                <tr
                  key={c.key}
                  data-drag-list="excel-cols"
                  className={colDrag.rowClass(i)}
                  onPointerDown={(e) => colDrag.startDrag(i, e, false)}
                >
                  <td className="drag-handle-cell resp-check-cell">
                    <span
                      className="drag-handle"
                      title="Перетащите, чтобы изменить порядок"
                      onPointerDown={(e) => {
                        e.stopPropagation();
                        colDrag.startDrag(i, e, true);
                      }}
                    >
                      ⋮⋮
                    </span>
                  </td>
                  <td className="resp-check-cell">
                    <input
                      type="checkbox"
                      checked={c.enabled}
                      onChange={() => {
                        const copy = excelCols.map((x, idx) => (idx === i ? { ...x, enabled: !x.enabled } : x));
                        onSaveExcel(excelPreset, excelPresets, copy);
                      }}
                      style={{ accentColor: 'var(--cyan)' }}
                    />
                  </td>
                  <td className="mono resp-title-cell" style={{ color: 'var(--cyan-bright)' }}>{c.key}</td>
                  <td data-label="Заголовок Excel" className="resp-stack">
                    <input
                      className="input"
                      style={{ width: '100%' }}
                      value={draftTitles[c.key] ?? c.title}
                      onChange={(e) => {
                        const v = e.target.value;
                        setDraftTitles((prev) => ({ ...prev, [c.key]: v }));
                        const copy = excelCols.map((x, idx) =>
                          idx === i ? { ...x, title: v } : { ...x, title: draftTitles[x.key] ?? x.title },
                        );
                        scheduleExcelTitlesSave(copy);
                      }}
                      onBlur={() => {
                        if (titleTimerRef.current !== null) {
                          window.clearTimeout(titleTimerRef.current);
                          titleTimerRef.current = null;
                        }
                        onSaveExcel(excelPreset, excelPresets, buildColsWithDraft());
                      }}
                    />
                  </td>
                  <td className="act" style={{ textAlign: 'center' }}>
                    <button
                      className="btn btn-xs"
                      onClick={() => {
                        if (titleTimerRef.current !== null) {
                          window.clearTimeout(titleTimerRef.current);
                          titleTimerRef.current = null;
                        }
                        onSaveExcel(excelPreset, excelPresets, buildColsWithDraft());
                        onNotify(`Заголовок ${c.key} сохранён`, 'emerald');
                      }}
                    >
                      Ок
                    </button>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </div>

      <div className="card">
        <div className="card-hdr">
          <span className="card-title">История прогонов и сверка баланса (SQLite → Excel)</span>
        </div>
        <div className="table-wrap">
          <table className="data-table mono resp-table">
            <thead>
              <tr>
                <th>Дата / время</th>
                <th>Модем (Источник)</th>
                <th>Номер</th>
                <th>Сверка баланса</th>
                <th className="act">Статус</th>
              </tr>
            </thead>
            <tbody>
              {runs.length ? (
                runs.map((r, i) => (
                  <tr key={`${r.ts}-${i}`}>
                    <td data-label="Дата / время" className="card-sub">{r.ts}</td>
                    <td data-label="Модем">{r.cachedLabel}</td>
                    <td data-label="Номер" style={{ color: 'var(--cyan-bright)' }}>{r.num}</td>
                    <td data-label="Сверка баланса">{r.balStart} → {r.balEnd}</td>
                    <td data-label="Статус">
                      <span className={`pill ${r.status === 'СОВПАЛ' ? 'pill-emerald' : 'pill-amber'}`}>
                        {r.status}
                      </span>
                    </td>
                  </tr>
                ))
              ) : (
                <tr>
                  <td colSpan={5} className="table-empty-cell">
                    Прогонов ещё нет — нажмите «▶ Запустить» выше
                  </td>
                </tr>
              )}
            </tbody>
          </table>
        </div>
      </div>
    </>
  );
}
