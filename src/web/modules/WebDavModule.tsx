import { CloudDownload, CloudUpload, RefreshCw, ShieldCheck } from 'lucide-react';
import { useStudio } from '../store';
import type { WebDavPreset } from '../types';

const PRESETS: { id: WebDavPreset; label: string; url: string }[] = [
  { id: 'yandex', label: 'Яндекс Диск', url: 'https://webdav.yandex.ru' },
  { id: 'mailru', label: 'Облако Mail.ru', url: 'https://webdav.cloud.mail.ru' },
  { id: 'custom', label: 'Произвольный WebDAV', url: 'https://dav.example.com' },
];

export function WebDavModule() {
  const { webdav, setWebdav, testWebdavConnection, syncWebdav } = useStudio();

  const applyPreset = (id: WebDavPreset, url: string) => {
    setWebdav((prev) => ({ ...prev, preset: id, url }));
  };

  return (
    <div className="space-y-4">
      <div className="p-4 rounded-lg bg-white dark:bg-[#2b2b2b] border border-[#e5e5e5] dark:border-[#383838] space-y-4">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div>
            <h3 className="text-sm font-semibold">Синхронизация WebDAV (Windows ↔ Android)</h3>
            <p className="text-xs text-neutral-500 dark:text-neutral-400">
              Перенос settings.json, пресетов Конструктора, сценариев, локальных контактов и опционально modem_data.db
            </p>
          </div>
          <span className="text-xs font-medium text-emerald-600 dark:text-emerald-400 font-mono">
            {webdav.status} · {webdav.lastSynced}
          </span>
        </div>

        {/* Server presets */}
        <div className="flex flex-wrap gap-2">
          {PRESETS.map((p) => (
            <button
              key={p.id}
              type="button"
              onClick={() => applyPreset(p.id, p.url)}
              className={`px-3 py-1.5 rounded-md text-xs font-medium border transition-colors ${
                webdav.preset === p.id
                  ? 'bg-[#0078d4] text-white border-[#0078d4]'
                  : 'border-[#e5e5e5] dark:border-[#383838] hover:bg-neutral-100 dark:hover:bg-[#333333]'
              }`}
            >
              {p.label}
            </button>
          ))}
        </div>

        {/* Credentials */}
        <div className="grid grid-cols-1 sm:grid-cols-2 gap-3 text-xs">
          <label className="block text-neutral-500 dark:text-neutral-400">
            WebDAV URL
            <input
              type="text"
              value={webdav.url}
              onChange={(e) => setWebdav((w) => ({ ...w, url: e.target.value }))}
              className="mt-1 w-full px-2.5 py-1.5 rounded-md font-mono bg-[#f3f3f3] dark:bg-[#1c1c1c] border border-[#e5e5e5] dark:border-[#383838] text-neutral-900 dark:text-neutral-100"
            />
          </label>
          <label className="block text-neutral-500 dark:text-neutral-400">
            Удалённая папка
            <input
              type="text"
              value={webdav.remoteDir}
              onChange={(e) => setWebdav((w) => ({ ...w, remoteDir: e.target.value }))}
              className="mt-1 w-full px-2.5 py-1.5 rounded-md font-mono bg-[#f3f3f3] dark:bg-[#1c1c1c] border border-[#e5e5e5] dark:border-[#383838] text-neutral-900 dark:text-neutral-100"
            />
          </label>
          <label className="block text-neutral-500 dark:text-neutral-400">
            Логин
            <input
              type="text"
              value={webdav.username}
              onChange={(e) => setWebdav((w) => ({ ...w, username: e.target.value }))}
              className="mt-1 w-full px-2.5 py-1.5 rounded-md bg-[#f3f3f3] dark:bg-[#1c1c1c] border border-[#e5e5e5] dark:border-[#383838] text-neutral-900 dark:text-neutral-100"
            />
          </label>
          <label className="block text-neutral-500 dark:text-neutral-400">
            Пароль приложения (защищённое хранение)
            <input
              type="password"
              value={webdav.appPassword}
              onChange={(e) => setWebdav((w) => ({ ...w, appPassword: e.target.value }))}
              className="mt-1 w-full px-2.5 py-1.5 rounded-md font-mono bg-[#f3f3f3] dark:bg-[#1c1c1c] border border-[#e5e5e5] dark:border-[#383838] text-neutral-900 dark:text-neutral-100"
            />
          </label>
        </div>

        {/* Options */}
        <div className="flex flex-wrap items-center gap-5 pt-1 text-xs">
          <label className="inline-flex items-center gap-2 cursor-pointer">
            <input
              type="checkbox"
              checked={webdav.autoSync}
              onChange={(e) => setWebdav((w) => ({ ...w, autoSync: e.target.checked }))}
              className="accent-[#0078d4]"
            />
            <span>Автосинхронизация по расписанию и при выходе</span>
          </label>
          <label className="inline-flex items-center gap-2 cursor-pointer">
            <input
              type="checkbox"
              checked={webdav.includeDb}
              onChange={(e) => setWebdav((w) => ({ ...w, includeDb: e.target.checked }))}
              className="accent-[#0078d4]"
            />
            <span>Включить базу SQLite (modem_data.db)</span>
          </label>
        </div>

        {/* Actions */}
        <div className="flex flex-wrap items-center gap-2 pt-3 border-t border-[#e5e5e5] dark:border-[#383838]">
          <button
            type="button"
            onClick={testWebdavConnection}
            className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-md text-xs font-medium border border-[#e5e5e5] dark:border-[#383838] hover:bg-neutral-100 dark:hover:bg-[#333333]"
          >
            <ShieldCheck className="w-3.5 h-3.5" /> Проверить соединение
          </button>
          <button
            type="button"
            onClick={() => syncWebdav('upload')}
            className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-md text-xs font-medium border border-[#e5e5e5] dark:border-[#383838] hover:bg-neutral-100 dark:hover:bg-[#333333]"
          >
            <CloudUpload className="w-3.5 h-3.5" /> Загрузить в облако
          </button>
          <button
            type="button"
            onClick={() => syncWebdav('download')}
            className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-md text-xs font-medium border border-[#e5e5e5] dark:border-[#383838] hover:bg-neutral-100 dark:hover:bg-[#333333]"
          >
            <CloudDownload className="w-3.5 h-3.5" /> Скачать из облака
          </button>
          <button
            type="button"
            onClick={() => syncWebdav('smart')}
            className="inline-flex items-center gap-1.5 px-3.5 py-1.5 rounded-md text-xs font-medium bg-[#0078d4] hover:bg-[#1084d8] text-white"
          >
            <RefreshCw className="w-3.5 h-3.5" /> Умная синхронизация
          </button>
        </div>
      </div>
    </div>
  );
}
