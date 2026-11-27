import { Bell, Moon, PhoneIncoming, Sun } from 'lucide-react';
import { APP_VERSION, BUILD_DATE, CHANGELOG_ENTRIES } from '../initialState';
import { useStudio } from '../store';

export function SettingsModule() {
  const {
    theme,
    toggleTheme,
    settings,
    setSettings,
    profilerEnabled,
    setProfilerEnabled,
    setIncomingCallPopup,
    setIncomingSmsPopup,
    notify,
  } = useStudio();

  return (
    <div className="space-y-4">
      <div className="grid grid-cols-1 lg:grid-cols-2 gap-3">
        {/* Portable, Tray & COM settings */}
        <div className="p-4 rounded-lg bg-white dark:bg-[#2b2b2b] border border-[#e5e5e5] dark:border-[#383838] space-y-3 text-xs">
          <div className="flex items-center justify-between">
            <h3 className="font-semibold">Портативность, COM и системный трей</h3>
            <button
              type="button"
              onClick={toggleTheme}
              className="inline-flex items-center gap-1.5 px-2.5 py-1 rounded-md border border-[#e5e5e5] dark:border-[#383838] hover:bg-neutral-100 dark:hover:bg-[#333333]"
            >
              {theme === 'dark' ? <Sun className="w-3.5 h-3.5" /> : <Moon className="w-3.5 h-3.5" />}
              <span>{theme === 'dark' ? 'Светлая тема' : 'Тёмная тема'}</span>
            </button>
          </div>

          <div className="font-mono text-[11px] p-2.5 rounded-md bg-[#f3f3f3] dark:bg-[#242424] border border-[#e5e5e5] dark:border-[#383838]">
            Каталог данных: .\UserData\ (SQLite, settings.json, Excel, Sounds, Backups · без реестра)
          </div>

          <label className="flex items-center justify-between cursor-pointer">
            <span>Сворачивать в трей при нажатии [X] (фон активен)</span>
            <input
              type="checkbox"
              checked={settings.minimizeToTray}
              onChange={(e) => setSettings((s) => ({ ...s, minimizeToTray: e.target.checked }))}
              className="accent-[#0078d4]"
            />
          </label>

          <label className="flex items-center justify-between cursor-pointer">
            <span>Автоподключение модемов (USB Hotplug)</span>
            <input
              type="checkbox"
              checked={settings.autoConnect}
              onChange={(e) => setSettings((s) => ({ ...s, autoConnect: e.target.checked }))}
              className="accent-[#0078d4]"
            />
          </label>

          <label className="flex items-center justify-between cursor-pointer">
            <span>Профилировщик нагрузки и отладка</span>
            <input
              type="checkbox"
              checked={profilerEnabled}
              onChange={(e) => setProfilerEnabled(e.target.checked)}
              className="accent-[#0078d4]"
            />
          </label>

          <div className="grid grid-cols-3 gap-2 pt-2 border-t border-[#e5e5e5] dark:border-[#383838]">
            <label className="block text-neutral-500">
              Активный (с)
              <input
                type="number"
                value={settings.pollActiveSec}
                onChange={(e) => setSettings((s) => ({ ...s, pollActiveSec: Number(e.target.value) || 5 }))}
                className="mt-1 w-full px-2 py-1 rounded font-mono tabular-nums bg-[#f3f3f3] dark:bg-[#1c1c1c] border border-[#e5e5e5] dark:border-[#383838] text-neutral-900 dark:text-neutral-100"
              />
            </label>
            <label className="block text-neutral-500">
              Простой (с)
              <input
                type="number"
                value={settings.pollIdleSec}
                onChange={(e) => setSettings((s) => ({ ...s, pollIdleSec: Number(e.target.value) || 15 }))}
                className="mt-1 w-full px-2 py-1 rounded font-mono tabular-nums bg-[#f3f3f3] dark:bg-[#1c1c1c] border border-[#e5e5e5] dark:border-[#383838] text-neutral-900 dark:text-neutral-100"
              />
            </label>
            <label className="block text-neutral-500">
              В трее (с)
              <input
                type="number"
                value={settings.pollTraySec}
                onChange={(e) => setSettings((s) => ({ ...s, pollTraySec: Number(e.target.value) || 30 }))}
                className="mt-1 w-full px-2 py-1 rounded font-mono tabular-nums bg-[#f3f3f3] dark:bg-[#1c1c1c] border border-[#e5e5e5] dark:border-[#383838] text-neutral-900 dark:text-neutral-100"
              />
            </label>
          </div>
        </div>

        {/* SMS & Call alerts */}
        <div className="p-4 rounded-lg bg-white dark:bg-[#2b2b2b] border border-[#e5e5e5] dark:border-[#383838] space-y-3 text-xs">
          <h3 className="font-semibold">Оповещения SMS и входящих звонков</h3>

          <label className="flex items-center justify-between cursor-pointer">
            <span>Звуковой сигнал нового SMS ({settings.smsSoundVolume}%)</span>
            <input
              type="checkbox"
              checked={settings.smsSoundEnabled}
              onChange={(e) => setSettings((s) => ({ ...s, smsSoundEnabled: e.target.checked }))}
              className="accent-[#0078d4]"
            />
          </label>
          <input
            type="range"
            min={0}
            max={100}
            value={settings.smsSoundVolume}
            onChange={(e) => setSettings((s) => ({ ...s, smsSoundVolume: Number(e.target.value) }))}
            className="w-full accent-[#0078d4]"
          />

          <label className="flex items-center justify-between cursor-pointer">
            <span>Рингтон входящего звонка ({settings.callRingtoneVolume}%)</span>
            <input
              type="checkbox"
              checked={settings.callRingtoneEnabled}
              onChange={(e) => setSettings((s) => ({ ...s, callRingtoneEnabled: e.target.checked }))}
              className="accent-[#0078d4]"
            />
          </label>
          <input
            type="range"
            min={0}
            max={100}
            value={settings.callRingtoneVolume}
            onChange={(e) => setSettings((s) => ({ ...s, callRingtoneVolume: Number(e.target.value) }))}
            className="w-full accent-[#0078d4]"
          />

          <label className="flex items-center justify-between cursor-pointer">
            <span>Удалять SMS с модема после записи в SQLite</span>
            <input
              type="checkbox"
              checked={settings.deleteSmsFromModem}
              onChange={(e) => setSettings((s) => ({ ...s, deleteSmsFromModem: e.target.checked }))}
              className="accent-[#0078d4]"
            />
          </label>

          <div className="flex flex-wrap gap-2 pt-2 border-t border-[#e5e5e5] dark:border-[#383838]">
            <button
              type="button"
              onClick={() => setIncomingCallPopup(true)}
              className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-md border border-[#e5e5e5] dark:border-[#383838] hover:bg-neutral-100 dark:hover:bg-[#333333]"
            >
              <PhoneIncoming className="w-3.5 h-3.5 text-emerald-500" /> Тест окна звонка
            </button>
            <button
              type="button"
              onClick={() => setIncomingSmsPopup(true)}
              className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-md border border-[#e5e5e5] dark:border-[#383838] hover:bg-neutral-100 dark:hover:bg-[#333333]"
            >
              <Bell className="w-3.5 h-3.5 text-[#0078d4]" /> Тест окна SMS
            </button>
          </div>
        </div>
      </div>

      {/* About & CHANGELOG.md */}
      <div className="p-4 rounded-lg bg-white dark:bg-[#2b2b2b] border border-[#e5e5e5] dark:border-[#383838] space-y-3 text-xs">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div>
            <h3 className="text-sm font-semibold">О программе и История версий (CHANGELOG.md)</h3>
            <p className="text-neutral-500 dark:text-neutral-400 font-mono">
              Huawei E173 Studio v{APP_VERSION} · Сборка {BUILD_DATE} · Rust + Slint · x86_64-pc-windows-msvc (+crt-static)
            </p>
          </div>
          <button
            type="button"
            onClick={() => notify('Обновление выполняется заменой .exe — резервная копия UserData/Backups создаётся автоматически')}
            className="px-3 py-1.5 rounded-md border border-[#e5e5e5] dark:border-[#383838] hover:bg-neutral-100 dark:hover:bg-[#333333]"
          >
            Проверить миграции UserData
          </button>
        </div>

        {CHANGELOG_ENTRIES.map((rel) => (
          <div key={rel.version} className="space-y-1.5 pt-2 border-t border-[#e5e5e5] dark:border-[#383838]">
            <div className="font-semibold font-mono">
              {rel.version} · {rel.date}
            </div>
            <ul className="space-y-1 text-neutral-600 dark:text-neutral-300 list-disc pl-5">
              {rel.items.map((it, idx) => (
                <li key={idx}>{it}</li>
              ))}
            </ul>
          </div>
        ))}
      </div>
    </div>
  );
}
