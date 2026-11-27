import { Copy, Download } from 'lucide-react';
import { APP_VERSION } from '../initialState';
import { useStudio } from '../store';

export function ProfilerModule() {
  const { profilerEnabled, setProfilerEnabled, profMetrics, subsystems, modems, notify } = useStudio();

  const buildReport = () => {
    const lines = [
      `=== Huawei E173 Studio v${APP_VERSION} — Диагностический отчёт ===`,
      `ОС: Windows 11 x64 (Portable UserData/)`,
      `Подключено модемов: ${modems.length}`,
      ...modems.map((m) => `  - ${m.label}: ${m.portAt}/${m.portAudio}/${m.portRas}, FW=${m.firmware}, IMEI=${m.imei}`),
      '',
      `Процесс: CPU=${profMetrics.cpuTotal}% (User ${profMetrics.cpuUser}%, Kernel ${profMetrics.cpuKernel}%, Peak ${profMetrics.cpuPeak}%)`,
      `RAM: Working Set=${profMetrics.ramWorkingSet} МБ, Private=${profMetrics.ramPrivate} МБ, Peak=${profMetrics.ramPeak} МБ`,
      `Win32: Handles=${profMetrics.handles}, GDI=${profMetrics.gdi}, USER=${profMetrics.userObj}`,
      '',
      'Подсистемы:',
      ...subsystems.map(
        (s) => `  - ${s.name}: calls=${s.calls}, avg=${s.avgMs}ms, max=${s.maxMs}ms, share=${s.sharePct}%, err=${s.errors}`
      ),
    ];
    return lines.join('\n');
  };

  const downloadReport = () => {
    const blob = new Blob([buildReport()], { type: 'text/plain;charset=utf-8;' });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = `diagnostic_report_v${APP_VERSION}.txt`;
    a.click();
    URL.revokeObjectURL(url);
    notify('Диагностический отчёт сохранён в .txt');
  };

  return (
    <div className="space-y-4">
      <div className="p-4 rounded-lg bg-white dark:bg-[#2b2b2b] border border-[#e5e5e5] dark:border-[#383838] flex flex-wrap items-center justify-between gap-3">
        <div>
          <h3 className="text-sm font-semibold">Профилировщик нагрузки Windows и диагностика</h3>
          <p className="text-xs text-neutral-500 dark:text-neutral-400">
            По умолчанию выключен — нулевая нагрузка на CPU и память в штатной работе
          </p>
        </div>
        <div className="flex flex-wrap items-center gap-2">
          <button
            type="button"
            onClick={() => setProfilerEnabled(!profilerEnabled)}
            className={`px-3.5 py-1.5 rounded-md text-xs font-medium whitespace-nowrap ${
              profilerEnabled
                ? 'bg-emerald-600 hover:bg-emerald-700 text-white'
                : 'bg-[#f3f3f3] dark:bg-[#242424] border border-[#e5e5e5] dark:border-[#383838]'
            }`}
          >
            {profilerEnabled ? 'Профилировщик: Включён' : 'Включить профилировщик'}
          </button>
          <button
            type="button"
            onClick={() => {
              navigator.clipboard?.writeText(buildReport());
              notify('Отчёт скопирован в буфер обмена');
            }}
            className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-md text-xs border border-[#e5e5e5] dark:border-[#383838] hover:bg-neutral-100 dark:hover:bg-[#333333]"
          >
            <Copy className="w-3.5 h-3.5" /> В буфер
          </button>
          <button
            type="button"
            onClick={downloadReport}
            className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-md text-xs bg-[#0078d4] hover:bg-[#1084d8] text-white"
          >
            <Download className="w-3.5 h-3.5" /> Экспорт .txt
          </button>
        </div>
      </div>

      {!profilerEnabled ? (
        <div className="p-8 rounded-lg bg-white dark:bg-[#2b2b2b] border border-[#e5e5e5] dark:border-[#383838] text-center space-y-2">
          <div className="text-sm font-semibold">Мониторинг нагрузки отключён</div>
          <p className="text-xs text-neutral-500 dark:text-neutral-400 max-w-md mx-auto">
            Включите профилировщик для замера CPU % (User / Kernel / Peak), Working Set RAM, Private Bytes, Win32 Handles,
            GDI/USER объектов и задержек каждой подсистемы.
          </p>
        </div>
      ) : (
        <>
          <div className="grid grid-cols-2 lg:grid-cols-4 gap-3">
            <div className="p-3.5 rounded-lg bg-white dark:bg-[#2b2b2b] border border-[#e5e5e5] dark:border-[#383838]">
              <div className="text-xs text-neutral-500">CPU процесса</div>
              <div className="text-base font-bold font-mono tabular-nums text-emerald-600 dark:text-emerald-400 mt-1">
                {profMetrics.cpuTotal}%
              </div>
              <div className="text-[11px] text-neutral-500 font-mono tabular-nums mt-0.5">
                User {profMetrics.cpuUser}% · Kernel {profMetrics.cpuKernel}% · Пик {profMetrics.cpuPeak}%
              </div>
            </div>

            <div className="p-3.5 rounded-lg bg-white dark:bg-[#2b2b2b] border border-[#e5e5e5] dark:border-[#383838]">
              <div className="text-xs text-neutral-500">RAM (Working Set)</div>
              <div className="text-base font-bold font-mono tabular-nums text-[#0078d4] dark:text-sky-400 mt-1">
                {profMetrics.ramWorkingSet} МБ
              </div>
              <div className="text-[11px] text-neutral-500 font-mono tabular-nums mt-0.5">
                Private {profMetrics.ramPrivate} МБ · Пик {profMetrics.ramPeak} МБ
              </div>
            </div>

            <div className="p-3.5 rounded-lg bg-white dark:bg-[#2b2b2b] border border-[#e5e5e5] dark:border-[#383838]">
              <div className="text-xs text-neutral-500">Win32 Handles / GDI</div>
              <div className="text-base font-bold font-mono tabular-nums text-amber-600 dark:text-amber-400 mt-1">
                {profMetrics.handles}
              </div>
              <div className="text-[11px] text-neutral-500 font-mono tabular-nums mt-0.5">
                GDI: {profMetrics.gdi} · USER: {profMetrics.userObj}
              </div>
            </div>

            <div className="p-3.5 rounded-lg bg-white dark:bg-[#2b2b2b] border border-[#e5e5e5] dark:border-[#383838]">
              <div className="text-xs text-neutral-500">Анализатор утечек</div>
              <div className="text-sm font-semibold text-emerald-600 dark:text-emerald-400 mt-1">Аномалий нет</div>
              <div className="text-[11px] text-neutral-500 mt-0.5">Рост Handles: 0/мин · Фризы UI: 0</div>
            </div>
          </div>

          <div className="overflow-x-auto rounded-lg border border-[#e5e5e5] dark:border-[#383838] bg-white dark:bg-[#2b2b2b]">
            <table className="w-full text-left text-xs">
              <thead className="bg-[#f3f3f3] dark:bg-[#242424] text-neutral-500 border-b border-[#e5e5e5] dark:border-[#383838]">
                <tr>
                  <th className="p-2.5">Подсистема</th>
                  <th className="p-2.5 text-right">Вызовы</th>
                  <th className="p-2.5 text-right">Среднее</th>
                  <th className="p-2.5 text-right">Макс.</th>
                  <th className="p-2.5 text-right">Доля</th>
                  <th className="p-2.5 text-right">Ошибки</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-[#e5e5e5] dark:divide-[#383838]">
                {subsystems.map((s) => (
                  <tr key={s.name}>
                    <td className="p-2.5 font-medium">{s.name}</td>
                    <td className="p-2.5 text-right font-mono tabular-nums">{s.calls}</td>
                    <td className="p-2.5 text-right font-mono tabular-nums">{s.avgMs} мс</td>
                    <td className="p-2.5 text-right font-mono tabular-nums">{s.maxMs} мс</td>
                    <td className="p-2.5 text-right font-mono tabular-nums">{s.sharePct}%</td>
                    <td className="p-2.5 text-right font-mono tabular-nums">{s.errors}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </>
      )}
    </div>
  );
}
