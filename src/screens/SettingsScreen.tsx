import { Fragment, useMemo, useState, type ReactNode } from 'react';
import { tauriBridge } from '../api/tauriBridge';
import { AboutUpdateCard } from '../components/AboutUpdateCard';
import { AutomationSettingsCard } from '../components/AutomationSettingsCard';
import { BackupsListCard } from '../components/BackupsListCard';
import {
  STATUS_BAR_BUTTON_META,
  type AppSettingsDto,
  type PopupCorner,
  type QuickBarPresetItem,
  type SidebarMode,
  type StatusBarButtonId,
  type StatusBarPos,
  type ThemeMode,
  type WavFileDto,
} from '../types/models';

interface SettingsScreenProps {
  version: string;
  changelogMd: string;
  settings: AppSettingsDto;
  wavFiles?: WavFileDto[];
  scenarioNames?: string[];
  onChange: (next: AppSettingsDto, immediate?: boolean) => void;
  onSavePin: (pin: string) => void;
  onApplyMasterPassword: (password: string) => void;
  onToggleStatusBarButton: (id: StatusBarButtonId) => void;
  topBarPresets?: QuickBarPresetItem[];
  onToggleTopBarPreset?: (id: string) => void;
  onQuickUpdateRc: () => void;
  onSpawnSmsPopup: () => void;
  onSpawnCallPopup: () => void;
  onCreateBackup: () => void;
  onRepairAutostart?: () => void;
  onRestartApp: () => void;
  onNotify: (msg: string, variant?: 'cyan' | 'emerald' | 'amber' | 'rose') => void;
}

interface SearchRow {
  key: string;
  keywords: string;
  row: ReactNode;
}

export function SettingsScreen({
  version,
  changelogMd,
  settings,
  wavFiles = [],
  scenarioNames = [],
  onChange,
  onSavePin,
  onApplyMasterPassword,
  onToggleStatusBarButton,
  topBarPresets = [],
  onToggleTopBarPreset,
  onQuickUpdateRc,
  onSpawnSmsPopup,
  onSpawnCallPopup,
  onCreateBackup,
  onRepairAutostart,
  onRestartApp,
  onNotify,
}: SettingsScreenProps) {
  const [pinInput, setPinInput] = useState('');
  const [masterPass, setMasterPass] = useState('');
  const [searchQuery, setSearchQuery] = useState('');

  const searchTerms = useMemo(
    () =>
      searchQuery
        .trim()
        .toLowerCase()
        .split(/\s+/)
        .filter(Boolean),
    [searchQuery],
  );
  const isSearching = searchTerms.length > 0;

  const matchesText = (...parts: Array<string | undefined | null>) => {
    if (!searchTerms.length) return true;
    const hay = parts.filter(Boolean).join(' ').toLowerCase();
    return searchTerms.every((t) => hay.includes(t));
  };

  const filterRows = (sectionKeywords: string, rows: SearchRow[]) => {
    if (!isSearching || matchesText(sectionKeywords)) return rows;
    return rows.filter((r) => matchesText(sectionKeywords, r.keywords));
  };

  const makeSwitchRow = (
    label: string,
    hint: string,
    key: keyof AppSettingsDto,
    extraKeywords = '',
  ): SearchRow => ({
    key: String(key),
    keywords: `${label} ${hint} ${extraKeywords}`,
    row: (
      <tr>
        <td className="p-label">
          {label}
          {hint && <span className="p-hint">{hint}</span>}
        </td>
        <td className="p-ctrl">
          <button
            className={`switch ${settings[key] ? 'on' : ''}`}
            onClick={() => onChange({ ...settings, [key]: !settings[key] }, true)}
            aria-label={label}
          />
        </td>
      </tr>
    ),
  });

  const sec1Keywords = '1. Общие настройки тема язык COM-порт оповещения';
  const sec1Rows = filterRows(sec1Keywords, [
    {
      key: 'theme',
      keywords: 'Тема оформления система светлая тёмная темная dark light',
      row: (
        <tr>
          <td className="p-label">Тема оформления</td>
          <td className="p-ctrl">
            <div className="seg-group">
              {([['system', 'Система'], ['light', 'Светлая'], ['dark', 'Тёмная']] as Array<[ThemeMode, string]>).map(([k, l]) => (
                <button
                  key={k}
                  className={`seg-btn ${settings.theme === k ? 'active' : ''}`}
                  onClick={() => onChange({ ...settings, theme: k }, true)}
                >
                  {l}
                </button>
              ))}
            </div>
          </td>
        </tr>
      ),
    },
    {
      key: 'lang',
      keywords: 'Язык интерфейса русский english локализация',
      row: (
        <tr>
          <td className="p-label">
            Язык интерфейса
            <span className="p-hint">Английская локализация запланирована (сейчас интерфейс на русском)</span>
          </td>
          <td className="p-ctrl">
            <div className="seg-group">
              <button className={`seg-btn ${settings.lang === 'ru' ? 'active' : ''}`} onClick={() => onChange({ ...settings, lang: 'ru' }, true)}>
                Русский
              </button>
              <button className={`seg-btn ${settings.lang === 'en' ? 'active' : ''}`} onClick={() => onChange({ ...settings, lang: 'en' }, true)}>
                English (план)
              </button>
            </div>
          </td>
        </tr>
      ),
    },
    {
      key: 'logLevel',
      keywords: 'Уровень логирования ERROR WARN INFO DEBUG журнал UserData/Logs',
      row: (
        <tr>
          <td className="p-label">
            Уровень логирования
            <span className="p-hint">Применяется к файлу логов ядра UserData/Logs/</span>
          </td>
          <td className="p-ctrl">
            <div className="seg-group mono">
              {(['ERROR', 'WARN', 'INFO', 'DEBUG'] as const).map((lvl) => (
                <button
                  key={lvl}
                  className={`seg-btn ${settings.logLevel === lvl ? 'active' : ''}`}
                  onClick={() => onChange({ ...settings, logLevel: lvl }, true)}
                >
                  {lvl}
                </button>
              ))}
            </div>
          </td>
        </tr>
      ),
    },
    makeSwitchRow('Автоподключение COM-портов Huawei', 'При запуске и по событиям USB Hotplug', 'autoConnect', 'autoconnect usb'),
    makeSwitchRow('Звуковой сигнал при входящем SMS', '', 'smsSound', 'смс звук'),
    makeSwitchRow('Всплывающее окно поверх всех окон при новом SMS (+CMTI)', '', 'smsPopup', 'смс попап уведомление'),
    makeSwitchRow('Автоматически выгружать SMS в SQLite при подключении', '', 'smsAutoDb', 'автовыгрузка смс сим sim база бд'),
    makeSwitchRow('Удалять SMS из памяти модема после сохранения в SQLite', '', 'smsDeleteAfterDb', 'очистка sim симка удаление смс'),
    makeSwitchRow('Рингтон и всплывающее окно при входящем звонке (+CLIP)', '', 'callPopup', 'звонок вызов попап рингтон'),
    {
      key: 'baud',
      keywords: 'Скорость COM-порта бод baudrate 115200',
      row: (
        <tr>
          <td className="p-label">Скорость COM-порта (бод)</td>
          <td className="p-ctrl">
            <div className="ctrl-box">
              <input className="input mono" value={settings.baud} onChange={(e) => onChange({ ...settings, baud: e.target.value })} />
            </div>
          </td>
        </tr>
      ),
    },
    {
      key: 'manualPort',
      keywords: 'Ручной COM-порт порт модема com3',
      row: (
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
      ),
    },
    makeSwitchRow('Авторазблокировка SIM PIN-кодом', '1 попытка за сессию для защиты от PUK', 'autoPin', 'пин сим sim'),
    {
      key: 'pinInput',
      keywords: 'PIN-код SIM 4-8 цифр пароль симкарты',
      row: (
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
      ),
    },
  ]);

  const sec2Keywords = '2. Звуки оповещений UserData/Sounds wav громкость проверка тест';
  const sec2Rows = filterRows(sec2Keywords, [
    {
      key: 'soundSms',
      keywords: `Входящее SMS смс звук источник громкость тест ${settings.smsSoundFile}`,
      row: (
        <tr>
          <td className="resp-title-cell" style={{ fontWeight: 600 }}>Входящее SMS</td>
          <td data-label="Источник звука" className="resp-stack">
            <select
              className="select"
              style={{ width: '100%' }}
              value={settings.smsSoundFile}
              onChange={(e) => onChange({ ...settings, smsSoundFile: e.target.value }, true)}
            >
              <option value="Системный звук Windows">Системный звук Windows</option>
              {wavFiles.map((w) => (
                <option key={w.name} value={w.name}>{w.name}</option>
              ))}
            </select>
          </td>
          <td data-label="Громкость" className="mono">
            <div className="row" style={{ gap: 4 }}>
              <input
                type="range"
                min={0}
                max={100}
                value={settings.smsVol}
                onChange={(e) => onChange({ ...settings, smsVol: Number(e.target.value) })}
                style={{ width: 64, accentColor: 'var(--cyan)' }}
              />
              <span>{settings.smsVol}%</span>
            </div>
          </td>
          <td className="act">
            <button
              className="btn btn-xs"
              onClick={() =>
                void tauriBridge
                  .testAlertSound('sms')
                  .then((r) => onNotify(r.message, 'emerald'))
                  .catch(() => onNotify('Ошибка воспроизведения звука SMS', 'amber'))
              }
            >
              ▶ Тест
            </button>
          </td>
        </tr>
      ),
    },
    {
      key: 'soundCall',
      keywords: `Входящий звонок рингтон звук источник громкость тест ${settings.ringSoundFile}`,
      row: (
        <tr>
          <td className="resp-title-cell" style={{ fontWeight: 600 }}>Входящий звонок (Рингтон)</td>
          <td data-label="Источник звука" className="resp-stack">
            <select
              className="select"
              style={{ width: '100%' }}
              value={settings.ringSoundFile}
              onChange={(e) => onChange({ ...settings, ringSoundFile: e.target.value }, true)}
            >
              <option value="Системный звук Windows">Системный звук Windows</option>
              {wavFiles.map((w) => (
                <option key={w.name} value={w.name}>{w.name}</option>
              ))}
            </select>
          </td>
          <td data-label="Громкость" className="mono">
            <div className="row" style={{ gap: 4 }}>
              <input
                type="range"
                min={0}
                max={100}
                value={settings.ringVol}
                onChange={(e) => onChange({ ...settings, ringVol: Number(e.target.value) })}
                style={{ width: 64, accentColor: 'var(--cyan)' }}
              />
              <span>{settings.ringVol}%</span>
            </div>
          </td>
          <td className="act">
            <button
              className="btn btn-xs"
              onClick={() =>
                void tauriBridge
                  .testAlertSound('call')
                  .then((r) => onNotify(r.message, 'emerald'))
                  .catch(() => onNotify('Ошибка воспроизведения рингтона', 'amber'))
              }
            >
              ▶ Тест
            </button>
          </td>
        </tr>
      ),
    },
  ]);

  const sec3Keywords = '3. Интервалы энергосбережения и опроса модема сек';
  const showSec3Intervals = matchesText(`${sec3Keywords} активный простой в трее без sim опрос таймер`);
  const sec3ExtraRows = filterRows(sec3Keywords, [
    {
      key: 'delayedBalanceSmsWaitSec',
      keywords: 'Ожидание ответной SMS о балансе после сценария сек excel дозаполнение пересчёт',
      row: (
        <tr>
          <td className="p-label">
            Ожидание ответной SMS о балансе после сценария (сек)
            <span className="p-hint">По умолчанию 120 с (2 мин). При 0 дозаполнение и пересчёт Excel после завершения отключаются.</span>
          </td>
          <td className="p-ctrl">
            <div className="ctrl-box" style={{ flexWrap: 'wrap', gap: 6 }}>
              <input
                type="number"
                min={0}
                max={600}
                className="input mono"
                style={{ width: 78 }}
                value={settings.delayedBalanceSmsWaitSec ?? 120}
                onChange={(e) => {
                  const raw = Number(e.target.value);
                  const val = Number.isFinite(raw) ? Math.max(0, Math.min(600, Math.round(raw))) : 120;
                  onChange({ ...settings, delayedBalanceSmsWaitSec: val });
                }}
              />
              <div className="seg-group seg-wrap">
                {[
                  [0, 'Выкл'],
                  [60, '1м'],
                  [120, '2м'],
                  [180, '3м'],
                  [300, '5м'],
                ].map(([sec, lbl]) => (
                  <button
                    key={sec}
                    type="button"
                    className={`seg-btn ${(settings.delayedBalanceSmsWaitSec ?? 120) === sec ? 'active' : ''}`}
                    onClick={() => onChange({ ...settings, delayedBalanceSmsWaitSec: Number(sec) }, true)}
                  >
                    {lbl}
                  </button>
                ))}
              </div>
            </div>
          </td>
        </tr>
      ),
    },
    {
      key: 'balanceCusdResetBefore',
      keywords: 'Сбрасывать USSD-сессию AT+CUSD=2 перед запросом баланса меню',
      row: (
        <tr>
          <td className="p-label">
            Сбрасывать USSD-сессию (AT+CUSD=2) перед запросом баланса
            <span className="p-hint">Надстройка (по умолчанию выкл.): очищает зависшее USSD-меню модема перед проверкой баланса.</span>
          </td>
          <td className="p-ctrl">
            <button
              type="button"
              className={`switch ${settings.balanceCusdResetBefore ? 'on' : ''}`}
              onClick={() =>
                onChange({ ...settings, balanceCusdResetBefore: !settings.balanceCusdResetBefore }, true)
              }
              aria-label="Сбрасывать USSD-сессию AT+CUSD=2 перед запросом баланса"
            />
          </td>
        </tr>
      ),
    },
    {
      key: 'balanceUssdRetrySec',
      keywords: 'Повторять USSD при ответе Ожидайте SMS баланс пауза повтор',
      row: (
        <tr>
          <td className="p-label">
            Повторять USSD при ответе «Ожидайте SMS»
            <span className="p-hint">Надстройка (по умолчанию выкл.): ждёт SMS заданную паузу и делает 1 контрольный повтор USSD.</span>
          </td>
          <td className="p-ctrl">
            <div className="ctrl-box">
              <div className="seg-group seg-wrap">
                {[
                  [0, 'Выкл'],
                  [8, '8 с'],
                  [12, '12 с'],
                ].map(([sec, lbl]) => (
                  <button
                    key={sec}
                    type="button"
                    className={`seg-btn ${(settings.balanceUssdRetrySec ?? 0) === sec ? 'active' : ''}`}
                    onClick={() => onChange({ ...settings, balanceUssdRetrySec: Number(sec) }, true)}
                  >
                    {lbl}
                  </button>
                ))}
              </div>
            </div>
          </td>
        </tr>
      ),
    },
    {
      key: 'balancePostCallCooldownSec',
      keywords: 'Защитная пауза перед балансом после звонка USSD биллинг',
      row: (
        <tr>
          <td className="p-label">
            Защитная пауза перед балансом после звонка
            <span className="p-hint">Надстройка (по умолчанию выкл.): добирает паузу после завершения звонка перед USSD, чтобы биллинг успел списать разговор.</span>
          </td>
          <td className="p-ctrl">
            <div className="ctrl-box">
              <div className="seg-group seg-wrap">
                {[
                  [0, 'Выкл'],
                  [5, '5 с'],
                  [10, '10 с'],
                ].map(([sec, lbl]) => (
                  <button
                    key={sec}
                    type="button"
                    className={`seg-btn ${(settings.balancePostCallCooldownSec ?? 0) === sec ? 'active' : ''}`}
                    onClick={() => onChange({ ...settings, balancePostCallCooldownSec: Number(sec) }, true)}
                  >
                    {lbl}
                  </button>
                ))}
              </div>
            </div>
          </td>
        </tr>
      ),
    },
    {
      key: 'popupTest',
      keywords: 'Тестирование всплывающих окон тест SMS-попапа тест звонка уведомление',
      row: (
        <tr>
          <td className="p-label">Тестирование всплывающих окон</td>
          <td className="p-ctrl">
            <div className="seg-group">
              <button className="seg-btn" onClick={onSpawnSmsPopup}>Тест SMS-попапа</button>
              <button className="seg-btn" onClick={onSpawnCallPopup}>Тест звонка</button>
            </div>
          </td>
        </tr>
      ),
    },
    {
      key: 'dataDir',
      keywords: `Путь данных Portable UserData папка ревизия настроек ${settings.dataDir}`,
      row: (
        <tr>
          <td className="p-label">Путь данных (Portable)</td>
          <td className="p-ctrl mono card-sub">
            {settings.dataDir} (ревизия настроек v{settings.settingsRevision})
          </td>
        </tr>
      ),
    },
  ]);
  const showSec3 = showSec3Intervals || sec3ExtraRows.length > 0;

  const sec4Keywords = '4. Интерфейс и мобильный UI';
  const sec4Rows = filterRows(sec4Keywords, [
    {
      key: 'sidebarMode',
      keywords: 'Панель меню на ПК сайдбар полная значки скрыта',
      row: (
        <tr>
          <td className="p-label">Панель меню на ПК</td>
          <td className="p-ctrl">
            <div className="seg-group">
              {([['full', 'Полная'], ['icons', 'Значки'], ['hidden', 'Скрыта']] as Array<[SidebarMode, string]>).map(([k, l]) => (
                <button
                  key={k}
                  className={`seg-btn ${settings.sidebarMode === k ? 'active' : ''}`}
                  onClick={() => onChange({ ...settings, sidebarMode: k }, true)}
                >
                  {l}
                </button>
              ))}
            </div>
          </td>
        </tr>
      ),
    },
    makeSwitchRow('Нижняя панель быстрого доступа (<768px)', '', 'mobileBottomBar', 'мобильный телефон нижняя панель'),
    {
      key: 'mobileStatusBarPos',
      keywords: 'Статус-бар расположение снизу сверху скрыть мобильный ПК',
      row: (
        <tr>
          <td className="p-label">
            Статус-бар (расположение)
            <span className="p-hint">Для мобильного и ПК-интерфейса</span>
          </td>
          <td className="p-ctrl">
            <div className="seg-group">
              {([['bottom', 'Снизу'], ['top', 'Сверху'], ['hidden', 'Скрыть']] as Array<[StatusBarPos, string]>).map(([k, l]) => (
                <button
                  key={k}
                  className={`seg-btn ${settings.mobileStatusBarPos === k ? 'active' : ''}`}
                  onClick={() => onChange({ ...settings, mobileStatusBarPos: k }, true)}
                >
                  {l}
                </button>
              ))}
            </div>
          </td>
        </tr>
      ),
    },
    {
      key: 'statusBarButtons',
      keywords: `Кнопки в нижнем статус-баре ${STATUS_BAR_BUTTON_META.map((m) => `${m.shortLabel} ${m.hint}`).join(' ')}`,
      row: (
        <tr>
          <td className="p-label">
            Кнопки в нижнем статус-баре
            <span className="p-hint">Можно также переключать через иконку ⚙ прямо в статус-баре</span>
          </td>
          <td className="p-ctrl">
            <div className="ctrl-pills-wrap">
              {STATUS_BAR_BUTTON_META.map((item) => {
                const active = settings.statusBarButtons.includes(item.id);
                return (
                  <button
                    key={item.id}
                    className={`btn btn-xs ${active ? 'btn-active' : ''}`}
                    onClick={() => onToggleStatusBarButton(item.id)}
                    title={item.hint}
                  >
                    {active ? '✓ ' : '+ '}{item.shortLabel}
                  </button>
                );
              })}
            </div>
          </td>
        </tr>
      ),
    },
    {
      key: 'topBarPresets',
      keywords: `Быстрые пресеты в верхнем баре сценарии шаги запуск 1 клик ${topBarPresets.map((p) => p.label).join(' ')}`,
      row: (
        <tr>
          <td className="p-label">
            Быстрые пресеты в верхнем баре
            <span className="p-hint">Запуск сценариев целиком и отдельных шагов в 1 клик (также через «⚙ Пресеты» сверху или ★ в «Сценариях»)</span>
          </td>
          <td className="p-ctrl">
            {topBarPresets.length > 0 && onToggleTopBarPreset ? (
              <div className="ctrl-pills-wrap">
                {topBarPresets.map((item) => {
                  const active = (settings.topBarPresetIds ?? []).includes(item.id);
                  return (
                    <button
                      key={item.id}
                      type="button"
                      className={`btn btn-xs ${active ? 'btn-active' : ''}`}
                      onClick={() => onToggleTopBarPreset(item.id)}
                      title={item.hint}
                    >
                      {active ? '✓ ' : '+ '}[{item.kind === 'scenario' ? 'СЦ' : 'ШАГ'}] {item.label}
                    </button>
                  );
                })}
              </div>
            ) : (
              <span className="card-sub">Нет доступных пресетов задач или сценариев</span>
            )}
          </td>
        </tr>
      ),
    },
  ]);

  const sec5Keywords = '5. Только Windows трей память SecretStore автозапуск';
  const sec5Rows = filterRows(sec5Keywords, [
    {
      key: 'trayOnClose',
      keywords: 'Сворачивать в системный трей при закрытии X окно',
      row: (
        <tr>
          <td className="p-label">Сворачивать в системный трей при закрытии [X]</td>
          <td className="p-ctrl">
            <button
              className={`switch ${settings.trayOnClose ? 'on' : ''}`}
              onClick={() => onChange({ ...settings, trayOnClose: !settings.trayOnClose }, true)}
              aria-label="Сворачивать в системный трей при закрытии [X]"
            />
          </td>
        </tr>
      ),
    },
    {
      key: 'trimMemoryOnMinimize',
      keywords: 'Освобождать память при сворачивании панель задач трей RAM рабочий набор WebView2',
      row: (
        <tr>
          <td className="p-label">
            Освобождать память при сворачивании (панель задач и трей)
            <span className="p-hint">
              Сбрасывает рабочий набор RAM всех процессов (Rust + WebView2) при сворачивании, снижая память до ~20–30 МБ
            </span>
          </td>
          <td className="p-ctrl">
            <button
              className={`switch ${settings.trimMemoryOnMinimize ?? true ? 'on' : ''}`}
              onClick={() =>
                onChange(
                  { ...settings, trimMemoryOnMinimize: !(settings.trimMemoryOnMinimize ?? true) },
                  true,
                )
              }
              aria-label="Освобождать память при сворачивании"
            />
          </td>
        </tr>
      ),
    },
    {
      key: 'lowGpuMemoryMode',
      keywords: 'Режим экономии GPU Слабый ПК без GPU-процесса RAM CPU рендеринг перезапуск',
      row: (
        <tr>
          <td className="p-label">
            Режим экономии GPU / Слабый ПК (без GPU-процесса)
            <span className="p-hint">
              Отключает отдельный GPU-процесс браузера, экономя ~50 МБ RAM ценой рендеринга на CPU (требует перезапуска)
            </span>
          </td>
          <td className="p-ctrl">
            <button
              className={`switch ${settings.lowGpuMemoryMode ? 'on' : ''}`}
              onClick={() =>
                onChange(
                  { ...settings, lowGpuMemoryMode: !settings.lowGpuMemoryMode },
                  true,
                )
              }
              aria-label="Режим экономии GPU"
            />
          </td>
        </tr>
      ),
    },
    {
      key: 'popupCorner',
      keywords: 'Угол desktop-уведомлений поверх всех окон стопка telegram низ верх право лево',
      row: (
        <tr>
          <td className="p-label">
            Угол desktop-уведомлений (поверх всех окон)
            <span className="p-hint">Стопкой, как в Telegram — даже при свёрнутом в трей окне</span>
          </td>
          <td className="p-ctrl">
            <div className="seg-group">
              {([
                ['bottom-right', 'Низ-право'],
                ['top-right', 'Верх-право'],
                ['bottom-left', 'Низ-лево'],
                ['top-left', 'Верх-лево'],
              ] as Array<[PopupCorner, string]>).map(([val, label]) => (
                <button
                  key={val}
                  className={`seg-btn ${settings.popupCorner === val ? 'active' : ''}`}
                  onClick={() => onChange({ ...settings, popupCorner: val }, true)}
                >
                  {label}
                </button>
              ))}
            </div>
          </td>
        </tr>
      ),
    },
    {
      key: 'smsPopupTimeoutSec',
      keywords: 'Таймаут автоскрытия SMS-уведомлений сек попап',
      row: (
        <tr>
          <td className="p-label">Таймаут автоскрытия SMS-уведомлений (сек)</td>
          <td className="p-ctrl">
            <div className="ctrl-box">
              <input
                type="number"
                min={3}
                max={120}
                className="input mono"
                style={{ width: 74 }}
                value={settings.smsPopupTimeoutSec}
                onChange={(e) =>
                  onChange({
                    ...settings,
                    smsPopupTimeoutSec: Math.max(3, Math.min(120, Number(e.target.value) || 10)),
                  })
                }
              />
            </div>
          </td>
        </tr>
      ),
    },
    {
      key: 'rememberLastBuilderPreset',
      keywords: 'Запоминать последний открытый пресет Конструктора базовый',
      row: (
        <tr>
          <td className="p-label">
            Запоминать последний открытый пресет Конструктора
            <span className="p-hint">При выкл. всегда открывается базовый пресет</span>
          </td>
          <td className="p-ctrl">
            <button
              className={`switch ${settings.rememberLastBuilderPreset ? 'on' : ''}`}
              onClick={() =>
                onChange(
                  { ...settings, rememberLastBuilderPreset: !settings.rememberLastBuilderPreset },
                  true,
                )
              }
              aria-label="Запоминать последний открытый пресет Конструктора"
            />
          </td>
        </tr>
      ),
    },
    {
      key: 'rememberWindowState',
      keywords: 'Запоминать размер позицию полный экран вкладку окна мониторы',
      row: (
        <tr>
          <td className="p-label">
            Запоминать размер, позицию, полный экран и вкладку окна
            <span className="p-hint">Восстанавливается при следующем запуске с проверкой мониторов</span>
          </td>
          <td className="p-ctrl">
            <button
              className={`switch ${settings.rememberWindowState ? 'on' : ''}`}
              onClick={() =>
                onChange({ ...settings, rememberWindowState: !settings.rememberWindowState }, true)
              }
              aria-label="Запоминать размер, позицию, полный экран и вкладку окна"
            />
          </td>
        </tr>
      ),
    },
    {
      key: 'secretMode',
      keywords: 'Шифрование паролей RAS WebDAV DPAPI Argon2 ChaCha20 мастер-пароль перенос',
      row: (
        <tr>
          <td className="p-label">
            Шифрование паролей (RAS / WebDAV)
            <span className="p-hint">Для переноса на другой ПК выберите Argon2 + мастер-пароль</span>
          </td>
          <td className="p-ctrl">
            <div className="seg-group">
              {([
                ['Windows DPAPI', 'Windows DPAPI'],
                ['Argon2 + ChaCha20', 'Argon2 пароль'],
              ] as const).map(([val, label]) => (
                <button
                  key={val}
                  className={`seg-btn ${settings.secretMode === val ? 'active' : ''}`}
                  onClick={() => onChange({ ...settings, secretMode: val }, true)}
                >
                  {label}
                </button>
              ))}
            </div>
          </td>
        </tr>
      ),
    },
    {
      key: 'masterPassword',
      keywords: 'Мастер-пароль перенос между ПК перешифровать PIN WebDAV RAS Telegram Argon2',
      row: (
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
                  onApplyMasterPassword(masterPass);
                  setMasterPass('');
                }}
              >
                Применить
              </button>
              <button
                className="btn"
                title="Перешифровать PIN, WebDAV, RAS и Telegram-токен в переносимый формат Argon2"
                onClick={async () => {
                  if (masterPass.trim().length < 4) {
                    onNotify('Введите мастер-пароль (мин. 4 символа)', 'amber');
                    return;
                  }
                  try {
                    const res = await tauriBridge.settingsMigrateSecretsToArgon2(masterPass);
                    onChange({ ...settings, secretMode: 'Argon2 + ChaCha20' }, true);
                    setMasterPass('');
                    onNotify(res.message, 'emerald');
                  } catch (err) {
                    onNotify(err instanceof Error ? err.message : 'Ошибка миграции секретов', 'rose');
                  }
                }}
              >
                Перешифровать все
              </button>
            </div>
          </td>
        </tr>
      ),
    },
    {
      key: 'autostart',
      keywords: 'Автозапуск Windows --minimized реестр HKCU ярлык Startup исправить путь',
      row: (
        <tr>
          <td className="p-label">
            Автозапуск Windows (--minimized)
            <span className="p-hint">
              {settings.autostartDetail || 'При выборе режима сразу обновляет реестр HKCU / папку Startup'}
            </span>
          </td>
          <td className="p-ctrl">
            <div className="ctrl-box" style={{ flexWrap: 'wrap', gap: 6 }}>
              <div className="seg-group">
                {([
                  ['Выкл', 'Выкл'],
                  ['Реестр HKCU', 'Реестр HKCU'],
                  ['Ярлык Startup', 'Ярлык Startup'],
                ] as const).map(([val, label]) => (
                  <button
                    key={val}
                    className={`seg-btn ${settings.autostart === val ? 'active' : ''}`}
                    onClick={() => onChange({ ...settings, autostart: val }, true)}
                  >
                    {label}
                  </button>
                ))}
              </div>
              {settings.autostartNeedsRepair && onRepairAutostart && (
                <button
                  type="button"
                  className="btn btn-xs btn-amber"
                  onClick={onRepairAutostart}
                  title="Обновить путь к текущему HuaweiE173Studio.exe в автозапуске"
                >
                  🔧 Исправить путь
                </button>
              )}
            </div>
          </td>
        </tr>
      ),
    },
  ]);

  const sec6Keywords = '6. Резервные копии и обновления бэкапы архив восстановление';
  const sec6Rows = filterRows(sec6Keywords, [
    makeSwitchRow('Автобэкап по расписанию', 'settings.json + VACUUM INTO БД + Excel в UserData/Backups/', 'autoBackup', 'бэкап резервная копия'),
    makeSwitchRow('Автоматически выгружать резервные копии в WebDAV', '', 'backupWebdav', 'облако бэкап'),
    {
      key: 'backupPeriodHours',
      keywords: 'Период бэкапа часов бэкап сейчас создать копию',
      row: (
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
              <button className="btn btn-primary" onClick={onCreateBackup}>Бэкап сейчас</button>
            </div>
          </td>
        </tr>
      ),
    },
    makeSwitchRow('Автопроверка обновлений при открытии', 'Использует GitHub Releases (см. раздел 7 ниже)', 'allowGithubCheck', 'обновление github релиз'),
    {
      key: 'restartApp',
      keywords: 'Полный перезапуск программы рестарт exe SQLite WAL',
      row: (
        <tr>
          <td className="p-label">
            Полный перезапуск программы
            <span className="p-hint">Корректно сохраняет настройки и SQLite WAL, затем перезапускает .exe</span>
          </td>
          <td className="p-ctrl">
            <button className="btn btn-solid-danger" onClick={onRestartApp}>
              ↻ Перезапустить программу
            </button>
          </td>
        </tr>
      ),
    },
  ]);
  const showBackupsList = matchesText(sec6Keywords) || matchesText('резервные копии архив восстановить удалить zip UserData Backups');
  const showSec6 = sec6Rows.length > 0 || showBackupsList;

  const showSec7 = matchesText(
    '7. О программе обновления GitHub и CHANGELOG.md версия сборка rc релиз лицензии проверить установить',
  );
  const showSec8 = matchesText(
    '8. Автопересылка и SMS-шлюз Telegram Webhook bot token chat id события фильтр отправителей режим входящие звонки баланс код otp smsforward',
  );
  const showSec8b = matchesText(
    '8б. Автопересылка без бота буфер обмена Telegram Desktop Firefox вкладка deeplink exe фильтр заголовок шаблон задержка',
  );
  const showSec9 = matchesText(
    '9. Планировщик сценариев ежедневно автозапуск по расписанию время запуска ЧЧ ММ сценарий на всех модемах',
  );

  const matchedSectionsCount =
    (sec1Rows.length > 0 ? 1 : 0) +
    (sec2Rows.length > 0 ? 1 : 0) +
    (showSec3 ? 1 : 0) +
    (sec4Rows.length > 0 ? 1 : 0) +
    (sec5Rows.length > 0 ? 1 : 0) +
    (showSec6 ? 1 : 0) +
    (showSec7 ? 1 : 0) +
    (showSec8 ? 1 : 0) +
    (showSec8b ? 1 : 0) +
    (showSec9 ? 1 : 0);

  return (
    <>
      <div className="card">
        <div className="card-body" style={{ padding: '8px 12px' }}>
          <div className="row wrap" style={{ gap: 8, alignItems: 'center' }}>
            <input
              type="search"
              className="input"
              style={{ flex: '1 1 240px', minWidth: 0 }}
              value={searchQuery}
              onChange={(e) => setSearchQuery(e.target.value)}
              placeholder="Поиск по настройкам (например: SMS, PIN, трей, Telegram, бэкап, USSD, GPU)..."
              aria-label="Поиск по настройкам"
            />
            {isSearching && (
              <>
                <span className="pill pill-cyan mono">
                  Разделов: {matchedSectionsCount}
                </span>
                <button
                  type="button"
                  className="btn btn-xs"
                  onClick={() => setSearchQuery('')}
                >
                  ✕ Сбросить
                </button>
              </>
            )}
          </div>
        </div>
      </div>

      {isSearching && matchedSectionsCount === 0 && (
        <div className="card">
          <div className="card-body" style={{ padding: '14px 16px' }}>
            <div className="row wrap" style={{ justifyContent: 'space-between', gap: 10 }}>
              <span className="card-sub">
                По запросу «{searchQuery.trim()}» подходящие настройки не найдены.
              </span>
              <button
                type="button"
                className="btn btn-xs btn-primary"
                onClick={() => setSearchQuery('')}
              >
                Сбросить поиск
              </button>
            </div>
          </div>
        </div>
      )}

      {sec1Rows.length > 0 && (
        <div className="card">
          <div className="card-hdr">
            <span className="card-title">1. Общие настройки (тема, язык, COM-порт, оповещения)</span>
            <span className="pill pill-emerald">Автосохранение</span>
          </div>
          <div className="card-body flush">
            <table className="prop-table">
              <tbody>
                {sec1Rows.map((item) => (
                  <Fragment key={item.key}>{item.row}</Fragment>
                ))}
              </tbody>
            </table>
          </div>
        </div>
      )}

      {sec2Rows.length > 0 && (
        <div className="card">
          <div className="card-hdr">
            <span className="card-title">2. Звуки оповещений (UserData/Sounds/)</span>
          </div>
          <div className="table-wrap">
            <table className="data-table resp-table">
              <thead>
                <tr>
                  <th style={{ width: 210 }}>Событие</th>
                  <th>Источник звука</th>
                  <th style={{ width: 150 }}>Громкость</th>
                  <th className="act" style={{ width: 92 }}>Проверка</th>
                </tr>
              </thead>
              <tbody>
                {sec2Rows.map((item) => (
                  <Fragment key={item.key}>{item.row}</Fragment>
                ))}
              </tbody>
            </table>
          </div>
        </div>
      )}

      {showSec3 && (
        <div className="card">
          <div className="card-hdr">
            <span className="card-title">3. Интервалы энергосбережения и опроса модема (сек)</span>
          </div>
          {showSec3Intervals && (
            <div className="table-wrap">
              <table className="data-table mono resp-table">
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
                    <td data-label="Активный (с)" className="resp-stack">
                      <input type="number" className="input mono" style={{ width: '100%' }} value={settings.intActive} onChange={(e) => onChange({ ...settings, intActive: Number(e.target.value) || 5 })} />
                    </td>
                    <td data-label="Простой (с)" className="resp-stack">
                      <input type="number" className="input mono" style={{ width: '100%' }} value={settings.intIdle} onChange={(e) => onChange({ ...settings, intIdle: Number(e.target.value) || 15 })} />
                    </td>
                    <td data-label="В трее (с)" className="resp-stack">
                      <input type="number" className="input mono" style={{ width: '100%' }} value={settings.intTray} onChange={(e) => onChange({ ...settings, intTray: Number(e.target.value) || 30 })} />
                    </td>
                    <td data-label="Без SIM (с)" className="resp-stack">
                      <input type="number" className="input mono" style={{ width: '100%' }} value={settings.intNoSim} onChange={(e) => onChange({ ...settings, intNoSim: Number(e.target.value) || 60 })} />
                    </td>
                  </tr>
                </tbody>
              </table>
            </div>
          )}
          {sec3ExtraRows.length > 0 && (
            <table
              className="prop-table"
              style={showSec3Intervals ? { borderTop: '1px solid var(--border-card)' } : undefined}
            >
              <tbody>
                {sec3ExtraRows.map((item) => (
                  <Fragment key={item.key}>{item.row}</Fragment>
                ))}
              </tbody>
            </table>
          )}
        </div>
      )}

      {sec4Rows.length > 0 && (
        <div className="card">
          <div className="card-hdr">
            <span className="card-title">4. Интерфейс и мобильный UI</span>
          </div>
          <div className="card-body flush">
            <table className="prop-table">
              <tbody>
                {sec4Rows.map((item) => (
                  <Fragment key={item.key}>{item.row}</Fragment>
                ))}
              </tbody>
            </table>
          </div>
        </div>
      )}

      {sec5Rows.length > 0 && (
        <div className="card">
          <div className="card-hdr">
            <span className="card-title">5. Только Windows (трей, память, SecretStore, автозапуск)</span>
          </div>
          <div className="card-body flush">
            <table className="prop-table">
              <tbody>
                {sec5Rows.map((item) => (
                  <Fragment key={item.key}>{item.row}</Fragment>
                ))}
              </tbody>
            </table>
          </div>
        </div>
      )}

      {showSec6 && (
        <div className="card">
          <div className="card-hdr">
            <span className="card-title">6. Резервные копии и обновления</span>
          </div>
          <div className="card-body flush">
            {sec6Rows.length > 0 && (
              <table className="prop-table">
                <tbody>
                  {sec6Rows.map((item) => (
                    <Fragment key={item.key}>{item.row}</Fragment>
                  ))}
                </tbody>
              </table>
            )}
            {showBackupsList && <BackupsListCard onNotify={onNotify} />}
          </div>
        </div>
      )}

      <div style={showSec7 ? undefined : { display: 'none' }}>
        <AboutUpdateCard
          version={version}
          changelogMd={changelogMd}
          autoCheckOnMount={settings.allowGithubCheck}
          onQuickUpdateRc={onQuickUpdateRc}
          onNotify={onNotify}
        />
      </div>

      <AutomationSettingsCard
        scenarioNames={scenarioNames}
        searchTerms={searchTerms}
        onNotify={onNotify}
      />
    </>
  );
}
