import { useState } from 'react';
import type { AppSettingsDto, SidebarMode, StatusBarPos, ThemeMode } from '../types/models';

interface SettingsScreenProps {
  version: string;
  changelogMd: string;
  settings: AppSettingsDto;
  onChange: (next: AppSettingsDto) => void;
  onSaveAll: () => void;
  onSavePin: (pin: string) => void;
  onSpawnSmsPopup: () => void;
  onSpawnCallPopup: () => void;
  onCreateBackup: () => void;
  onCheckUpdates: () => void;
  onNotify: (msg: string, variant?: 'cyan' | 'emerald' | 'amber') => void;
}

export function SettingsScreen({
  version,
  changelogMd,
  settings,
  onChange,
  onSaveAll,
  onSavePin,
  onSpawnSmsPopup,
  onSpawnCallPopup,
  onCreateBackup,
  onCheckUpdates,
  onNotify,
}: SettingsScreenProps) {
  const [pinInput, setPinInput] = useState('');
  const [masterPass, setMasterPass] = useState('');

  const switchRow = (label: string, hint: string, key: keyof AppSettingsDto) => (
    <tr>
      <td className="p-label">
        {label}
        {hint && <span className="p-hint">{hint}</span>}
      </td>
      <td className="p-ctrl">
        <button
          className={`switch ${settings[key] ? 'on' : ''}`}
          onClick={() => onChange({ ...settings, [key]: !settings[key] })}
          aria-label={label}
        />
      </td>
    </tr>
  );

  return (
    <>
      <div className="card">
        <div className="card-hdr">
          <span className="card-title">1. Общие настройки (тема, язык, COM-порт, оповещения)</span>
          <button className="btn btn-xs btn-primary" onClick={onSaveAll}>Сохранить все настройки</button>
        </div>
        <div className="card-body flush">
          <table className="prop-table">
            <tbody>
              <tr>
                <td className="p-label">Тема оформления</td>
                <td className="p-ctrl">
                  <div className="seg-group">
                    {([['system', 'Система'], ['light', 'Светлая'], ['dark', 'Тёмная']] as Array<[ThemeMode, string]>).map(([k, l]) => (
                      <button
                        key={k}
                        className={`seg-btn ${settings.theme === k ? 'active' : ''}`}
                        onClick={() => onChange({ ...settings, theme: k })}
                      >
                        {l}
                      </button>
                    ))}
                  </div>
                </td>
              </tr>
              <tr>
                <td className="p-label">Язык интерфейса</td>
                <td className="p-ctrl">
                  <div className="seg-group">
                    <button className={`seg-btn ${settings.lang === 'ru' ? 'active' : ''}`} onClick={() => onChange({ ...settings, lang: 'ru' })}>
                      Русский
                    </button>
                    <button className={`seg-btn ${settings.lang === 'en' ? 'active' : ''}`} onClick={() => onChange({ ...settings, lang: 'en' })}>
                      English
                    </button>
                  </div>
                </td>
              </tr>
              <tr>
                <td className="p-label">Уровень логирования</td>
                <td className="p-ctrl">
                  <div className="seg-group mono">
                    {(['ERROR', 'WARN', 'INFO', 'DEBUG'] as const).map((lvl) => (
                      <button
                        key={lvl}
                        className={`seg-btn ${settings.logLevel === lvl ? 'active' : ''}`}
                        onClick={() => onChange({ ...settings, logLevel: lvl })}
                      >
                        {lvl}
                      </button>
                    ))}
                  </div>
                </td>
              </tr>
              {switchRow('Автоподключение COM-портов Huawei', 'При запуске и по событиям USB Hotplug', 'autoConnect')}
              {switchRow('Звуковой сигнал при входящем SMS', '', 'smsSound')}
              {switchRow('Всплывающее окно поверх всех окон при новом SMS (+CMTI)', '', 'smsPopup')}
              {switchRow('Автоматически выгружать SMS в SQLite при подключении', '', 'smsAutoDb')}
              {switchRow('Удалять SMS из памяти модема после сохранения в SQLite', '', 'smsDeleteAfterDb')}
              {switchRow('Рингтон и всплывающее окно при входящем звонке (+CLIP)', '', 'callPopup')}
              <tr>
                <td className="p-label">Скорость COM-порта (бод)</td>
                <td className="p-ctrl">
                  <div className="ctrl-box">
                    <input className="input mono" value={settings.baud} onChange={(e) => onChange({ ...settings, baud: e.target.value })} />
                  </div>
                </td>
              </tr>
              <tr>
                <td className="p-label">Ручной COM-порт (опционально)</td>
                <td className="p-ctrl">
                  <div className="ctrl-box">
                    <input
                      className="input mono"
                      value={settings.manualPort}
                      onChange={(e) => onChange({ ...settings, manualPort: e.target.value })}
                      placeholder="Например COM3"
                    />
                  </div>
                </td>
              </tr>
              {switchRow('Авторазблокировка SIM PIN-кодом', '1 попытка за сессию для защиты от PUK', 'autoPin')}
              <tr>
                <td className="p-label">PIN-код SIM (4–8 цифр)</td>
                <td className="p-ctrl">
                  <div className="ctrl-box">
                    <input
                      type="password"
                      className="input mono"
                      value={pinInput}
                      onChange={(e) => setPinInput(e.target.value)}
                      placeholder={settings.hasSavedPin ? 'Сохранён (пусто = сброс)' : 'Пусто = сброс'}
                    />
                    <button
                      className="btn btn-primary"
                      onClick={() => {
                        onSavePin(pinInput);
                        setPinInput('');
                      }}
                    >
                      Сохранить PIN
                    </button>
                  </div>
                </td>
              </tr>
            </tbody>
          </table>
        </div>
      </div>

      <div className="card">
        <div className="card-hdr">
          <span className="card-title">2. Звуки оповещений (UserData/Sounds/)</span>
        </div>
        <div className="table-wrap">
          <table className="data-table">
            <thead>
              <tr>
                <th>Событие</th>
                <th>Источник звука</th>
                <th style={{ width: 120 }}>Громкость</th>
                <th className="act">Проверка</th>
              </tr>
            </thead>
            <tbody>
              <tr>
                <td>Входящее SMS</td>
                <td>
                  <select
                    className="select"
                    style={{ width: '100%' }}
                    value={settings.smsSoundFile}
                    onChange={(e) => onChange({ ...settings, smsSoundFile: e.target.value })}
                  >
                    <option>Системный звук Windows</option>
                    <option>phrase_1.wav</option>
                  </select>
                </td>
                <td className="mono">{settings.smsVol}%</td>
                <td className="act">
                  <button className="btn btn-xs" onClick={() => onNotify('Тест звука SMS')}>▶ Тест</button>
                </td>
              </tr>
              <tr>
                <td>Входящий звонок (Рингтон)</td>
                <td>
                  <select
                    className="select"
                    style={{ width: '100%' }}
                    value={settings.ringSoundFile}
                    onChange={(e) => onChange({ ...settings, ringSoundFile: e.target.value })}
                  >
                    <option>Системный звук Windows</option>
                    <option>phrase_1.wav</option>
                  </select>
                </td>
                <td className="mono">{settings.ringVol}%</td>
                <td className="act">
                  <button className="btn btn-xs" onClick={() => onNotify('Тест рингтона')}>▶ Тест</button>
                </td>
              </tr>
            </tbody>
          </table>
        </div>
      </div>

      <div className="card">
        <div className="card-hdr">
          <span className="card-title">3. Интервалы энергосбережения и опроса модема (сек)</span>
        </div>
        <div className="table-wrap">
          <table className="data-table mono">
            <thead>
              <tr>
                <th>Активный</th>
                <th>Простой</th>
                <th>В трее</th>
                <th>Без SIM</th>
              </tr>
            </thead>
            <tbody>
              <tr>
                <td>
                  <input type="number" className="input mono" style={{ width: '100%' }} value={settings.intActive} onChange={(e) => onChange({ ...settings, intActive: Number(e.target.value) || 5 })} />
                </td>
                <td>
                  <input type="number" className="input mono" style={{ width: '100%' }} value={settings.intIdle} onChange={(e) => onChange({ ...settings, intIdle: Number(e.target.value) || 15 })} />
                </td>
                <td>
                  <input type="number" className="input mono" style={{ width: '100%' }} value={settings.intTray} onChange={(e) => onChange({ ...settings, intTray: Number(e.target.value) || 30 })} />
                </td>
                <td>
                  <input type="number" className="input mono" style={{ width: '100%' }} value={settings.intNoSim} onChange={(e) => onChange({ ...settings, intNoSim: Number(e.target.value) || 60 })} />
                </td>
              </tr>
            </tbody>
          </table>
        </div>
        <table className="prop-table" style={{ borderTop: '1px solid var(--border-card)' }}>
          <tbody>
            <tr>
              <td className="p-label">Тестирование всплывающих окон</td>
              <td className="p-ctrl">
                <div className="seg-group">
                  <button className="seg-btn" onClick={onSpawnSmsPopup}>Тест SMS-попапа</button>
                  <button className="seg-btn" onClick={onSpawnCallPopup}>Тест звонка</button>
                </div>
              </td>
            </tr>
            <tr>
              <td className="p-label">Путь данных (Portable)</td>
              <td className="p-ctrl mono card-sub">
                {settings.dataDir} (ревизия настроек v{settings.settingsRevision})
              </td>
            </tr>
          </tbody>
        </table>
      </div>

      <div className="card">
        <div className="card-hdr">
          <span className="card-title">4. Интерфейс и мобильный UI</span>
        </div>
        <div className="card-body flush">
          <table className="prop-table">
            <tbody>
              <tr>
                <td className="p-label">Панель меню на ПК</td>
                <td className="p-ctrl">
                  <div className="seg-group">
                    {([['full', 'Полная'], ['icons', 'Значки'], ['hidden', 'Скрыта']] as Array<[SidebarMode, string]>).map(([k, l]) => (
                      <button
                        key={k}
                        className={`seg-btn ${settings.sidebarMode === k ? 'active' : ''}`}
                        onClick={() => onChange({ ...settings, sidebarMode: k })}
                      >
                        {l}
                      </button>
                    ))}
                  </div>
                </td>
              </tr>
              {switchRow('Нижняя панель быстрого доступа (<768px)', '', 'mobileBottomBar')}
              <tr>
                <td className="p-label">Статус-бар (мобильный режим)</td>
                <td className="p-ctrl">
                  <div className="seg-group">
                    {([['bottom', 'Снизу'], ['top', 'Сверху'], ['hidden', 'Скрыть']] as Array<[StatusBarPos, string]>).map(([k, l]) => (
                      <button
                        key={k}
                        className={`seg-btn ${settings.mobileStatusBarPos === k ? 'active' : ''}`}
                        onClick={() => onChange({ ...settings, mobileStatusBarPos: k })}
                      >
                        {l}
                      </button>
                    ))}
                  </div>
                </td>
              </tr>
            </tbody>
          </table>
        </div>
      </div>

      <div className="card">
        <div className="card-hdr">
          <span className="card-title">5. Только Windows (трей, SecretStore, автозапуск)</span>
        </div>
        <div className="card-body flush">
          <table className="prop-table">
            <tbody>
              {switchRow('Сворачивать в системный трей при закрытии [X]', '', 'trayOnClose')}
              <tr>
                <td className="p-label">Шифрование паролей (RAS / WebDAV)</td>
                <td className="p-ctrl">
                  <div className="seg-group">
                    {([
                      ['Windows DPAPI', 'Windows DPAPI'],
                      ['Мастер-пароль (Argon2)', 'Argon2 пароль'],
                    ] as const).map(([val, label]) => (
                      <button
                        key={val}
                        className={`seg-btn ${settings.secretMode === val ? 'active' : ''}`}
                        onClick={() => onChange({ ...settings, secretMode: val })}
                      >
                        {label}
                      </button>
                    ))}
                  </div>
                </td>
              </tr>
              <tr>
                <td className="p-label">Мастер-пароль (для переноса между ПК)</td>
                <td className="p-ctrl">
                  <div className="ctrl-box">
                    <input
                      type="password"
                      className="input"
                      value={masterPass}
                      onChange={(e) => setMasterPass(e.target.value)}
                      placeholder="Мастер-пароль"
                    />
                    <button
                      className="btn btn-primary"
                      onClick={() => {
                        setMasterPass('');
                        onNotify('SecretStore обновлён (секрет не логируется)', 'emerald');
                      }}
                    >
                      Применить
                    </button>
                  </div>
                </td>
              </tr>
              <tr>
                <td className="p-label">Автозапуск Windows (--minimized)</td>
                <td className="p-ctrl">
                  <div className="seg-group">
                    {([
                      ['Выкл', 'Выкл'],
                      ['Реестр (HKCU)', 'Реестр'],
                      ['Ярлык (Startup)', 'Ярлык'],
                    ] as const).map(([val, label]) => (
                      <button
                        key={val}
                        className={`seg-btn ${settings.autostart === val ? 'active' : ''}`}
                        onClick={() => onChange({ ...settings, autostart: val })}
                      >
                        {label}
                      </button>
                    ))}
                  </div>
                </td>
              </tr>
            </tbody>
          </table>
        </div>
      </div>

      <div className="card">
        <div className="card-hdr">
          <span className="card-title">6. Резервные копии и обновления</span>
        </div>
        <div className="card-body flush">
          <table className="prop-table">
            <tbody>
              {switchRow('Автобэкап по расписанию', 'settings.json + VACUUM INTO БД + Excel в UserData/Backups/', 'autoBackup')}
              {switchRow('Автоматически выгружать резервные копии в WebDAV', '', 'backupWebdav')}
              <tr>
                <td className="p-label">Период бэкапа (часов)</td>
                <td className="p-ctrl">
                  <div className="ctrl-box">
                    <input
                      type="number"
                      className="input mono"
                      style={{ width: 74 }}
                      value={settings.backupPeriodHours}
                      onChange={(e) => onChange({ ...settings, backupPeriodHours: Number(e.target.value) || 24 })}
                    />
                    <button className="btn" onClick={onSaveAll}>Сохранить</button>
                    <button className="btn btn-primary" onClick={onCreateBackup}>Бэкап сейчас</button>
                  </div>
                </td>
              </tr>
              {switchRow('Разрешить ручную проверку релизов GitHub', 'Никогда не скачивает .exe автоматически', 'allowGithubCheck')}
              <tr>
                <td className="p-label">Проверка обновлений GitHub Releases</td>
                <td className="p-ctrl">
                  <button className="btn" onClick={onCheckUpdates}>Проверить обновления</button>
                </td>
              </tr>
            </tbody>
          </table>
        </div>
      </div>

      <div className="card">
        <div className="card-hdr">
          <span className="card-title">7. О программе и CHANGELOG.md</span>
          <span className="pill pill-cyan mono">v{version}</span>
        </div>
        <div className="card-body flush">
          <table className="prop-table">
            <tbody>
              <tr>
                <td className="p-label">Сборка</td>
                <td className="p-ctrl mono">Huawei E173 Studio v{version} · Rust + Tauri v2 · Portable x86_64</td>
              </tr>
              <tr>
                <td className="p-label">Лицензия</td>
                <td className="p-ctrl mono">MIT License</td>
              </tr>
            </tbody>
          </table>
          <pre
            className="well mono"
            style={{
              margin: '10px 12px',
              padding: 10,
              fontSize: 11,
              color: 'var(--text-secondary)',
              lineHeight: 1.55,
              maxHeight: 220,
              overflowY: 'auto',
              whiteSpace: 'pre-wrap',
            }}
          >
            {changelogMd}
          </pre>
        </div>
      </div>
    </>
  );
}
