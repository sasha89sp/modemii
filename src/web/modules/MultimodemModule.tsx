import { useState } from 'react';
import { Play, Square } from 'lucide-react';
import { useStudio } from '../store';

export function MultimodemModule() {
  const {
    modems,
    activeModemId,
    setActiveModemId,
    renameModem,
    toggleModemBatch,
    batchRunning,
    batchMode,
    setBatchMode,
    batchDelaySec,
    setBatchDelaySec,
    scenarios,
    runBatchScenario,
    stopBatchScenario,
  } = useStudio();

  const [selectedScenarioId, setSelectedScenarioId] = useState(scenarios[0]?.id ?? 'sc1');
  const [editingId, setEditingId] = useState<string | null>(null);
  const [editValue, setEditValue] = useState('');

  return (
    <div className="space-y-4">
      {/* Batch execution toolbar */}
      <div className="p-3.5 rounded-lg bg-white dark:bg-[#2b2b2b] border border-[#e5e5e5] dark:border-[#383838] flex flex-wrap items-center justify-between gap-3">
        <div>
          <h3 className="text-sm font-semibold">Центр управления модемами (Multi-Modem)</h3>
          <p className="text-xs text-neutral-500 dark:text-neutral-400">
            Клик по модему делает его активным во всех вкладках · Общая база SQLite и Excel
          </p>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <select
            value={selectedScenarioId}
            onChange={(e) => setSelectedScenarioId(e.target.value)}
            className="px-2.5 py-1.5 rounded-md text-xs bg-[#f3f3f3] dark:bg-[#1c1c1c] border border-[#e5e5e5] dark:border-[#383838]"
          >
            {scenarios.map((s) => (
              <option key={s.id} value={s.id}>
                {s.name}
              </option>
            ))}
          </select>

          <div className="flex items-center p-0.5 rounded-md bg-[#f3f3f3] dark:bg-[#1c1c1c] border border-[#e5e5e5] dark:border-[#383838]">
            <button
              type="button"
              onClick={() => setBatchMode('parallel')}
              className={`px-2.5 py-1 rounded text-xs font-medium whitespace-nowrap ${
                batchMode === 'parallel' ? 'bg-white dark:bg-[#2b2b2b] shadow-sm' : 'text-neutral-500'
              }`}
            >
              Параллельно
            </button>
            <button
              type="button"
              onClick={() => setBatchMode('sequential')}
              className={`px-2.5 py-1 rounded text-xs font-medium whitespace-nowrap ${
                batchMode === 'sequential' ? 'bg-white dark:bg-[#2b2b2b] shadow-sm' : 'text-neutral-500'
              }`}
            >
              По очереди
            </button>
          </div>

          {batchMode === 'sequential' && (
            <label className="flex items-center gap-1.5 text-xs text-neutral-500">
              Пауза (с):
              <input
                type="number"
                min={1}
                max={60}
                value={batchDelaySec}
                onChange={(e) => setBatchDelaySec(Number(e.target.value) || 1)}
                className="w-14 px-2 py-1 rounded-md text-xs font-mono tabular-nums bg-[#f3f3f3] dark:bg-[#1c1c1c] border border-[#e5e5e5] dark:border-[#383838]"
              />
            </label>
          )}

          {batchRunning ? (
            <button
              type="button"
              onClick={stopBatchScenario}
              className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-md text-xs font-medium bg-rose-600 hover:bg-rose-700 text-white whitespace-nowrap"
            >
              <Square className="w-3.5 h-3.5" />
              <span>Остановить</span>
            </button>
          ) : (
            <button
              type="button"
              onClick={() => runBatchScenario(selectedScenarioId)}
              className="inline-flex items-center gap-1.5 px-3.5 py-1.5 rounded-md text-xs font-medium bg-[#0078d4] hover:bg-[#1084d8] text-white whitespace-nowrap"
            >
              <Play className="w-3.5 h-3.5" />
              <span>Запустить на выбранных</span>
            </button>
          )}
        </div>
      </div>

      {/* Connected Modems Table */}
      <div className="overflow-x-auto rounded-lg border border-[#e5e5e5] dark:border-[#383838] bg-white dark:bg-[#2b2b2b]">
        <table className="w-full text-left text-xs">
          <thead className="bg-[#f3f3f3] dark:bg-[#242424] text-neutral-500 dark:text-neutral-400 border-b border-[#e5e5e5] dark:border-[#383838]">
            <tr>
              <th className="p-2.5 w-8">Выбор</th>
              <th className="p-2.5">Метка и порты</th>
              <th className="p-2.5">IMEI / IMSI</th>
              <th className="p-2.5">Оператор и сеть</th>
              <th className="p-2.5 text-right">Сигнал</th>
              <th className="p-2.5 text-right">Баланс</th>
              <th className="p-2.5">Состояние</th>
            </tr>
          </thead>
          <tbody className="divide-y divide-[#e5e5e5] dark:divide-[#383838]">
            {modems.map((mod) => {
              const isActive = mod.id === activeModemId;
              return (
                <tr
                  key={mod.id}
                  onClick={() => setActiveModemId(mod.id)}
                  className={`cursor-pointer transition-colors ${
                    isActive
                      ? 'bg-[#0078d4]/10'
                      : 'hover:bg-neutral-50 dark:hover:bg-[#313131]'
                  }`}
                >
                  <td className="p-2.5" onClick={(e) => e.stopPropagation()}>
                    <input
                      type="checkbox"
                      checked={mod.selectedForBatch}
                      disabled={!mod.simReady}
                      onChange={() => toggleModemBatch(mod.id)}
                      className="rounded accent-[#0078d4]"
                    />
                  </td>
                  <td className="p-2.5">
                    <div className="flex items-center gap-2">
                      {editingId === mod.id ? (
                        <input
                          type="text"
                          value={editValue}
                          autoFocus
                          onClick={(e) => e.stopPropagation()}
                          onChange={(e) => setEditValue(e.target.value)}
                          onBlur={() => {
                            if (editValue.trim()) renameModem(mod.id, editValue.trim());
                            setEditingId(null);
                          }}
                          onKeyDown={(e) => {
                            if (e.key === 'Enter') {
                              if (editValue.trim()) renameModem(mod.id, editValue.trim());
                              setEditingId(null);
                            }
                          }}
                          className="w-28 px-1.5 py-0.5 rounded bg-[#f3f3f3] dark:bg-[#1c1c1c] border border-[#0078d4] text-xs"
                        />
                      ) : (
                        <span
                          className="font-semibold hover:underline"
                          title="Двойной клик для переименования метки"
                          onDoubleClick={(e) => {
                            e.stopPropagation();
                            setEditingId(mod.id);
                            setEditValue(mod.label);
                          }}
                        >
                          {mod.label}
                        </span>
                      )}
                      {isActive && (
                        <span className="text-[11px] font-medium text-[#0078d4] dark:text-sky-400">
                          · Активный
                        </span>
                      )}
                    </div>
                    <div className="font-mono text-[11px] text-neutral-500 dark:text-neutral-400">
                      AT: {mod.portAt} · PCM: {mod.portAudio} · RAS: {mod.portRas}
                    </div>
                  </td>
                  <td className="p-2.5 font-mono text-[11px] tabular-nums">
                    <div>{mod.imei}</div>
                    <div className="text-neutral-500 dark:text-neutral-400">{mod.imsi}</div>
                  </td>
                  <td className="p-2.5">
                    <div>{mod.operator}</div>
                    <div className="text-[11px] text-neutral-500 dark:text-neutral-400">{mod.networkType}</div>
                  </td>
                  <td className="p-2.5 text-right font-mono tabular-nums">
                    <div>{mod.signalPercent}%</div>
                    <div className="text-[11px] text-neutral-500 dark:text-neutral-400">{mod.signalDbm} dBm</div>
                  </td>
                  <td className="p-2.5 text-right font-mono font-semibold tabular-nums">{mod.balance}</td>
                  <td className="p-2.5 min-w-[150px]">
                    <div
                      className={`text-xs font-medium ${
                        mod.simReady ? 'text-emerald-600 dark:text-emerald-400' : 'text-rose-600 dark:text-rose-400'
                      }`}
                    >
                      {mod.statusText}
                    </div>
                    {mod.batchProgress > 0 && (
                      <div className="w-full h-1.5 bg-neutral-200 dark:bg-neutral-700 rounded-full mt-1.5 overflow-hidden">
                        <div
                          className="h-full bg-[#0078d4] transition-all duration-300"
                          style={{ width: `${mod.batchProgress}%` }}
                        />
                      </div>
                    )}
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </div>
    </div>
  );
}
