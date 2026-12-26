import { useCallback, useRef, useState } from 'react';
import type { ExcelColumnDto, ScenarioRunDto, ScenarioStepDto } from '../types/models';

interface ScenariosScreenProps {
  name: string;
  opFilter: string;
  autoStart: boolean;
  continueOnErr: boolean;
  steps: ScenarioStepDto[];
  excelPreset: string;
  excelPresets: string[];
  excelCols: ExcelColumnDto[];
  excelPresetCols?: Record<string, ExcelColumnDto[]>;
  runs: ScenarioRunDto[];
  onSaveHeader: (name: string, opFilter: string, autoStart: boolean, continueOnErr: boolean) => void;
  onSaveSteps: (steps: ScenarioStepDto[]) => void;
  onRun: () => void;
  onSaveExcel: (preset: string, presets: string[], cols: ExcelColumnDto[]) => void;
  onRebuildExcel: () => void;
  onNotify: (msg: string, variant?: 'cyan' | 'emerald' | 'amber') => void;
}

const STEP_TYPES = ['Номер USSD', 'Произв. USSD', 'Баланс', 'Отпр. SMS', 'Пауза (с)', 'Звонок+WAV/DTMF', 'DTMF'];

function usePointerReorder<T>(listKey: string, items: T[], onReorder: (next: T[]) => void) {
  const [dragState, setDragState] = useState<{ from: number; over: number } | null>(null);
  const stateRef = useRef<{ from: number; over: number } | null>(null);
  const itemsRef = useRef(items);
  const onReorderRef = useRef(onReorder);
  itemsRef.current = items;
  onReorderRef.current = onReorder;

  const findTargetIndex = useCallback((clientY: number, fallback: number) => {
    const rows = Array.from(document.querySelectorAll<HTMLElement>(`tr[data-drag-list="${listKey}"]`));
    if (rows.length === 0) return fallback;
    for (let i = 0; i < rows.length; i += 1) {
      const rect = rows[i].getBoundingClientRect();
      if (clientY < rect.top + rect.height / 2) {
        return i;
      }
    }
    return rows.length - 1;
  }, [listKey]);

  const startDrag = useCallback((from: number, e: React.PointerEvent, fromHandle: boolean) => {
    if (e.pointerType === 'mouse' && e.button !== 0) return;
    if (!fromHandle) {
      const target = e.target as HTMLElement | null;
      if (target?.closest('input, button, select, textarea, label, a')) return;
    }
    e.preventDefault();
    const init = { from, over: from };
    stateRef.current = init;
    setDragState(init);

    const onMove = (ev: PointerEvent) => {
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
      window.removeEventListener('pointerup', onUp);
      window.removeEventListener('pointercancel', onUp);
    };

    const onUp = () => {
      cleanup();
      const cur = stateRef.current;
      stateRef.current = null;
      setDragState(null);
      if (!cur || cur.from === cur.over) return;
      const copy = [...itemsRef.current];
      const [moved] = copy.splice(cur.from, 1);
      copy.splice(cur.over, 0, moved);
      onReorderRef.current(copy);
    };

    window.addEventListener('pointermove', onMove);
    window.addEventListener('pointerup', onUp);
    window.addEventListener('pointercancel', onUp);
  }, [findTargetIndex]);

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
  name,
  opFilter,
  autoStart,
  continueOnErr,
  steps,
  excelPreset,
  excelPresets,
  excelCols,
  excelPresetCols = {},
  runs,
  onSaveHeader,
  onSaveSteps,
  onRun,
  onSaveExcel,
  onRebuildExcel,
  onNotify,
}: ScenariosScreenProps) {
  const [stepType, setStepType] = useState('Произв. USSD');
  const [p1, setP1] = useState('*100#');
  const [p2, setP2] = useState('');
  const [p3, setP3] = useState('');
  const [newPreset, setNewPreset] = useState('');

  const stepDrag = usePointerReorder('scenario-steps', steps, onSaveSteps);
  const colDrag = usePointerReorder('excel-cols', excelCols, (next) =>
    onSaveExcel(excelPreset, excelPresets, next),
  );

  return (
    <>
      <div className="card">
        <div className="card-hdr">
          <span className="card-title">Параметры сценария</span>
          <div className="row wrap">
            <button className="btn btn-xs" onClick={() => onSaveHeader(name, opFilter, autoStart, continueOnErr)}>
              Сохранить шапку
            </button>
            <button className="btn btn-xs btn-primary" onClick={onRun}>▶ Запустить</button>
          </div>
        </div>
        <div className="card-body flush">
          <table className="prop-table">
            <tbody>
              <tr>
                <td className="p-label">Название сценария</td>
                <td className="p-ctrl">
                  <div className="ctrl-box">
                    <input className="input" value={name} onChange={(e) => onSaveHeader(e.target.value, opFilter, autoStart, continueOnErr)} />
                  </div>
                </td>
              </tr>
              <tr>
                <td className="p-label">Оператор автозапуска</td>
                <td className="p-ctrl">
                  <div className="ctrl-box">
                    <input
                      className="input"
                      value={opFilter}
                      onChange={(e) => onSaveHeader(name, e.target.value, autoStart, continueOnErr)}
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
                    onClick={() => onSaveHeader(name, opFilter, !autoStart, continueOnErr)}
                    aria-label="Автозапуск при регистрации SIM"
                  />
                </td>
              </tr>
              <tr>
                <td className="p-label">Продолжать при ошибке шага</td>
                <td className="p-ctrl">
                  <button
                    className={`switch ${continueOnErr ? 'on' : ''}`}
                    onClick={() => onSaveHeader(name, opFilter, autoStart, !continueOnErr)}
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
          <span className="card-title">Шаги сценария (7 типов)</span>
          <span className="card-sub">Перетащите строку за ⋮⋮ для смены порядка</span>
        </div>
        <div className="table-wrap">
          <table className="data-table">
            <thead>
              <tr>
                <th style={{ width: 32 }} />
                <th style={{ width: 36 }}>#</th>
                <th style={{ width: 150 }}>Тип</th>
                <th>Параметры</th>
                <th className="act">Управление</th>
              </tr>
            </thead>
            <tbody>
              {steps.map((st, i) => (
                <tr
                  key={st.id}
                  data-drag-list="scenario-steps"
                  className={stepDrag.rowClass(i)}
                  onPointerDown={(e) => stepDrag.startDrag(i, e, false)}
                >
                  <td className="drag-handle-cell">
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
                  <td className="mono card-sub">{i + 1}</td>
                  <td><span className="pill pill-cyan">{st.stepType}</span></td>
                  <td className="mono">
                    {[st.param1, st.param2, st.param3].filter(Boolean).join(' · ')}
                  </td>
                  <td className="act">
                    <div className="row" style={{ justifyContent: 'flex-end' }}>
                      <button
                        className="btn btn-xs"
                        onClick={() => {
                          setStepType(st.stepType);
                          setP1(st.param1);
                          setP2(st.param2);
                          setP3(st.param3);
                          onNotify(`Шаг #${i + 1} загружен в форму`);
                        }}
                      >
                        Ред.
                      </button>
                      <button className="btn btn-xs btn-solid-danger" onClick={() => onSaveSteps(steps.filter((x) => x.id !== st.id))}>
                        ×
                      </button>
                    </div>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
        <div className="card-body" style={{ borderTop: '1px solid var(--border-card)', gap: 8 }}>
          <div className="seg-group">
            {STEP_TYPES.map((t) => (
              <button key={t} className={`seg-btn ${stepType === t ? 'active' : ''}`} onClick={() => setStepType(t)}>
                {t}
              </button>
            ))}
          </div>
          <div className="argus-grid grid-4" style={{ gap: 8 }}>
            <input className="input mono" value={p1} onChange={(e) => setP1(e.target.value)} placeholder="Параметр 1" />
            <input className="input" value={p2} onChange={(e) => setP2(e.target.value)} placeholder="Параметр 2 (DCS/текст)" />
            <input className="input" value={p3} onChange={(e) => setP3(e.target.value)} placeholder="Параметр 3 (порог/DTMF)" />
            <button
              className="btn btn-primary"
              onClick={() => {
                onSaveSteps([...steps, { id: `st_${Date.now()}`, stepType, param1: p1 || '*100#', param2: p2, param3: p3 }]);
                setP2('');
                setP3('');
              }}
            >
              + Добавить шаг
            </button>
          </div>
        </div>
      </div>

      <div className="card">
        <div className="card-hdr">
          <span className="card-title">Конструктор колонок Excel (пресеты, перетаскивание, заголовки)</span>
          <div className="row wrap">
            <div className="seg-group">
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
              style={{ width: 120, padding: '3px 7px' }}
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
              className="btn btn-xs"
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
          <table className="data-table">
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
                  <td className="drag-handle-cell">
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
                  <td>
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
                  <td className="mono" style={{ color: 'var(--cyan-bright)' }}>{c.key}</td>
                  <td>
                    <input
                      className="input"
                      style={{ width: '100%' }}
                      value={c.title}
                      onChange={(e) => {
                        const copy = excelCols.map((x, idx) => (idx === i ? { ...x, title: e.target.value } : x));
                        onSaveExcel(excelPreset, excelPresets, copy);
                      }}
                    />
                  </td>
                  <td style={{ textAlign: 'center' }}>
                    <button
                      className="btn btn-xs"
                      onClick={() => {
                        onSaveExcel(excelPreset, excelPresets, excelCols);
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
          <table className="data-table mono">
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
              {runs.map((r, idx) => (
                <tr key={`${r.ts}-${idx}`}>
                  <td className="card-sub">{r.ts}</td>
                  <td>{r.cachedLabel}</td>
                  <td className="card-sub">{r.num}</td>
                  <td>{r.balStart} → {r.balEnd}</td>
                  <td className="act"><span className="pill pill-emerald">{r.status}</span></td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </div>
    </>
  );
}
