import { useCallback, useEffect, useRef, useState } from 'react';
import type {
  ExcelColumnDto,
  ScenarioItemDto,
  ScenarioProgressEventDto,
  ScenarioRunDto,
  ScenarioStepDto,
  WavFileDto,
} from '../types/models';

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
  onSelectScenario: (index: number) => void;
  onCreateScenario: (name: string) => void;
  onDuplicateScenario: (index: number) => void;
  onDeleteScenario: (index: number) => void;
  onSaveHeader: (name: string, opFilter: string, autoStart: boolean, continueOnErr: boolean) => void;
  onSaveSteps: (steps: ScenarioStepDto[]) => void;
  onRun: () => void;
  onStop: () => void;
  onSaveExcel: (preset: string, presets: string[], cols: ExcelColumnDto[]) => void;
  onRebuildExcel: () => void;
  onNotify: (msg: string, variant?: 'cyan' | 'emerald' | 'amber' | 'rose') => void;
}

const STEP_TYPES = [
  'Номер USSD',
  'Произв. USSD',
  'Баланс',
  'Отпр. SMS',
  'Пауза (с)',
  'Звонок+WAV/DTMF',
  'DTMF',
];

const STEP_HINTS: Record<string, [string, string, string]> = {
  'Номер USSD': ['USSD-код (*111*0887#)', 'DCS (DCS 15 / DCS 72)', '—'],
  'Произв. USSD': ['USSD-код (*100#)', 'DCS (DCS 15 / DCS 72)', '—'],
  'Баланс': ['USSD-код (*100#)', 'Ожидание SMS (с, напр. 3)', 'Фильтр отправителя (опц.)'],
  'Отпр. SMS': ['Номер получателя (+7...)', 'Текст SMS', 'Мин. баланс (₽, опц.)'],
  'Пауза (с)': ['Секунды (напр. 2)', '—', '—'],
  'Звонок+WAV/DTMF': [
    'Номер абонента (напр. 0890)',
    'Длит. (1–1800 с, 180 = 3 мин)',
    '12:mob.wav,28:da.wav или vad:da.wav || vad:mob.wav,vad:da.wav',
  ],
  'DTMF': ['Цифры DTMF (напр. 12#)', '—', '—'],
};

function usePointerReorder<T>(listKey: string, items: T[], onReorder: (next: T[]) => void) {
  const [dragState, setDragState] = useState<{ from: number; over: number } | null>(null);
  const stateRef = useRef<{ from: number; over: number } | null>(null);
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

      const finish = () => {
        window.removeEventListener('pointermove', onMove);
        window.removeEventListener('pointerup', finish);
        window.removeEventListener('pointercancel', finish);
        document.body.style.userSelect = '';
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
  onSelectScenario,
  onCreateScenario,
  onDuplicateScenario,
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
  const [editingStepId, setEditingStepId] = useState<string | null>(null);
  const [newScenarioName, setNewScenarioName] = useState('');
  const [newPreset, setNewPreset] = useState('');
  const [draftName, setDraftName] = useState(name);
  const [draftOp, setDraftOp] = useState(opFilter);
  const headerTimerRef = useRef<number | null>(null);
  const [draftTitles, setDraftTitles] = useState<Record<string, string>>({});
  const titleTimerRef = useRef<number | null>(null);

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
  const hints = STEP_HINTS[stepType] ?? ['Параметр 1', 'Параметр 2', 'Параметр 3'];

  const resetStepForm = () => {
    setEditingStepId(null);
    setP1('*100#');
    setP2('');
    setP3('');
  };

  const handleSubmitStep = () => {
    const val1 = p1.trim() || (stepType === 'Пауза (с)' ? '2' : '*100#');
    if (editingStepId) {
      const updated = steps.map((s) =>
        s.id === editingStepId ? { ...s, stepType, param1: val1, param2: p2, param3: p3 } : s,
      );
      onSaveSteps(updated);
      resetStepForm();
      onNotify('Шаг обновлён', 'emerald');
    } else {
      onSaveSteps([...steps, { id: `st_${Date.now()}`, stepType, param1: val1, param2: p2, param3: p3 }]);
      setP2('');
      setP3('');
      onNotify('Шаг добавлен', 'emerald');
    }
  };

  return (
    <>
      <div className="card">
        <div className="card-hdr">
          <div className="row wrap">
            <span className="card-title">Сценарии ({scenarios.length || 1})</span>
            <div className="seg-group seg-wrap">
              {(scenarios.length
                ? scenarios
                : [{ id: 'sc_0', name: name || 'Основной', opFilter, autoStart, continueOnErr, steps }]
              ).map((sc, idx) => (
                <button
                  key={sc.id}
                  className={`seg-btn ${idx === activeScenarioIdx ? 'active' : ''}`}
                  onClick={() => {
                    resetStepForm();
                    onSelectScenario(idx);
                  }}
                >
                  {sc.name || `Сценарий #${idx + 1}`}
                </button>
              ))}
            </div>
          </div>
          <div className="row wrap">
            <input
              className="input"
              style={{ flex: '1 1 130px', minWidth: 0, padding: '3px 7px' }}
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
            {running ? (
              <button className="btn btn-xs btn-solid-danger" onClick={onStop}>
                ■ Стоп
              </button>
            ) : (
              <button className="btn btn-xs btn-primary" onClick={onRun}>
                ▶ Запустить
              </button>
            )}
          </div>
        </div>

        {(running || progress) && (
          <div
            className="card-body"
            style={{ padding: '8px 12px', gap: 5, borderBottom: '1px solid var(--border-hairline)' }}
          >
            <div className="row-between wrap">
              <span className="mono" style={{ fontSize: 11.5, color: 'var(--cyan-bright)' }}>
                {progress?.text || (running ? 'Подготовка к запуску сценария...' : 'Готово')}
              </span>
              <span className="mono card-sub">{progress?.pct ?? 0}%</span>
            </div>
            <div style={{ width: '100%', height: 6, borderRadius: 99, background: 'var(--bg-well)', overflow: 'hidden' }}>
              <div
                style={{
                  width: `${Math.max(0, Math.min(100, progress?.pct ?? (running ? 5 : 100)))}%`,
                  height: '100%',
                  background: 'linear-gradient(90deg, #0891b2 0%, #22d3ee 100%)',
                  transition: 'width 0.16s ease',
                }}
              />
            </div>
          </div>
        )}

        <div className="card-body flush">
          <table className="prop-table">
            <tbody>
              <tr>
                <td className="p-label">Название сценария</td>
                <td className="p-ctrl">
                  <div className="ctrl-box">
                    <input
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
          <span className="card-title">Шаги сценария ({steps.length} · 7 типов)</span>
          <div className="row wrap" style={{ gap: 6 }}>
            <button
              type="button"
              className="btn btn-xs"
              title="Добавить цепочку: Баланс *100# → Пауза 2 с → Звонок 0890 (180 с) → Баланс *100#"
              onClick={() => {
                const ts = Date.now();
                const chain: ScenarioStepDto[] = [
                  { id: `st_${ts}_1`, stepType: 'Баланс', param1: '*100#', param2: '', param3: '' },
                  { id: `st_${ts}_2`, stepType: 'Пауза (с)', param1: '2', param2: '', param3: '' },
                  { id: `st_${ts}_3`, stepType: 'Звонок+WAV/DTMF', param1: '0890', param2: '180', param3: '' },
                  { id: `st_${ts}_4`, stepType: 'Баланс', param1: '*100#', param2: '', param3: '' },
                ];
                onSaveSteps([...steps, ...chain]);
                onNotify('Добавлен шаблон: Баланс → Пауза → Звонок (180 с) → Баланс', 'emerald');
              }}
            >
              + Шаблон: Баланс → Пауза → Звонок → Баланс
            </button>
            <span className="card-sub">Перетащите строку за ⋮⋮ для смены порядка</span>
          </div>
        </div>
        <div className="table-wrap">
          <table className="data-table resp-table">
            <thead>
              <tr>
                <th style={{ width: 32 }} />
                <th style={{ width: 36 }}>#</th>
                <th style={{ width: 158 }}>Тип</th>
                <th>Параметры</th>
                <th className="act" style={{ width: 112 }}>Управление</th>
              </tr>
            </thead>
            <tbody>
              {steps.length ? (
                steps.map((st, i) => (
                  <tr
                    key={st.id}
                    data-drag-list="scenario-steps"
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
                    <td className="mono card-sub resp-check-cell">{i + 1}</td>
                    <td className="resp-title-cell"><span className="pill pill-cyan">{st.stepType}</span></td>
                    <td data-label="Параметры" className="mono resp-stack" style={{ overflowWrap: 'anywhere' }}>
                      {[st.param1, st.param2, st.param3].filter(Boolean).join(' · ') || '—'}
                    </td>
                    <td className="act">
                      <div className="row-actions-inline">
                        <button
                          className="btn btn-xs"
                          onClick={() => {
                            setEditingStepId(st.id);
                            setStepType(st.stepType);
                            setP1(st.param1);
                            setP2(st.param2);
                            setP3(st.param3);
                          }}
                        >
                          Ред.
                        </button>
                        <button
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
                ))
              ) : (
                <tr>
                  <td colSpan={5} className="table-empty-cell">
                    В сценарии пока нет шагов — выберите тип и добавьте ниже
                  </td>
                </tr>
              )}
            </tbody>
          </table>
        </div>
        <div className="card-body" style={{ borderTop: '1px solid var(--border-card)', gap: 8 }}>
          <div className="seg-group seg-wrap">
            {STEP_TYPES.map((t) => (
              <button key={t} className={`seg-btn ${stepType === t ? 'active' : ''}`} onClick={() => setStepType(t)}>
                {t}
              </button>
            ))}
          </div>
          <div className="argus-grid grid-4" style={{ gap: 8 }}>
            <input className="input mono" value={p1} onChange={(e) => setP1(e.target.value)} placeholder={hints[0]} />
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
            <div className="row" style={{ gap: 6 }}>
              <button className="btn btn-primary" style={{ flex: 1 }} onClick={handleSubmitStep}>
                {editingStepId ? 'Сохранить шаг' : '+ Добавить шаг'}
              </button>
              {editingStepId && (
                <button className="btn" onClick={resetStepForm}>Отм.</button>
              )}
            </div>
          </div>
          {stepType === 'Звонок+WAV/DTMF' && (
            <div className="row wrap" style={{ gap: 6, fontSize: 11 }}>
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
              {wavFiles.length > 0 && (
                <>
                  <span className="card-sub">WAV (+VAD):</span>
                  {wavFiles.slice(0, 8).map((wf) => (
                    <button
                      key={wf.name}
                      type="button"
                      className="btn btn-xs mono"
                      title={`Добавить vad:${wf.name} в конец строки`}
                      onClick={() => {
                        const tok = `vad:${wf.name}`;
                        setP3((prev) => (prev.trim() ? `${prev.trim()},${tok}` : tok));
                      }}
                    >
                      +{wf.name}
                    </button>
                  ))}
                </>
              )}
              <span className="card-sub" style={{ flexBasis: '100%' }}>
                Формат: <span className="mono">12:mob.wav,28:da.wav</span> (по сек) · <span className="mono">vad:файл.wav</span> (после паузы бота) · <span className="mono">vad:1500:файл.wav</span> (пауза мс) · <span className="mono">|| sms:35 | ...</span> (автоповтор если нет SMS). Лимит: 1800 с (30 мин), контроль отбоя включён.
              </span>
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
