import { useState } from 'react';
import { Download, Send, Trash2 } from 'lucide-react';
import { useStudio } from '../store';
import type { LogLevel } from '../types';

const QUICK_AT = [
  'ATI',
  'AT+CPIN?',
  'AT+CSQ',
  'AT+CREG?',
  'AT+COPS?',
  'AT^SYSINFO',
  'AT+CNMI?',
  'AT+CPMS?',
  'AT^CARDLOCK?',
];

const LEVELS: ('ALL' | LogLevel)[] = ['ALL', 'TX', 'RX', 'INFO', 'WARN', 'ERR', 'DIAG'];

export function TerminalModule() {
  const { operations, systemLog, sendAtCommand, clearSystemLog, notify } = useStudio();
  const [subTab, setSubTab] = useState<'at' | 'ops' | 'syslog'>('at');
  const [atInput, setAtInput] = useState('');
  const [levelFilter, setLevelFilter] = useState<'ALL' | LogLevel>('ALL');

  const filteredLog = systemLog.filter((l) => (levelFilter === 'ALL' ? true : l.level === levelFilter));

  const exportOpsCsv = () => {
    const rows = ['Время;Модем;Действие;Результат', ...operations.map((o) => `${o.time};${o.modemLabel};${o.action};${o.result}`)];
    const blob = new Blob(['\uFEFF' + rows.join('\n')], { type: 'text/csv;charset=utf-8;' });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = 'operations_history.csv';
    a.click();
    URL.revokeObjectURL(url);
    notify('История операций экспортирована в CSV');
  };

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex items-center gap-1 p-1 rounded-lg bg-[#e9e9e9] dark:bg-[#242424] border border-[#e5e5e5] dark:border-[#383838]">
          {(
            [
              ['at', 'AT-терминал'],
              ['ops', 'История операций (SQLite)'],
              ['syslog', 'Системный журнал'],
            ] as const
          ).map(([id, label]) => (
            <button
              key={id}
              type="button"
              onClick={() => setSubTab(id)}
              className={`px-3 py-1.5 text-xs font-medium rounded-md whitespace-nowrap ${
                subTab === id ? 'bg-white dark:bg-[#2b2b2b] shadow-sm' : 'text-neutral-500'
              }`}
            >
              {label}
            </button>
          ))}
        </div>

        {subTab === 'ops' && (
          <button
            type="button"
            onClick={exportOpsCsv}
            className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-md text-xs font-medium bg-[#0078d4] hover:bg-[#1084d8] text-white"
          >
            <Download className="w-3.5 h-3.5" /> Экспорт CSV (UserData/Exports/)
          </button>
        )}
        {subTab === 'syslog' && (
          <button
            type="button"
            onClick={clearSystemLog}
            className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-md text-xs font-medium border border-[#e5e5e5] dark:border-[#383838] hover:bg-neutral-100 dark:hover:bg-[#333333]"
          >
            <Trash2 className="w-3.5 h-3.5" /> Очистить журнал
          </button>
        )}
      </div>

      {subTab === 'at' && (
        <div className="p-4 rounded-lg bg-white dark:bg-[#2b2b2b] border border-[#e5e5e5] dark:border-[#383838] space-y-3">
          <div className="flex flex-wrap gap-1.5">
            {QUICK_AT.map((cmd) => (
              <button
                key={cmd}
                type="button"
                onClick={() => sendAtCommand(cmd)}
                className="px-2.5 py-1 rounded-md text-xs font-mono bg-[#f3f3f3] dark:bg-[#242424] hover:bg-[#0078d4] hover:text-white border border-[#e5e5e5] dark:border-[#383838] transition-colors"
              >
                {cmd}
              </button>
            ))}
          </div>

          <div className="flex items-center gap-2">
            <input
              type="text"
              value={atInput}
              onChange={(e) => setAtInput(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === 'Enter') {
                  sendAtCommand(atInput);
                  setAtInput('');
                }
              }}
              placeholder="Введите AT-команду (например AT+CGMR)..."
              className="flex-1 px-3 py-1.5 text-xs font-mono rounded-md bg-[#f3f3f3] dark:bg-[#1c1c1c] border border-[#e5e5e5] dark:border-[#383838]"
            />
            <button
              type="button"
              onClick={() => {
                sendAtCommand(atInput);
                setAtInput('');
              }}
              className="inline-flex items-center gap-1.5 px-3.5 py-1.5 rounded-md text-xs font-medium bg-[#0078d4] hover:bg-[#1084d8] text-white"
            >
              <Send className="w-3.5 h-3.5" /> Отправить
            </button>
          </div>

          <div className="p-3 rounded-md bg-[#161616] text-sky-300 font-mono text-xs space-y-1 max-h-64 overflow-y-auto">
            {systemLog
              .filter((l) => l.level === 'TX' || l.level === 'RX')
              .map((l) => (
                <div key={l.id} className={l.level === 'TX' ? 'text-amber-300' : 'text-emerald-400'}>
                  [{l.time}] [{l.modemLabel}] {l.level}: {l.message}
                </div>
              ))}
          </div>
        </div>
      )}

      {subTab === 'ops' && (
        <div className="overflow-x-auto rounded-lg border border-[#e5e5e5] dark:border-[#383838] bg-white dark:bg-[#2b2b2b]">
          <table className="w-full text-left text-xs">
            <thead className="bg-[#f3f3f3] dark:bg-[#242424] text-neutral-500 border-b border-[#e5e5e5] dark:border-[#383838]">
              <tr>
                <th className="p-2.5">Время</th>
                <th className="p-2.5">Модем</th>
                <th className="p-2.5">Операция</th>
                <th className="p-2.5">Результат</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-[#e5e5e5] dark:divide-[#383838]">
              {operations.map((o) => (
                <tr key={o.id}>
                  <td className="p-2.5 font-mono tabular-nums whitespace-nowrap">{o.time}</td>
                  <td className="p-2.5 whitespace-nowrap">{o.modemLabel}</td>
                  <td className="p-2.5 font-medium">{o.action}</td>
                  <td className="p-2.5 text-neutral-500 dark:text-neutral-400">{o.result}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}

      {subTab === 'syslog' && (
        <div className="p-4 rounded-lg bg-white dark:bg-[#2b2b2b] border border-[#e5e5e5] dark:border-[#383838] space-y-3">
          <div className="flex flex-wrap gap-1.5">
            {LEVELS.map((lv) => (
              <button
                key={lv}
                type="button"
                onClick={() => setLevelFilter(lv)}
                className={`px-2.5 py-1 rounded text-xs font-mono border ${
                  levelFilter === lv
                    ? 'bg-[#0078d4] text-white border-[#0078d4]'
                    : 'border-[#e5e5e5] dark:border-[#383838]'
                }`}
              >
                {lv}
              </button>
            ))}
          </div>
          <div className="p-3 rounded-md bg-[#161616] text-neutral-200 font-mono text-xs space-y-1 max-h-64 overflow-y-auto">
            {filteredLog.length === 0 ? (
              <div className="text-neutral-500">Записей нет</div>
            ) : (
              filteredLog.map((l) => (
                <div key={l.id}>
                  <span className="text-neutral-500">[{l.time}]</span>{' '}
                  <span
                    className={
                      l.level === 'ERR'
                        ? 'text-rose-400'
                        : l.level === 'WARN'
                        ? 'text-amber-400'
                        : l.level === 'TX'
                        ? 'text-sky-400'
                        : 'text-emerald-400'
                    }
                  >
                    {l.level}
                  </span>{' '}
                  <span className="text-neutral-400">({l.modemLabel})</span>: {l.message}
                </div>
              ))
            )}
          </div>
        </div>
      )}
    </div>
  );
}
