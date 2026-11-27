import { useState } from 'react';
import { Play, Plus, Send, Square, Trash2, XCircle } from 'lucide-react';
import { useStudio } from '../store';

export function UssdModule() {
  const {
    ussdList,
    ussdLog,
    ussdBatchRunning,
    sendUssd,
    closeUssdSession,
    addSavedUssd,
    deleteSavedUssd,
    toggleUssdBatchCheck,
    runUssdBatch,
    stopUssdBatch,
    setNetMode,
  } = useStudio();

  const [code, setCode] = useState('*100#');
  const [dcs, setDcs] = useState<'15' | '72'>('15');
  const [newName, setNewName] = useState('');
  const [newCode, setNewCode] = useState('');
  const [pauseSec, setPauseSec] = useState(3);
  const [repeats, setRepeats] = useState(1);

  return (
    <div className="space-y-4">
      {/* Manual USSD */}
      <div className="p-4 rounded-lg bg-white dark:bg-[#2b2b2b] border border-[#e5e5e5] dark:border-[#383838] space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <h3 className="text-xs font-semibold">Ручной USSD-запрос и интерактивные меню</h3>
          <div className="flex items-center gap-1.5 text-xs">
            <span className="text-neutral-500 dark:text-neutral-400">При no network service:</span>
            <button
              type="button"
              onClick={() => setNetMode('auto')}
              className="px-2 py-1 rounded border border-[#e5e5e5] dark:border-[#383838] hover:bg-neutral-100 dark:hover:bg-[#333333]"
            >
              Авто 2G/3G CS+PS
            </button>
            <button
              type="button"
              onClick={() => setNetMode('2g_only')}
              className="px-2 py-1 rounded border border-[#e5e5e5] dark:border-[#383838] hover:bg-neutral-100 dark:hover:bg-[#333333]"
            >
              Только 2G CS+PS
            </button>
          </div>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <input
            type="text"
            value={code}
            onChange={(e) => setCode(e.target.value)}
            onKeyDown={(e) => e.key === 'Enter' && sendUssd(code, dcs)}
            placeholder="*100# или ответ пункта меню (1)"
            className="flex-1 min-w-[160px] px-3 py-1.5 text-xs font-mono rounded-md bg-[#f3f3f3] dark:bg-[#1c1c1c] border border-[#e5e5e5] dark:border-[#383838]"
          />
          <select
            value={dcs}
            onChange={(e) => setDcs(e.target.value as '15' | '72')}
            className="px-2.5 py-1.5 text-xs rounded-md bg-[#f3f3f3] dark:bg-[#1c1c1c] border border-[#e5e5e5] dark:border-[#383838]"
          >
            <option value="15">DCS 15 (GSM 7-bit PDU + fallback)</option>
            <option value="72">DCS 72 (UCS-2)</option>
          </select>
          <button
            type="button"
            onClick={() => sendUssd(code, dcs)}
            className="inline-flex items-center gap-1.5 px-3.5 py-1.5 rounded-md text-xs font-medium bg-[#0078d4] hover:bg-[#1084d8] text-white whitespace-nowrap"
          >
            <Send className="w-3.5 h-3.5" />
            <span>Отправить</span>
          </button>
          <button
            type="button"
            onClick={closeUssdSession}
            className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-md text-xs font-medium border border-[#e5e5e5] dark:border-[#383838] hover:bg-neutral-100 dark:hover:bg-[#333333] whitespace-nowrap"
          >
            <XCircle className="w-3.5 h-3.5" />
            <span>Закрыть (CUSD=2)</span>
          </button>
        </div>

        <div className="p-3 rounded-md bg-[#161616] text-emerald-400 font-mono text-xs space-y-1 max-h-40 overflow-y-auto">
          {ussdLog.map((line, i) => (
            <div key={i}>{line}</div>
          ))}
        </div>
      </div>

      {/* Saved commands & Batch runner */}
      <div className="p-4 rounded-lg bg-white dark:bg-[#2b2b2b] border border-[#e5e5e5] dark:border-[#383838] space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <h3 className="text-xs font-semibold">Сохранённые команды и пакетный запуск</h3>
          <div className="flex flex-wrap items-center gap-2 text-xs">
            <label className="flex items-center gap-1 text-neutral-500">
              Пауза (с):
              <input
                type="number"
                min={1}
                value={pauseSec}
                onChange={(e) => setPauseSec(Number(e.target.value) || 1)}
                className="w-12 px-1.5 py-1 rounded bg-[#f3f3f3] dark:bg-[#1c1c1c] border border-[#e5e5e5] dark:border-[#383838] font-mono tabular-nums"
              />
            </label>
            <label className="flex items-center gap-1 text-neutral-500">
              Повторы:
              <input
                type="number"
                min={1}
                value={repeats}
                onChange={(e) => setRepeats(Number(e.target.value) || 1)}
                className="w-12 px-1.5 py-1 rounded bg-[#f3f3f3] dark:bg-[#1c1c1c] border border-[#e5e5e5] dark:border-[#383838] font-mono tabular-nums"
              />
            </label>
            {ussdBatchRunning ? (
              <button
                type="button"
                onClick={stopUssdBatch}
                className="inline-flex items-center gap-1 px-3 py-1.5 rounded-md bg-rose-600 text-white font-medium"
              >
                <Square className="w-3.5 h-3.5" /> Стоп
              </button>
            ) : (
              <button
                type="button"
                onClick={() => runUssdBatch(pauseSec, repeats)}
                className="inline-flex items-center gap-1 px-3 py-1.5 rounded-md bg-[#0078d4] hover:bg-[#1084d8] text-white font-medium"
              >
                <Play className="w-3.5 h-3.5" /> Пакетный запуск
              </button>
            )}
          </div>
        </div>

        <div className="divide-y divide-[#e5e5e5] dark:divide-[#383838] border border-[#e5e5e5] dark:border-[#383838] rounded-md">
          {ussdList.map((u) => (
            <div key={u.id} className="px-3 py-2 flex items-center justify-between gap-2 text-xs">
              <div className="flex items-center gap-2.5 min-w-0">
                <input
                  type="checkbox"
                  checked={u.selectedForBatch}
                  onChange={() => toggleUssdBatchCheck(u.id)}
                  className="accent-[#0078d4]"
                />
                <span className="font-medium truncate">{u.name}</span>
                <span className="font-mono text-neutral-500 dark:text-neutral-400">
                  {u.code} · DCS {u.dcs}
                </span>
              </div>
              <div className="flex items-center gap-1.5 shrink-0">
                <button
                  type="button"
                  onClick={() => {
                    setCode(u.code);
                    setDcs(u.dcs);
                    sendUssd(u.code, u.dcs);
                  }}
                  className="px-2.5 py-1 rounded border border-[#e5e5e5] dark:border-[#383838] hover:bg-neutral-100 dark:hover:bg-[#333333]"
                >
                  Выполнить
                </button>
                <button
                  type="button"
                  onClick={() => deleteSavedUssd(u.id)}
                  aria-label="Удалить команду"
                  className="p-1 rounded text-neutral-500 hover:text-rose-500"
                >
                  <Trash2 className="w-3.5 h-3.5" />
                </button>
              </div>
            </div>
          ))}
        </div>

        <div className="flex flex-wrap items-center gap-2 pt-1">
          <input
            type="text"
            value={newName}
            onChange={(e) => setNewName(e.target.value)}
            placeholder="Название команды"
            className="flex-1 min-w-[140px] px-2.5 py-1.5 text-xs rounded-md bg-[#f3f3f3] dark:bg-[#1c1c1c] border border-[#e5e5e5] dark:border-[#383838]"
          />
          <input
            type="text"
            value={newCode}
            onChange={(e) => setNewCode(e.target.value)}
            placeholder="*105#"
            className="w-28 px-2.5 py-1.5 text-xs font-mono rounded-md bg-[#f3f3f3] dark:bg-[#1c1c1c] border border-[#e5e5e5] dark:border-[#383838]"
          />
          <button
            type="button"
            onClick={() => {
              addSavedUssd(newName, newCode, dcs);
              setNewName('');
              setNewCode('');
            }}
            className="inline-flex items-center gap-1 px-3 py-1.5 rounded-md text-xs font-medium border border-[#e5e5e5] dark:border-[#383838] hover:bg-neutral-100 dark:hover:bg-[#333333]"
          >
            <Plus className="w-3.5 h-3.5" /> Добавить
          </button>
        </div>
      </div>
    </div>
  );
}
