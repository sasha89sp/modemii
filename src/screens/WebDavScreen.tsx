import { useState } from 'react';
import type { WebDavConfigDto } from '../types/models';

interface WebDavScreenProps {
  config: WebDavConfigDto;
  onChange: (next: WebDavConfigDto) => void;
  onSave: () => void;
  onAction: (action: 'check' | 'upload' | 'download' | 'sync') => void;
}

const PROVIDERS: Array<[string, string]> = [
  ['Яндекс Диск', 'https://webdav.yandex.ru'],
  ['Облако Mail.ru', 'https://webdav.cloud.mail.ru'],
  ['Произвольный', ''],
];

export function WebDavScreen({ config, onChange, onSave, onAction }: WebDavScreenProps) {
  const [showPass, setShowPass] = useState(false);

  return (
    <div className="card">
      <div className="card-hdr">
        <div className="seg-group" style={{ width: 'min(310px, 100%)' }}>
          {PROVIDERS.map(([name, url]) => (
            <button
              key={name}
              className={`seg-btn ${config.provider === name ? 'active' : ''}`}
              onClick={() => onChange({ ...config, provider: name, url: url || config.url })}
            >
              {name}
            </button>
          ))}
        </div>
        <span className={`pill ${config.status === 'не настроен' ? 'pill-amber' : 'pill-emerald'} mono`}>
          WebDAV: {config.status}
        </span>
      </div>

      <div className="card-body flush">
        <table className="prop-table">
          <tbody>
            <tr>
              <td className="p-label">URL сервера WebDAV</td>
              <td className="p-ctrl">
                <div className="ctrl-box">
                  <input className="input mono" value={config.url} onChange={(e) => onChange({ ...config, url: e.target.value })} />
                </div>
              </td>
            </tr>
            <tr>
              <td className="p-label">Удалённая папка</td>
              <td className="p-ctrl">
                <div className="ctrl-box">
                  <input className="input mono" value={config.folder} onChange={(e) => onChange({ ...config, folder: e.target.value })} />
                </div>
              </td>
            </tr>
            <tr>
              <td className="p-label">Логин</td>
              <td className="p-ctrl">
                <div className="ctrl-box">
                  <input className="input" value={config.user} onChange={(e) => onChange({ ...config, user: e.target.value })} placeholder="Логин учётной записи" />
                </div>
              </td>
            </tr>
            <tr>
              <td className="p-label">Пароль приложения</td>
              <td className="p-ctrl">
                <div className="ctrl-box">
                  <input
                    type={showPass ? 'text' : 'password'}
                    className="input"
                    value={config.pass}
                    onChange={(e) => onChange({ ...config, pass: e.target.value })}
                    placeholder="••••••••"
                  />
                  <button className="btn btn-xs" onClick={() => setShowPass((v) => !v)}>
                    {showPass ? 'Скр.' : 'Пок.'}
                  </button>
                </div>
              </td>
            </tr>
            <tr>
              <td className="p-label">Включать БД SQLite (modem_data.db) в синхронизацию</td>
              <td className="p-ctrl">
                <button
                  className={`switch ${config.syncDb ? 'on' : ''}`}
                  onClick={() => onChange({ ...config, syncDb: !config.syncDb })}
                  aria-label="Включать БД SQLite"
                />
              </td>
            </tr>
            <tr>
              <td className="p-label">Автосинхронизация при сохранении результатов сценариев</td>
              <td className="p-ctrl">
                <button
                  className={`switch ${config.autoSync ? 'on' : ''}`}
                  onClick={() => onChange({ ...config, autoSync: !config.autoSync })}
                  aria-label="Автосинхронизация"
                />
              </td>
            </tr>
          </tbody>
        </table>
      </div>

      <div className="card-hdr" style={{ borderTop: '1px solid var(--border-card)', borderBottom: 'none' }}>
        <div className="argus-grid grid-5" style={{ width: '100%', gap: 8 }}>
          <button className="btn" onClick={onSave}>Сохранить</button>
          <button className="btn" onClick={() => onAction('check')}>Проверить</button>
          <button className="btn" onClick={() => onAction('upload')}>↑ Выгрузить</button>
          <button className="btn" onClick={() => onAction('download')}>↓ Загрузить</button>
          <button className="btn btn-primary" onClick={() => onAction('sync')}>Умная синхронизация</button>
        </div>
      </div>
    </div>
  );
}
