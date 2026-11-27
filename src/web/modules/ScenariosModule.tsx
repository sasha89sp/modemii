import { useState } from 'react';
import { ArrowDown, ArrowUp, Download, Play, Plus, RefreshCw, SlidersHorizontal, Trash2 } from 'lucide-react';
import { DEFAULT_EXCEL_COLUMNS } from '../initialState';
import { useStudio } from '../store';
import type { ScenarioStepType } from '../types';

const STEP_TYPES: { type: ScenarioStepType; label: string; defaultParam: string }[] = [
  { type: 'detect_number', label: 'Определить свой номер (USSD)', defaultParam: '*111*0887#' },
  { type: 'ussd_query', label: 'Произвольный USSD', defaultParam: '*102#' },
  { type: 'check_balance', label: 'Проверка баланса + ожидание SMS', defaultParam: '*100#' },
  { type: 'send_sms', label: 'Отправка SMS (проверка порога)', defaultParam: '+79281112233' },
  { type: 'pause', label: 'Пауза', defaultParam: '5 сек' },
  { type: 'voice_call', label: 'Голосовой вызов + WAV/DTMF таймлайн', defaultParam: '+78002500890' },
  { type: 'send_dtmf', label: 'Отправка DTMF', defaultParam: '1#' },
];

export function ScenariosModule() {
  const {
    scenarios,
    setScenarios,
    scenarioRunning,
    scenarioLiveLog,
    scenarioRuns,
    runSingleScenario,
    excelColumns,
    setExcelColumns,
    rebuildExcel,
    notify,
  } = useStudio();

  const [selectedId, setSelectedId] = useState(scenarios[0]?.id ?? 'sc1');
  const [showColEditor, setShowColEditor] = useState(false);
  const [newStepType, setNewStepType] = useState<ScenarioStepType>('pause');
  const [newStepParam, setNewStepParam] = useState('5 сек');

  const current = scenarios.find((s) => s.id === selectedId) ?? scenarios[0];
  const visibleCols = excelColumns.filter((c) => c.enabled);

  const addStep = () => {
    const meta = STEP_TYPES.find((t) => t.type === newStepType) ?? STEP_TYPES[0];
    setScenarios((prev) =>
      prev.map((sc) =>
        sc.id === current.id
          ? {
              ...sc,
              steps: [
                ...sc.steps,
                { id: `st_${Date.now()}`, type: newStepType, label: meta.label, param: newStepParam || meta.defaultParam },
              ],
            }
          : sc
      )
    );
  };

  const removeStep = (stepId: string) => {
    setScenarios((prev) =>
      prev.map((sc) => (sc.id === current.id ? { ...sc, steps: sc.steps.filter((s) => s.id !== stepId) } : sc))
    );
  };

  const moveStep = (idx: number, dir: -1 | 1) => {
    setScenarios((prev) =>
      prev.map((sc) => {
        if (sc.id !== current.id) return sc;
        const target = idx + dir;
        if (target < 0 || target >= sc.steps.length) return sc;
        const next = [...sc.steps];
        [next[idx], next[target]] = [next[target], next[idx]];
        return { ...sc, steps: next };
      })
    );
  };

  const downloadCsv = () => {
    const headers = visibleCols.map((c) => c.header).join(';');
    const lines = scenarioRuns.map((row) => visibleCols.map((c) => String(row[c.key])).join(';'));
    const blob = new Blob(['\uFEFF' + [headers, ...lines].join('\n')], { type: 'text/csv;charset=utf-8;' });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = 'scenario_results.csv';
    a.click();
    URL.revokeObjectURL(url);
    notify('Экспорт scenario_results.csv выполнен');
  };

  return (
    <div className="space-y-4">
      {/* Scenario header + runner */}
      <div className="p-4 rounded-lg bg-white dark:bg-[#2b2b2b] border border-[#e5e5e5] dark:border-[#383838] space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex flex-wrap items-center gap-2">
            <select
              value={current.id}
              onChange={(e) => setSelectedId(e.target.value)}
              className="px-2.5 py-1.5 text-xs font-semibold rounded-md bg-[#f3f3f3] dark:bg-[#1c1c1c] border border-[#e5e5e5] dark:border-[#383838]"
            >
              {scenarios.map((s) => (
                <option key={s.id} value={s.id}>
                  {s.name}
                </option>
              ))}
            </select>
            <span className="text-xs text-neutral-500 dark:text-neutral-400">
              Фильтр: {current.operatorFilter} · Автозапуск: {current.autoRun ? 'Вкл' : 'Выкл'} · Ошибка:{' '}
              {current.errorPolicy === 'stop' ? 'Стоп' : 'Продолжить'}
            </span>
          </div>

          <button
            type="button"
            disabled={scenarioRunning}
            onClick={() => runSingleScenario(current.id)}
            className="inline-flex items-center gap-1.5 px-3.5 py-1.5 rounded-md text-xs font-medium bg-[#0078d4] hover:bg-[#1084d8] text-white disabled:opacity-60 whitespace-nowrap"
          >
            <Play className="w-3.5 h-3.5" />
            <span>{scenarioRunning ? 'Выполняется...' : 'Запустить сценарий'}</span>
          </button>
        </div>

        {/* Steps list */}
        <div className="divide-y divide-[#e5e5e5] dark:divide-[#383838] border border-[#e5e5e5] dark:border-[#383838] rounded-md">
          {current.steps.map((st, idx) => (
            <div key={st.id} className="px-3 py-2 flex items-center justify-between gap-2 text-xs">
              <div className="min-w-0">
                <span className="font-mono text-neutral-400 mr-2">{idx + 1}.</span>
                <span className="font-medium">{st.label}</span>
                <span className="font-mono text-neutral-500 dark:text-neutral-400 ml-2">{st.param}</span>
                {st.extra && <span className="text-[11px] text-neutral-500 ml-2">· {st.extra}</span>}
              </div>
              <div className="flex items-center gap-1 shrink-0">
                <button
                  type="button"
                  onClick={() => moveStep(idx, -1)}
                  className="p-1 rounded hover:bg-neutral-200 dark:hover:bg-[#383838]"
                >
                  <ArrowUp className="w-3 h-3" />
                </button>
                <button
                  type="button"
                  onClick={() => moveStep(idx, 1)}
                  className="p-1 rounded hover:bg-neutral-200 dark:hover:bg-[#383838]"
                >
                  <ArrowDown className="w-3 h-3" />
                </button>
                <button
                  type="button"
                  onClick={() => removeStep(st.id)}
                  className="p-1 rounded text-neutral-400 hover:text-rose-500"
                >
                  <Trash2 className="w-3.5 h-3.5" />
                </button>
              </div>
            </div>
          ))}
        </div>

        {/* Add step */}
        <div className="flex flex-wrap items-center gap-2">
          <select
            value={newStepType}
            onChange={(e) => {
              const t = e.target.value as ScenarioStepType;
              setNewStepType(t);
              setNewStepParam(STEP_TYPES.find((x) => x.type === t)?.defaultParam ?? '');
            }}
            className="px-2.5 py-1.5 text-xs rounded-md bg-[#f3f3f3] dark:bg-[#1c1c1c] border border-[#e5e5e5] dark:border-[#383838]"
          >
            {STEP_TYPES.map((t) => (
              <option key={t.type} value={t.type}>
                {t.label}
              </option>
            ))}
          </select>
          <input
            type="text"
            value={newStepParam}
            onChange={(e) => setNewStepParam(e.target.value)}
            placeholder="Параметр шага"
            className="flex-1 min-w-[140px] px-2.5 py-1.5 text-xs font-mono rounded-md bg-[#f3f3f3] dark:bg-[#1c1c1c] border border-[#e5e5e5] dark:border-[#383838]"
          />
          <button
            type="button"
            onClick={addStep}
            className="inline-flex items-center gap-1 px-3 py-1.5 rounded-md text-xs font-medium border border-[#e5e5e5] dark:border-[#383838] hover:bg-neutral-100 dark:hover:bg-[#333333]"
          >
            <Plus className="w-3.5 h-3.5" /> Добавить шаг
          </button>
        </div>

        <div className="p-2.5 rounded-md bg-[#161616] text-neutral-300 font-mono text-[11px] space-y-0.5 max-h-24 overflow-y-auto">
          {scenarioLiveLog.map((l, i) => (
            <div key={i}>{l}</div>
          ))}
        </div>
      </div>

      {/* Excel results & column configurator */}
      <div className="p-4 rounded-lg bg-white dark:bg-[#2b2b2b] border border-[#e5e5e5] dark:border-[#383838] space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div>
            <h3 className="text-xs font-semibold">Таблица результатов (UserData/Excel/scenario_results.xlsx)</h3>
            <p className="text-[11px] text-neutral-500 dark:text-neutral-400">
              Лист «Результаты» · Автосверка баланса · Защита от блокировки Excel
            </p>
          </div>
          <div className="flex flex-wrap items-center gap-1.5">
            <button
              type="button"
              onClick={() => setShowColEditor((v) => !v)}
              className="inline-flex items-center gap-1 px-2.5 py-1.5 rounded-md text-xs border border-[#e5e5e5] dark:border-[#383838] hover:bg-neutral-100 dark:hover:bg-[#333333]"
            >
              <SlidersHorizontal className="w-3.5 h-3.5" /> Колонки
            </button>
            <button
              type="button"
              onClick={rebuildExcel}
              className="inline-flex items-center gap-1 px-2.5 py-1.5 rounded-md text-xs border border-[#e5e5e5] dark:border-[#383838] hover:bg-neutral-100 dark:hover:bg-[#333333]"
            >
              <RefreshCw className="w-3.5 h-3.5" /> Пересобрать из SQLite
            </button>
            <button
              type="button"
              onClick={downloadCsv}
              className="inline-flex items-center gap-1 px-2.5 py-1.5 rounded-md text-xs bg-[#0078d4] hover:bg-[#1084d8] text-white"
            >
              <Download className="w-3.5 h-3.5" /> Скачать CSV
            </button>
          </div>
        </div>

        {showColEditor && (
          <div className="p-3 rounded-md bg-[#f3f3f3] dark:bg-[#242424] border border-[#e5e5e5] dark:border-[#383838] space-y-2">
            <div className="flex items-center justify-between text-xs">
              <span className="font-semibold">Конструктор колонок Excel</span>
              <button
                type="button"
                onClick={() => setExcelColumns(DEFAULT_EXCEL_COLUMNS)}
                className="text-[#0078d4] dark:text-sky-400 hover:underline"
              >
                Сбросить к стандарту
              </button>
            </div>
            <div className="flex flex-wrap gap-2">
              {excelColumns.map((col, i) => (
                <label
                  key={col.key}
                  className="inline-flex items-center gap-1.5 px-2 py-1 rounded bg-white dark:bg-[#2b2b2b] border border-[#e5e5e5] dark:border-[#383838] text-xs cursor-pointer"
                >
                  <input
                    type="checkbox"
                    checked={col.enabled}
                    onChange={() =>
                      setExcelColumns((prev) => prev.map((c, idx) => (idx === i ? { ...c, enabled: !c.enabled } : c)))
                    }
                    className="accent-[#0078d4]"
                  />
                  <span>{col.header}</span>
                </label>
              ))}
            </div>
          </div>
        )}

        <div className="overflow-x-auto rounded-md border border-[#e5e5e5] dark:border-[#383838]">
          <table className="w-full text-left text-xs">
            <thead className="bg-[#f3f3f3] dark:bg-[#242424] text-neutral-500 dark:text-neutral-400 border-b border-[#e5e5e5] dark:border-[#383838]">
              <tr>
                {visibleCols.map((c) => (
                  <th key={c.key} className="p-2.5 whitespace-nowrap">
                    {c.header}
                  </th>
                ))}
              </tr>
            </thead>
            <tbody className="divide-y divide-[#e5e5e5] dark:divide-[#383838]">
              {scenarioRuns.map((row) => (
                <tr key={row.id} className="hover:bg-neutral-50 dark:hover:bg-[#313131]">
                  {visibleCols.map((c) => {
                    const val = row[c.key];
                    if (c.key === 'status') {
                      return (
                        <td key={c.key} className="p-2.5 font-semibold whitespace-nowrap">
                          <span
                            className={
                              val === 'СОВПАЛ'
                                ? 'text-emerald-600 dark:text-emerald-400'
                                : 'text-rose-600 dark:text-rose-400'
                            }
                          >
                            {val}
                          </span>
                        </td>
                      );
                    }
                    if (c.key === 'balStart' || c.key === 'balEnd' || c.key === 'diff') {
                      return (
                        <td key={c.key} className="p-2.5 font-mono tabular-nums whitespace-nowrap">
                          {Number(val).toFixed(2)} ₽
                        </td>
                      );
                    }
                    return (
                      <td key={c.key} className="p-2.5 font-mono tabular-nums whitespace-nowrap">
                        {String(val)}
                      </td>
                    );
                  })}
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </div>
    </div>
  );
}
