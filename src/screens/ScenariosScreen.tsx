import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { activityLogger } from '../api/activityLogger';
import { ScenarioQuickPickers } from '../components/ScenarioQuickPickers';
import { ScenarioStepToolbar } from '../components/ScenarioStepToolbar';
import { ScenarioTabStrip } from '../components/ScenarioTabStrip';
import { ScenarioVadBar } from '../components/ScenarioVadBar';
import { WavRecorderPanel } from '../components/WavRecorderPanel';
import type {
  ContactDto,
  CustomStepTemplateDto,
  ExcelColumnDto,
  ScenarioItemDto,
  ScenarioProgressEventDto,
  ScenarioRunDto,
  ScenarioStepDto,
  UssdPresetDto,
  WavFileDto,
} from '../types/models';
import {
  appendCallTimelineTokens,
  DEFAULT_STEP_COLUMNS,
  exportStepsToCsv,
  findMissingWavFiles,
  formatStepParamsFull,
  formatStepParamsSummary,
  normalizeStepFieldsOnTypeChange,
  parseCallTimelineChips,
  parseStepsFromCsv,
  removeCallTimelineToken,
  SCENARIO_STEP_HINTS,
  SCENARIO_STEP_LABELS,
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
  customTemplates?: CustomStepTemplateDto[];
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
  onToggleCustomTemplate?: (step: ScenarioStepDto) => void;
  onExecuteStep?: (step: ScenarioStepDto, scenarioName: string) => Promise<string>;
  onSelectScenario: (index: number) => void;
  onCreateScenario: (name: string) => void;
  onDuplicateScenario: (index: number) => void;
  onMoveScenario?: (fromIndex: number, toIndex: number) => void;
  onDeleteScenario: (index: number) => void;
  onSaveHeader: (name: string, opFilter: string, autoStart: boolean, continueOnErr: boolean) => void;
  onSaveSteps: (steps: ScenarioStepDto[]) => Promise<void> | void;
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

  const didDragRef = useRef(false);

  const startDrag = useCallback(
    (from: number, e: React.PointerEvent, fromHandle: boolean) => {
      didDragRef.current = false;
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
        didDragRef.current = true;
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
        window.setTimeout(() => {
          didDragRef.current = false;
        }, 60);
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

  const wasDragged = useCallback(() => didDragRef.current, []);

  return { startDrag, rowClass, wasDragged };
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
  onToggleCustomTemplate,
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
  customTemplates = [],
}: ScenariosScreenProps) {
  const [stepType, setStepType] = useState('Произв. USSD');
  const [p1, setP1] = useState('*100#');
  const [p2, setP2] = useState('');
  const [p3, setP3] = useState('');
  const [noteInput, setNoteInput] = useState('');
  const [editingStepId, setEditingStepId] = useState<string | null>(null);
  const [saveStatus, setSaveStatus] = useState<'idle' | 'saving' | 'saved'>('idle');
  const [stepSearch, setStepSearch] = useState('');
  const [stepCols, setStepCols] = useState<StepColumnPrefs>(DEFAULT_STEP_COLUMNS);
  const [localStepResults, setLocalStepResults] = useState<Record<string, StepRunState>>({});
  const [newScenarioName, setNewScenarioName] = useState('');
  const [newPreset, setNewPreset] = useState('');
  const [excelCollapsed, setExcelCollapsed] = useState<boolean>(() => {
    try {
      return localStorage.getItem('e173_excel_ctor_collapsed') === '1';
    } catch (err) {
      activityLogger.log('WARN', 'UI', `Не удалось прочитать e173_excel_ctor_collapsed: ${err instanceof Error ? err.message : String(err)}`);
      return false;
    }
  });
  const toggleExcelCollapsed = () => {
    setExcelCollapsed((prev) => {
      const next = !prev;
      try {
        localStorage.setItem('e173_excel_ctor_collapsed', next ? '1' : '0');
      } catch (err) {
        activityLogger.log('WARN', 'UI', `Не удалось сохранить e173_excel_ctor_collapsed: ${err instanceof Error ? err.message : String(err)}`);
      }
      return next;
    });
  };
  const [draftName, setDraftName] = useState(name);
  const [draftOp, setDraftOp] = useState(opFilter);
  const headerTimerRef = useRef<number | null>(null);
  const stepSaveTimerRef = useRef<number | null>(null);
  const pendingDraftRef = useRef<{
    stepId: string;
    stepType: string;
    p1: string;
    p2: string;
    p3: string;
    noteInput: string;
  } | null>(null);
  const stepsRef = useRef(steps);
  stepsRef.current = steps;
  const onSaveStepsRef = useRef(onSaveSteps);
  onSaveStepsRef.current = onSaveSteps;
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

  const editingIdx = useMemo(
    () => (editingStepId ? steps.findIndex((s) => s.id === editingStepId) : -1),
    [editingStepId, steps],
  );
  const editingStep = editingIdx >= 0 ? steps[editingIdx] : null;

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

  const focusStepFirstInput = useCallback(() => {
    window.setTimeout(() => {
      const el = stepP1InputRef.current;
      if (el) {
        el.scrollIntoView({ block: 'nearest', behavior: 'smooth' });
        el.focus();
      }
    }, 40);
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

  const flushPendingStepSave = useCallback((): Promise<void> => {
    if (stepSaveTimerRef.current !== null) {
      window.clearTimeout(stepSaveTimerRef.current);
      stepSaveTimerRef.current = null;
    }
    const draft = pendingDraftRef.current;
    if (!draft) return Promise.resolve();
    pendingDraftRef.current = null;

    const current = stepsRef.current;
    const idx = current.findIndex((s) => s.id === draft.stepId);
    if (idx === -1) return Promise.resolve();
    const curStep = current[idx];
    const nextNote = draft.noteInput.trim();
    if (
      curStep.stepType === draft.stepType &&
      curStep.param1 === draft.p1 &&
      curStep.param2 === draft.p2 &&
      curStep.param3 === draft.p3 &&
      (curStep.note ?? '') === nextNote
    ) {
      setSaveStatus('saved');
      return Promise.resolve();
    }

    const updated = current.map((s) =>
      s.id === draft.stepId
        ? {
            ...s,
            stepType: draft.stepType,
            param1: draft.p1,
            param2: draft.p2,
            param3: draft.p3,
            note: nextNote,
          }
        : s,
    );
    stepsRef.current = updated;
    setSaveStatus('saved');
    return Promise.resolve(onSaveStepsRef.current(updated));
  }, []);

  useEffect(() => {
    return () => {
      if (headerTimerRef.current !== null) window.clearTimeout(headerTimerRef.current);
      if (titleTimerRef.current !== null) window.clearTimeout(titleTimerRef.current);
      void flushPendingStepSave();
    };
  }, [flushPendingStepSave]);

  useEffect(() => {
    if (editingStepId && !steps.some((s) => s.id === editingStepId)) {
      if (stepSaveTimerRef.current !== null) {
        window.clearTimeout(stepSaveTimerRef.current);
        stepSaveTimerRef.current = null;
      }
      pendingDraftRef.current = null;
      setEditingStepId(null);
      setSaveStatus('idle');
    }
  }, [editingStepId, steps]);

  const closeStepEditor = useCallback(() => {
    void flushPendingStepSave();
    setEditingStepId(null);
    setSaveStatus('idle');
  }, [flushPendingStepSave]);

  useEffect(() => {
    if (!editingStepId) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        closeStepEditor();
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [editingStepId, closeStepEditor]);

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
  const labels = SCENARIO_STEP_LABELS[stepType] ?? ['Параметр 1', 'Параметр 2', 'Параметр 3', 'Заметка (подпись шага)'];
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

  const openStepInEditor = useCallback(
    (st: ScenarioStepDto) => {
      void flushPendingStepSave();
      setEditingStepId(st.id);
      setStepType(st.stepType);
      setP1(st.param1);
      setP2(st.param2);
      setP3(st.param3);
      setNoteInput(st.note ?? '');
      setSaveStatus('saved');
    },
    [flushPendingStepSave],
  );

  const handleToggleRowEdit = useCallback(
    (st: ScenarioStepDto) => {
      if (editingStepId === st.id) {
        closeStepEditor();
      } else {
        openStepInEditor(st);
      }
    },
    [editingStepId, closeStepEditor, openStepInEditor],
  );

  const commitStepEdit = useCallback(
    (
      patch: Partial<{
        stepType: string;
        p1: string;
        p2: string;
        p3: string;
        noteInput: string;
      }>,
      immediate = false,
    ) => {
      if (!editingStepId) return;
      const nextStepType = patch.stepType ?? stepType;
      const nextP1 = patch.p1 ?? p1;
      const nextP2 = patch.p2 ?? p2;
      const nextP3 = patch.p3 ?? p3;
      const nextNote = patch.noteInput ?? noteInput;

      if (patch.stepType !== undefined) setStepType(nextStepType);
      if (patch.p1 !== undefined) setP1(nextP1);
      if (patch.p2 !== undefined) setP2(nextP2);
      if (patch.p3 !== undefined) setP3(nextP3);
      if (patch.noteInput !== undefined) setNoteInput(nextNote);

      pendingDraftRef.current = {
        stepId: editingStepId,
        stepType: nextStepType,
        p1: nextP1,
        p2: nextP2,
        p3: nextP3,
        noteInput: nextNote,
      };

      if (stepSaveTimerRef.current !== null) {
        window.clearTimeout(stepSaveTimerRef.current);
        stepSaveTimerRef.current = null;
      }

      if (immediate) {
        void flushPendingStepSave();
      } else {
        setSaveStatus('saving');
        stepSaveTimerRef.current = window.setTimeout(() => {
          stepSaveTimerRef.current = null;
          void flushPendingStepSave();
        }, 400);
      }
    },
    [editingStepId, stepType, p1, p2, p3, noteInput, flushPendingStepSave],
  );

  const handleRunSingleStep = async (st: ScenarioStepDto) => {
    if (!onExecuteStep) return;
    const stepPinId = `step:${activeScenarioId}:${st.id}`;
    if (busyStepId === stepPinId) {
      onStop();
      return;
    }
    if (busyStepId || running) {
      onNotify('Дождитесь завершения текущего запуска или нажмите «Отмена»', 'amber');
      return;
    }
    let stepToRun = st;
    if (editingStepId === st.id) {
      stepToRun = {
        ...st,
        stepType,
        param1: p1,
        param2: p2,
        param3: p3,
        note: noteInput.trim(),
      };
      await flushPendingStepSave();
    }
    if (stepToRun.stepType === 'Звонок+WAV/DTMF') {
      const missing = findMissingWavFiles(stepToRun.param3, wavFiles);
      if (missing.length > 0) {
        const msg = `Не найдены WAV в UserData/Sounds/: ${missing.join(', ')}`;
        activityLogger.log('WARN', 'Scenario', `[${draftName || name}] Шаг #${stepsRef.current.findIndex((x) => x.id === st.id) + 1}: ${msg}`);
        setLocalStepResults((prev) => ({
          ...prev,
          [stepToRun.id]: {
            status: 'error',
            command: `ATD${stepToRun.param1}; (проверка)`,
            text: `${msg} — выберите существующий файл или удалите отсутствующий`,
          },
        }));
        onNotify(`${msg} — выберите записанный файл или удалите лишние из таймлайна`, 'rose');
        return;
      }
    }
    const t0 = Date.now();
    const cmdLabel = stepToRun.param1 ? `${stepToRun.stepType}: ${stepToRun.param1}` : stepToRun.stepType;
    setLocalStepResults((prev) => ({
      ...prev,
      [stepToRun.id]: { status: 'running', command: cmdLabel, text: 'Выполняется…' },
    }));
    try {
      const res = await onExecuteStep(stepToRun, draftName || name || 'Сценарий');
      const sec = ((Date.now() - t0) / 1000).toFixed(1);
      const isWarn = /остановлено|отменена|ошибка WAV|нет ответа|отбой/i.test(res);
      setLocalStepResults((prev) => ({
        ...prev,
        [stepToRun.id]: {
          status: isWarn ? 'warn' : 'ok',
          command: `${cmdLabel} · ${sec}с`,
          text: res || 'OK',
        },
      }));
    } catch (err) {
      const sec = ((Date.now() - t0) / 1000).toFixed(1);
      const msg = err instanceof Error ? err.message : 'Ошибка выполнения шага';
      setLocalStepResults((prev) => ({
        ...prev,
        [stepToRun.id]: { status: 'error', command: `${cmdLabel} · ${sec}с`, text: msg },
      }));
    }
  };

  const handleRunScenarioClick = async () => {
    await flushPendingStepSave();
    flushHeaderSave();
    const missingItems: string[] = [];
    stepsRef.current.forEach((st, idx) => {
      if (st.enabled === false || st.stepType !== 'Звонок+WAV/DTMF') return;
      const missing = findMissingWavFiles(st.param3, wavFiles);
      if (missing.length > 0) {
        missingItems.push(`шаг #${idx + 1}: ${missing.join(', ')}`);
      }
    });
    if (missingItems.length > 0) {
      const msg = `Не найдены WAV в UserData/Sounds/ (${missingItems.join('; ')})`;
      activityLogger.log('WARN', 'Scenario', `[${draftName || name}] Отмена старта: ${msg}`);
      onNotify(`${msg}. Запишите фразу или удалите отсутствующие файлы из шага.`, 'rose');
      return;
    }
    onRun();
  };

  const handleAddEmptyStep = () => {
    void flushPendingStepSave();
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
    onSaveSteps([...stepsRef.current, blank]);
    setEditingStepId(newId);
    setStepType(blank.stepType);
    setP1('');
    setP2('DCS 15');
    setP3('');
    setNoteInput('');
    setSaveStatus('saved');
    focusStepFirstInput();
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
                closeStepEditor();
                onSelectScenario(idx);
              }}
              onMove={(from, to) => {
                onMoveScenario?.(from, to);
              }}
              onRenameRequest={(idx) => {
                if (idx !== activeScenarioIdx) {
                  closeStepEditor();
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
                closeStepEditor();
                onCreateScenario(newScenarioName);
                setNewScenarioName('');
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
                closeStepEditor();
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
            {running || Boolean(busyStepId) ? (
              <button className="btn btn-xs btn-solid-danger" onClick={onStop} style={{ marginLeft: 'auto' }}>
                ■ Стоп
              </button>
            ) : (
              <button className="btn btn-xs btn-primary" onClick={() => void handleRunScenarioClick()} style={{ marginLeft: 'auto' }}>
                ▶ Запустить
              </button>
            )}
          </div>
        </div>

        {(running || Boolean(busyStepId) || progress) && (() => {
          const pText = progress?.text || (running || busyStepId ? 'Выполнение…' : 'Готово');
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

        <div className="card-body" style={{ padding: '8px 12px', gap: 8 }}>
          <div className="sc-meta-grid">
            <label style={{ display: 'flex', flexDirection: 'column', gap: 3, minWidth: 0 }}>
              <span className="card-sub" style={{ fontSize: 10.8, fontWeight: 500 }}>Название сценария</span>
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
            </label>
            <label style={{ display: 'flex', flexDirection: 'column', gap: 3, minWidth: 0 }}>
              <span className="card-sub" style={{ fontSize: 10.8, fontWeight: 500 }}>Оператор автозапуска (пусто = любой)</span>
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
            </label>
          </div>
          <div className="sc-meta-toggles">
            <label className="row" style={{ gap: 7, cursor: 'pointer', minWidth: 0 }}>
              <button
                type="button"
                className={`switch ${autoStart ? 'on' : ''}`}
                onClick={() => onSaveHeader(draftName, draftOp, !autoStart, continueOnErr)}
                aria-label="Автозапуск при регистрации SIM"
              />
              <span style={{ fontSize: 11.8 }}>Автозапуск при регистрации SIM (1 раз за сессию IMEI+IMSI)</span>
            </label>
            <label className="row" style={{ gap: 7, cursor: 'pointer', minWidth: 0 }}>
              <button
                type="button"
                className={`switch ${continueOnErr ? 'on' : ''}`}
                onClick={() => onSaveHeader(draftName, draftOp, autoStart, !continueOnErr)}
                aria-label="Продолжать при ошибке шага"
              />
              <span style={{ fontSize: 11.8 }}>Продолжать при ошибке шага</span>
            </label>
            <span className="mono card-sub" style={{ marginLeft: 'auto', color: 'var(--cyan-bright)' }} title="Файл экспорта Excel">
              Excel: UserData/Excel/scenario_results.xlsx
            </span>
          </div>
        </div>
      </div>

      <div className="card">
        <div className="card-hdr">
          <span className="card-title">Шаги и задачи ({enabledCount}/{steps.length} вкл. · {SCENARIO_STEP_TYPES.length} типов)</span>
          <span className="card-sub">Клик по строке открывает редактор · ⋮⋮ меняет порядок</span>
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
          customTemplates={customTemplates}
          onSelectTemplate={(tplId) => {
            void flushPendingStepSave();
            if (tplId.startsWith('custom:')) {
              const targetId = tplId.slice(7);
              const ct = customTemplates.find((item) => item.id === targetId);
              if (!ct) return;
              const cloned: ScenarioStepDto = {
                id: `st_${Date.now()}_${Math.floor(Math.random() * 1000)}`,
                stepType: ct.stepType,
                param1: ct.param1,
                param2: ct.param2,
                param3: ct.param3,
                enabled: true,
                note: ct.note ?? '',
              };
              onSaveSteps([...stepsRef.current, cloned]);
              openStepInEditor(cloned);
              onNotify(`Добавлен личный шаблон «${ct.label}»`, 'emerald');
              return;
            }
            const tpl = buildScenarioTemplateSteps(tplId);
            if (!tpl) return;
            onSaveSteps([...stepsRef.current, ...tpl.steps]);
            if (tpl.steps.length === 1) {
              openStepInEditor(tpl.steps[0]);
            }
            onNotify(`Добавлен шаблон «${tpl.label}» (${tpl.steps.length} шаг.)`, 'emerald');
          }}
          onImportCsv={handleImportCsv}
          onExportCsv={handleExportCsv}
        />
        <div className="table-wrap">
          <table className="data-table resp-table resp-table-wide">
            <thead>
              <tr>
                <th style={{ width: 28 }} />
                <th style={{ width: 34 }}>Вкл</th>
                <th style={{ width: 32 }}>#</th>
                <th style={{ width: 132 }}>Тип</th>
                <th>Параметры</th>
                {stepCols.note && <th style={{ width: 120 }}>Заметка</th>}
                {stepCols.command && <th style={{ width: 168 }}>Команда / ход</th>}
                {stepCols.status && <th style={{ width: 178 }}>Статус</th>}
                {stepCols.result && <th style={{ width: 170 }}>Результат</th>}
                {stepCols.lastRunAt && <th style={{ width: 136 }}>Дата / время</th>}
                <th className="act" style={{ width: 136 }}>Управление</th>
              </tr>
            </thead>
            <tbody>
              {filteredSteps.length ? (
                filteredSteps.map(({ step: st, index: i }) => {
                  const isEnabled = st.enabled !== false;
                  const stepPinId = `step:${activeScenarioId}:${st.id}`;
                  const isPinnedBar = topBarPresetIds.includes(stepPinId);
                  const isPinnedTpl = customTemplates.some((ct) => ct.id === st.id);
                  const sr = stepResults[st.id];
                  const isThisStepRunning = busyStepId === stepPinId || sr?.status === 'running';
                  const missingWavs =
                    st.stepType === 'Звонок+WAV/DTMF' ? findMissingWavFiles(st.param3, wavFiles) : [];
                  const shownParams = formatStepParamsSummary(st, stepCols.param2, stepCols.param3);
                  const fullParams = formatStepParamsFull(st, stepCols.param2, stepCols.param3);
                  const statusMeta: Record<StepStatus, { label: string; cls: string }> = {
                    idle: { label: '—', cls: '' },
                    running: { label: 'Выполняется…', cls: 'pill-cyan' },
                    ok: { label: 'Выполнено', cls: 'pill-emerald' },
                    warn: { label: 'Внимание', cls: 'pill-amber' },
                    error: { label: 'Не выполнено', cls: 'pill-rose' },
                    skipped: { label: 'Пропущено', cls: 'pill-muted' },
                  };
                  const stMeta = sr
                    ? statusMeta[sr.status]
                    : isThisStepRunning
                      ? statusMeta.running
                      : statusMeta.idle;
                  return (
                    <tr
                      key={st.id}
                      data-drag-list="scenario-steps"
                      style={{ opacity: isEnabled ? 1 : 0.55, cursor: 'pointer' }}
                      className={`${stepDrag.rowClass(i)} ${editingStepId === st.id ? 'row-active' : ''}`}
                      onPointerDown={(e) => stepDrag.startDrag(i, e, false)}
                      onClick={(e) => {
                        if (stepDrag.wasDragged()) return;
                        const target = e.target as HTMLElement | null;
                        if (target?.closest('button, input, select, textarea, a, label, .drag-handle')) return;
                        handleToggleRowEdit(st);
                      }}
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
                          onChange={() => {
                            void flushPendingStepSave();
                            onSaveSteps(
                              stepsRef.current.map((x) =>
                                x.id === st.id ? { ...x, enabled: !isEnabled } : x,
                              ),
                            );
                          }}
                          title="Включать шаг в запуск сценария"
                          style={{ accentColor: 'var(--cyan)' }}
                        />
                      </td>
                      <td className="mono card-sub resp-check-cell">{i + 1}</td>
                      <td className="resp-title-cell">
                        <span className="pill pill-cyan">{st.stepType}</span>
                      </td>
                      <td
                        data-label="Параметры"
                        className="mono resp-stack"
                        style={{ overflowWrap: 'break-word' }}
                        title={fullParams !== shownParams ? fullParams : undefined}
                      >
                        <div>{shownParams || '—'}</div>
                        {missingWavs.length > 0 && (
                          <div style={{ fontSize: 10.5, color: 'var(--rose)', marginTop: 2 }}>
                            ⚠ Нет WAV: {missingWavs.join(', ')}
                          </div>
                        )}
                      </td>
                      {stepCols.note && (
                        <td data-label="Заметка" className="resp-stack" style={{ color: 'var(--text-secondary)', overflowWrap: 'break-word' }}>
                          {st.note?.trim() || '—'}
                        </td>
                      )}
                      {stepCols.command && (
                        <td data-label="Команда / ход" className="mono resp-stack" style={{ fontSize: 11.2, color: 'var(--text-secondary)', overflowWrap: 'break-word' }}>
                          {sr?.command || '—'}
                        </td>
                      )}
                      {stepCols.status && (
                        <td data-label="Статус" className="resp-stack" style={{ fontSize: 11.2 }}>
                          {sr || isThisStepRunning ? (
                            <div className="step-status-inline">
                              <span className={`pill ${stMeta.cls}`}>{stMeta.label}</span>
                              {isThisStepRunning && (
                                <button
                                  type="button"
                                  className="btn btn-xs btn-solid-danger"
                                  title="Остановить выполняющийся шаг (AT+CHUP)"
                                  onClick={(e) => {
                                    e.stopPropagation();
                                    onStop();
                                  }}
                                >
                                  Отмена
                                </button>
                              )}
                            </div>
                          ) : (
                            <span className="card-sub">—</span>
                          )}
                        </td>
                      )}
                      {stepCols.result && (
                        <td data-label="Результат" className="resp-stack" style={{ fontSize: 11.2, overflowWrap: 'break-word' }}>
                          {sr?.text || <span className="card-sub">—</span>}
                        </td>
                      )}
                      {stepCols.lastRunAt && (
                        <td data-label="Дата / время" className="mono card-sub resp-stack" style={{ fontSize: 11 }}>
                          {st.lastRunAt || '—'}
                        </td>
                      )}
                      <td className="act">
                        <div className="row-actions-inline">
                          {onExecuteStep && (
                            isThisStepRunning ? (
                              <button
                                type="button"
                                className="btn btn-xs btn-solid-danger"
                                title="Остановить выполнение этого шага (AT+CHUP)"
                                onClick={(e) => {
                                  e.stopPropagation();
                                  onStop();
                                }}
                              >
                                ■
                              </button>
                            ) : (
                              <button
                                type="button"
                                className="btn btn-xs btn-primary"
                                disabled={Boolean(busyStepId) || running}
                                title="Выполнить только этот шаг"
                                onClick={() => void handleRunSingleStep(st)}
                              >
                                ▶
                              </button>
                            )
                          )}
                          {onToggleTopBarPreset && (
                            <button
                              type="button"
                              className={`btn btn-xs ${isPinnedBar ? 'btn-active' : ''}`}
                              title={isPinnedBar ? 'Убрать шаг из верхнего бара' : 'Закрепить этот шаг в верхнем баре'}
                              onClick={() => onToggleTopBarPreset(stepPinId)}
                            >
                              {isPinnedBar ? '★' : '☆'}
                            </button>
                          )}
                          {onToggleCustomTemplate && (
                            <button
                              type="button"
                              className={`btn btn-xs ${isPinnedTpl ? 'btn-active' : ''}`}
                              title={
                                isPinnedTpl
                                  ? 'Убрать шаг из «★ Мои шаблоны»'
                                  : 'Закрепить этот шаг в «★ Мои шаблоны»'
                              }
                              onClick={() => onToggleCustomTemplate(st)}
                            >
                              ⊞
                            </button>
                          )}
                          <button
                            type="button"
                            className="btn btn-xs btn-solid-danger"
                            title="Удалить шаг"
                            onClick={() => {
                              if (isThisStepRunning) {
                                onStop();
                              }
                              if (editingStepId === st.id) {
                                if (stepSaveTimerRef.current !== null) {
                                  window.clearTimeout(stepSaveTimerRef.current);
                                  stepSaveTimerRef.current = null;
                                }
                                pendingDraftRef.current = null;
                                setEditingStepId(null);
                                setSaveStatus('idle');
                              }
                              onSaveSteps(stepsRef.current.filter((x) => x.id !== st.id));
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
                      (stepCols.result ? 1 : 0) +
                      (stepCols.lastRunAt ? 1 : 0)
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

        {editingStep ? (() => {
          const timeline = stepType === 'Звонок+WAV/DTMF' ? parseCallTimelineChips(p3) : { items: [], maxSec: 0 };
          const maxCallSec = Number(p2 || 0);
          const showDurationWarn =
            stepType === 'Звонок+WAV/DTMF' &&
            timeline.maxSec > 0 &&
            (!Number.isFinite(maxCallSec) || maxCallSec < timeline.maxSec);
          const suggestedCallSec = Math.min(1800, timeline.maxSec + 10);

          return (
            <div className="card-body" style={{ borderTop: '1px solid var(--border-card)', gap: 10 }}>
              <div className="row-between wrap" style={{ gap: 8 }}>
                <div className="row wrap" style={{ gap: 8, minWidth: 0 }}>
                  <span style={{ fontWeight: 600, fontSize: 12.5 }}>
                    Редактирование шага #{editingIdx + 1} · {stepType}
                  </span>
                  <span className={`pill ${saveStatus === 'saving' ? 'pill-amber' : 'pill-emerald'}`}>
                    {saveStatus === 'saving' ? 'Сохранение…' : '✓ Автосохранено'}
                  </span>
                </div>
                <button
                  type="button"
                  className="btn btn-xs"
                  onClick={closeStepEditor}
                  title="Скрыть редактор (Esc)"
                >
                  Готово (Esc)
                </button>
              </div>

              <div className="seg-group seg-wrap">
                {SCENARIO_STEP_TYPES.map((t) => (
                  <button
                    key={t}
                    type="button"
                    className={`seg-btn ${stepType === t ? 'active' : ''}`}
                    onClick={() => {
                      const norm = normalizeStepFieldsOnTypeChange(stepType, t, p1, p2, p3);
                      commitStepEdit(norm, true);
                    }}
                  >
                    {t}
                  </button>
                ))}
              </div>

              <div
                style={{
                  display: 'grid',
                  gridTemplateColumns: 'repeat(auto-fit, minmax(210px, 1fr))',
                  gap: 8,
                  minWidth: 0,
                }}
              >
                <label style={{ display: 'flex', flexDirection: 'column', gap: 4, minWidth: 0 }}>
                  <span className="card-sub" style={{ fontSize: 11, fontWeight: 500 }}>{labels[0]}</span>
                  <div className="inline-combo">
                    <input
                      ref={stepP1InputRef}
                      className="input mono"
                      value={p1}
                      onChange={(e) => commitStepEdit({ p1: e.target.value })}
                      onBlur={() => void flushPendingStepSave()}
                      placeholder={hints[0]}
                    />
                    <ScenarioQuickPickers
                      stepType={stepType}
                      ussdPresets={ussdPresets}
                      contacts={contacts}
                      onPickUssd={(preset) => {
                        commitStepEdit(
                          {
                            p1: preset.code,
                            p2: stepType === 'Баланс' ? p2.trim() || '20' : preset.dcs || 'DCS 15',
                            ...(!noteInput.trim() && preset.title ? { noteInput: preset.title } : {}),
                          },
                          true,
                        );
                      }}
                      onPickContact={(contact) => {
                        if (stepType === 'Контакт') {
                          commitStepEdit(
                            {
                              p1: contact.name,
                              p2: contact.phone,
                              p3: contact.source === 'SIM' ? 'SIM' : 'SQLite',
                            },
                            true,
                          );
                        } else {
                          commitStepEdit(
                            {
                              p1: contact.phone,
                              ...(!noteInput.trim() && contact.name ? { noteInput: contact.name } : {}),
                            },
                            true,
                          );
                        }
                      }}
                    />
                  </div>
                </label>

                {labels[1] !== '—' && (
                  <label style={{ display: 'flex', flexDirection: 'column', gap: 4, minWidth: 0 }}>
                    <span className="card-sub" style={{ fontSize: 11, fontWeight: 500 }}>{labels[1]}</span>
                    {stepType === 'Номер USSD' || stepType === 'Произв. USSD' ? (
                      <div className="seg-group" style={{ width: '100%' }}>
                        {(['DCS 15', 'DCS 72'] as const).map((dcsVal) => (
                          <button
                            key={dcsVal}
                            type="button"
                            className={`seg-btn ${(p2.includes('72') ? 'DCS 72' : 'DCS 15') === dcsVal ? 'active' : ''}`}
                            onClick={() => commitStepEdit({ p2: dcsVal }, true)}
                          >
                            {dcsVal}
                          </button>
                        ))}
                      </div>
                    ) : (
                      <input
                        className="input"
                        value={p2}
                        onChange={(e) => commitStepEdit({ p2: e.target.value })}
                        onBlur={() => void flushPendingStepSave()}
                        placeholder={hints[1]}
                      />
                    )}
                  </label>
                )}

                {labels[2] !== '—' && (
                  <label style={{ display: 'flex', flexDirection: 'column', gap: 4, minWidth: 0 }}>
                    <span className="card-sub" style={{ fontSize: 11, fontWeight: 500 }}>{labels[2]}</span>
                    {stepType === 'Контакт' ? (
                      <div className="seg-group" style={{ width: '100%' }}>
                        {(['SQLite', 'SIM'] as const).map((stVal) => (
                          <button
                            key={stVal}
                            type="button"
                            className={`seg-btn ${(p3.toUpperCase() === 'SIM' ? 'SIM' : 'SQLite') === stVal ? 'active' : ''}`}
                            onClick={() => commitStepEdit({ p3: stVal }, true)}
                          >
                            {stVal}
                          </button>
                        ))}
                      </div>
                    ) : (
                      <input
                        className="input mono"
                        value={p3}
                        onChange={(e) => commitStepEdit({ p3: e.target.value })}
                        onBlur={() => void flushPendingStepSave()}
                        placeholder={hints[2]}
                      />
                    )}
                  </label>
                )}

                <label style={{ display: 'flex', flexDirection: 'column', gap: 4, minWidth: 0 }}>
                  <span className="card-sub" style={{ fontSize: 11, fontWeight: 500 }}>{labels[3]}</span>
                  <input
                    className="input"
                    value={noteInput}
                    onChange={(e) => commitStepEdit({ noteInput: e.target.value })}
                    onBlur={() => void flushPendingStepSave()}
                    placeholder="Подпись для таблицы и верхнего бара (опц.)"
                  />
                </label>
              </div>

              {stepType === 'Звонок+WAV/DTMF' && (() => {
                const wav1 = wavFiles[0]?.name || 'da.wav';
                const wav2 = wavFiles[1]?.name || wav1;
                const availableWavSet = new Set(wavFiles.map((w) => w.name.trim().toLowerCase()));
                const missingEditorWavs = findMissingWavFiles(p3, wavFiles);
                return (
                <div style={{ display: 'flex', flexDirection: 'column', gap: 8, fontSize: 11, minWidth: 0 }}>
                  <div className="row wrap" style={{ gap: 6 }}>
                    <span className="card-sub">Шаблоны 0890:</span>
                    <button
                      type="button"
                      className="btn btn-xs"
                      onClick={() => commitStepEdit({ p1: '0890', p2: '90', p3: `vad:${wav1}` }, true)}
                    >
                      1 шаг (по тишине)
                    </button>
                    <button
                      type="button"
                      className="btn btn-xs"
                      onClick={() =>
                        commitStepEdit({ p1: '0890', p2: '120', p3: `vad:${wav2},vad:${wav1}` }, true)
                      }
                    >
                      2 шага (по тишине)
                    </button>
                    <button
                      type="button"
                      className="btn btn-xs"
                      onClick={() =>
                        commitStepEdit(
                          {
                            p1: '0890',
                            p2: '120',
                            p3: `vad:${wav1} || sms:35 | vad:${wav2},vad:${wav1}`,
                          },
                          true,
                        )
                      }
                    >
                      Авто: ветка 1 → SMS → ветка 2
                    </button>
                  </div>

                  <div
                    style={{
                      display: 'flex',
                      flexDirection: 'column',
                      gap: 6,
                      padding: '8px 10px',
                      borderRadius: 6,
                      border: '1px solid var(--border-card)',
                      background: 'var(--bg-well)',
                      minWidth: 0,
                    }}
                  >
                    <div className="row-between wrap" style={{ gap: 6 }}>
                      <span style={{ fontWeight: 600, color: 'var(--text-primary)' }}>
                        Таймлайн звонка ({timeline.items.length})
                      </span>
                      <span className="card-sub">
                        Укажите секунды ниже (напр. 20, 25, 30, 45) и нажмите на нужный WAV-файл
                      </span>
                    </div>
                    {timeline.items.length > 0 ? (
                      <div className="row wrap" style={{ gap: 6 }}>
                        {timeline.items.map((chip, cIdx) => {
                          const isMissingFile =
                            Boolean(chip.file) && !availableWavSet.has(chip.file!.trim().toLowerCase());
                          const pillCls = isMissingFile
                            ? 'pill-rose'
                            : chip.kind === 'timedWav'
                              ? 'pill-cyan'
                              : chip.kind === 'vadWav'
                                ? 'pill-emerald'
                                : chip.kind === 'timedDtmf'
                                  ? 'pill-amber'
                                  : 'pill-muted';
                          return (
                            <span
                              key={`${chip.branchIdx}-${chip.tokenIdx}-${cIdx}`}
                              className={`pill ${pillCls} mono`}
                              style={{ display: 'inline-flex', alignItems: 'center', gap: 5, maxWidth: '100%' }}
                            >
                              <span style={{ overflowWrap: 'anywhere' }}>
                                {chip.label}
                                {isMissingFile ? ' (нет файла)' : ''}
                              </span>
                              <button
                                type="button"
                                onClick={() =>
                                  commitStepEdit(
                                    { p3: removeCallTimelineToken(p3, chip.branchIdx, chip.tokenIdx) },
                                    true,
                                  )
                                }
                                title="Убрать из таймлайна звонка"
                                style={{
                                  border: 'none',
                                  background: 'transparent',
                                  color: 'inherit',
                                  cursor: 'pointer',
                                  padding: '0 2px',
                                  fontWeight: 700,
                                  lineHeight: 1,
                                }}
                              >
                                ×
                              </button>
                            </span>
                          );
                        })}
                      </div>
                    ) : (
                      <span className="card-sub">
                        Таймлайн пуст — добавьте аудиофразы по секундам или после тишины ниже
                      </span>
                    )}
                    {missingEditorWavs.length > 0 && (
                      <div style={{ color: 'var(--rose)' }}>
                        ⚠ Файл(ы) не найдены в UserData/Sounds/: <span className="mono">{missingEditorWavs.join(', ')}</span> — удалите их крестиком или выберите записанный WAV ниже.
                      </div>
                    )}
                    {showDurationWarn && (
                      <div className="row wrap" style={{ gap: 8, color: 'var(--amber)' }}>
                        <span>
                          Последняя фраза запланирована на {timeline.maxSec}с, а лимит звонка сейчас {maxCallSec || 0}с — звонок оборвётся раньше!
                        </span>
                        <button
                          type="button"
                          className="btn btn-xs btn-active"
                          onClick={() => commitStepEdit({ p2: String(suggestedCallSec) }, true)}
                        >
                          Продлить до {suggestedCallSec}с
                        </button>
                      </div>
                    )}
                  </div>

                  <WavRecorderPanel
                    wavFiles={wavFiles}
                    onRecordStart={onWavRecordStart}
                    onRecordStop={onWavRecordStop}
                    onImportWav={onImportWav}
                    onRefreshWav={onRefreshWav}
                    onPlayWav={onPlayWav}
                    onDeleteWav={onDeleteWav}
                    onAppendWavs={(tokens) =>
                      commitStepEdit({ p3: appendCallTimelineTokens(p3, tokens) }, true)
                    }
                    onNotify={onNotify}
                  />
                  <span className="card-sub">
                    Формат: <span className="mono">20:mob.wav,25:mob.wav,30:da.wav</span> (по сек) · <span className="mono">vad:файл.wav</span> (после паузы бота) · <span className="mono">|| sms:35 | ...</span> (автоповтор если нет SMS). Лимит: 1800 с, контроль ответа и отбоя включён.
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
                );
              })()}
            </div>
          );
        })() : (
          <div
            className="card-body"
            style={{ borderTop: '1px solid var(--border-card)', padding: '10px 12px' }}
          >
            <div className="row-between wrap" style={{ gap: 8 }}>
              <span className="card-sub">
                Выберите любую строку шага выше для редактирования (автосохранение) или нажмите «+ Пустой шаг»
              </span>
              <button type="button" className="btn btn-xs btn-primary" onClick={handleAddEmptyStep}>
                + Пустой шаг
              </button>
            </div>
          </div>
        )}
      </div>

      <div className="card">
        <div className="card-hdr">
          <span className="card-title">
            Конструктор колонок Excel ({excelCols.filter((c) => c.enabled).length}/{excelCols.length})
          </span>
          <div className="row wrap">
            {!excelCollapsed && (
              <>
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
              </>
            )}
            <button
              type="button"
              className="btn btn-xs"
              onClick={toggleExcelCollapsed}
              title={excelCollapsed ? 'Показать таблицу колонок Excel' : 'Свернуть конструктор колонок Excel'}
            >
              {excelCollapsed ? '▾ Развернуть' : '▴ Свернуть'}
            </button>
          </div>
        </div>
        {!excelCollapsed && (
          <div className="table-wrap">
            <table className="data-table resp-table">
              <thead>
                <tr>
                  <th style={{ width: 32 }} />
                  <th style={{ width: 52 }}>Вкл</th>
                  <th style={{ width: 150 }}>Поле БД</th>
                  <th>Заголовок колонки Excel (автосохранение)</th>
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
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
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
                      <span
                        className={`pill ${
                          r.status === 'СОВПАЛ'
                            ? 'pill-emerald'
                            : r.status === 'ОЖИДАЕТ SMS'
                              ? 'pill-cyan'
                              : r.status === 'НЕ СОВПАЛ'
                                ? 'pill-rose'
                                : 'pill-amber'
                        }`}
                      >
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
