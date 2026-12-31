import {
  APP_VERSION_FALLBACK,
  type AboutBundlePayload,
  type ActivityPageDto,
  type ApiResult,
  type AppSettingsDto,
  type AppUpdateCheckResult,
  type AudioDevicesDto,
  type AutomationConfigDto,
  type DesktopForwardConfigDto,
  type BackupEntryDto,
  type BootstrapSnapshotDto,
  type CallHistoryDto,
  type CallStateDto,
  type ConstructorStateDto,
  type ContactDto,
  type DebugTelemetryDto,
  type ExcelColumnDto,
  type ExportBundleResultDto,
  type LogTag,
  type ModemDto,
  type PopupAlert,
  type RasConfigDto,
  type ScenarioItemDto,
  type ScenarioListStateDto,
  type ScenarioProgressEventDto,
  type ScenarioRunDto,
  type ScenarioStepDto,
  type SchedulerConfigDto,
  type ScreenshotResultDto,
  type SessionReportResultDto,
  type SmsCountersDto,
  type SmsMessageDto,
  type SmsSyncResultDto,
  type StateSyncEventDto,
  type TaskPresetsStore,
  type UpdateCheckResultDto,
  type UpdateProgressEvent,
  type UssdLogDto,
  type UssdPresetDto,
  type WavFileDto,
  type WebDavConfigDto,
} from '../types/models';
import { activityLogger, nowTimeStr } from './activityLogger';

let previewWavRec: { name: string; startedAt: number } | null = null;

interface TauriInternals {
  invoke?: <T>(cmd: string, args?: Record<string, unknown>) => Promise<T>;
}

interface TauriGlobalApi {
  event?: {
    listen?: <T>(event: string, cb: (ev: { payload: T }) => void) => Promise<() => void>;
  };
}

function getTauriInvoke(): TauriInternals['invoke'] | null {
  const win = window as unknown as { __TAURI_INTERNALS__?: TauriInternals };
  return typeof win.__TAURI_INTERNALS__?.invoke === 'function'
    ? win.__TAURI_INTERNALS__.invoke
    : null;
}

async function listenTauriEvent<T>(
  eventName: string,
  handler: (payload: T) => void,
): Promise<() => void> {
  const win = window as unknown as { __TAURI__?: TauriGlobalApi };
  const listen = win.__TAURI__?.event?.listen;
  if (typeof listen !== 'function') {
    return () => {};
  }
  try {
    return await listen<T>(eventName, (ev) => {
      if (ev?.payload !== undefined) handler(ev.payload);
    });
  } catch {
    return () => {};
  }
}

export function listenUpdateProgress(handler: (ev: UpdateProgressEvent) => void): Promise<() => void> {
  return listenTauriEvent<UpdateProgressEvent>('asrx://update-progress', handler);
}

export function listenStateSync(handler: (ev: StateSyncEventDto) => void): Promise<() => void> {
  return listenTauriEvent<StateSyncEventDto>('asrx://state-sync', handler);
}

export function listenUrcCall(handler: (number: string) => void): Promise<() => void> {
  return listenTauriEvent<string>('asrx://urc-call', handler);
}

export function listenScenarioProgress(
  handler: (ev: ScenarioProgressEventDto) => void,
): Promise<() => void> {
  return listenTauriEvent<ScenarioProgressEventDto>('asrx://scenario-progress', handler);
}

export function listenMultimodemProgress(
  handler: (ev: ScenarioProgressEventDto) => void,
): Promise<() => void> {
  return listenTauriEvent<ScenarioProgressEventDto>('asrx://multimodem-progress', handler);
}

export function listenPopupSync(handler: (popups: PopupAlert[]) => void): Promise<() => void> {
  return listenTauriEvent<PopupAlert[]>('asrx://popup-sync', handler);
}

export function listenPopupAction(
  handler: (payload: { action: string; alert: PopupAlert }) => void,
): Promise<() => void> {
  return listenTauriEvent<{ action: string; alert: PopupAlert }>('asrx://popup-action', handler);
}

export function isTauriRuntime(): boolean {
  return getTauriInvoke() !== null;
}

async function invokeOrFallback<T>(
  cmd: string,
  args: Record<string, unknown>,
  fallback: () => ApiResult<T>,
): Promise<ApiResult<T>> {
  const inv = getTauriInvoke();
  if (inv) {
    return inv<ApiResult<T>>(cmd, args);
  }
  return fallback();
}

const DEFAULT_CHANGELOG = `## [1.5.4] — 2026-12-26 (Быстрый старт, Трей/Хотплаг, Авто-SMS, Отладка и Пресеты задач)
- Ускорен запуск на Windows: убраны внешние запросы Google Fonts и блокирующий powershell.exe из проверки ярлыка автозапуска, а все COM/USB/WebDAV IPC-команды переведены на async spawn_blocking с общим com_mutex.
- В портативный Windows ZIP пакуется только один бинарник HuaweiE173Studio.exe; добавлены Single Instance Mutex + IPC SHOW и запуск --minimized.
- Реализованы фоновый воркер (4-уровневый опрос, WM_DEVICECHANGE USB Hotplug, +CMTI/+CLIP URC, автовыгрузка SMS SM+ME в SQLite, asrx://state-sync) и системный трей с тихим сворачиванием по [X].
- Максимально обогащена «Отладка»: паспорт среды/БД/автозапуска/трея, таблица диагностики COM-портов SetupAPI/SERIALCOMM, сырые AT-команды USSD и живое обновление 1.5с.
- Добавлен экран «Пресеты задач» (таблица задач: Звонки, USSD, SMS, Контакты + свои пресеты, фильтры, CSV, редактирование и пакетное выполнение).

## [1.5.3] — 2026-12-26 (Надёжное самообновление через GitHub Releases)
- Модульная система самообновления (src-tauri/src/updater/): GitHub Releases API + резервный Atom Feed + автоматический откат на локальный SOCKS5h-прокси (10808/10809).
- Каналы обновлений (Stable / RC), честный SemVer + номер сборки, проверка checksums.txt (SHA-256) в реальном времени через событие asrx://update-progress.
- Горячая замена Windows Portable .exe (ZIP-бэкап UserData/, checkpoint WAL, проверка MZ > 500 КБ, откат при сбое копирования, очистка .old.exe и ротация UserData/Updates/).
- Переработаны модули SMS/Звонки/Контакты/Настройки и добавлены перетаскиваемые окна с изменением размера в Конструкторе (11 полноценных модулей).

## [1.5.2] — 2026-12-26 (Этап 2 миграции Rust + Tauri v2: подключение ядра)
- Подключено чистое headless-ядро huawei_e173_studio (default-features = false): SQLite, PortableStorage (UserData/settings.json), SecretStore (DPAPI / Argon2id + ChaCha20Poly1305), SerialSession, PDU, VoiceService, Excel, WebDAV, Updater и Profiler.
- Все 7 модулей src-tauri/src/commands/*.rs переведены на реальные операции без заморозки или поломки ветки отката Slint v1.5.0.
- Добавлен выделенный CI workflow .github/workflows/build-tauri.yml для Windows x64 Portable и баннер режима «только чтение».

## [1.5.1] — 2026-12-26 (Этап 1 миграции Rust + Tauri v2)
- Новый каркас src-tauri/ (Windows Portable + tauri.android.conf.json) при полной заморозке Slint-ветки отката.
- Единая дизайн-система Argus Monitor Obsidian (.prop-table, .data-table, Dark/Light/System) для всех 12 экранов.
- Единая наблюдаемость («Реальный монитор»): activity-ring.jsonl, санитизация PIN/NCK/паролей/токенов, F9 скриншоты, дамп .txt, постраничная история (500/батч).
- Строгое разделение active_port и source_port/cached_label для сохранения доступа к SQLite-истории без SIM.

## [1.5.0] — 2026-11-28 (Slint релиз)
- Автовыгрузка SMS в SQLite, учёт входящих и пропущенных звонков (+CLIP), многочастные UCS-2 SMS (>70 симв. UDH).
- SecretStore (Windows DPAPI / Argon2id + ChaCha20Poly1305), автозапуск Windows (--minimized), умный WebDAV с VACUUM INTO.`;

export function createInitialPreviewSnapshot(): BootstrapSnapshotDto {
  return {
    version: APP_VERSION_FALLBACK,
    sessionId: activityLogger.getSessionId(),
    platform: 'web-preview',
    changelogMd: DEFAULT_CHANGELOG,
    activeModemId: 'm1',
    modems: [
      {
        id: 'm1', name: 'Нет-1', activePort: 'COM4', voicePort: '—', rasPort: '—',
        online: false, operator: 'Нет SIM-карты', netType: 'Нет', simState: 'SIM отсутствует',
        signalPct: 0, signalDbm: -113, csq: 0, balance: '—', pollNote: 'Нет SIM (опрос 60с)',
        imei: 'UNKNOWN_COM4', imsi: '—', simNum: '—', firmware: 'Huawei E173', cardlock: '—',
        rxKbps: 0, txKbps: 0, checked: true, progressPct: 0, progressNote: 'Ожидание',
      },
      {
        id: 'm2', name: 'Нет-2', activePort: 'COM5', voicePort: '—', rasPort: '—',
        online: false, operator: 'Нет SIM-карты', netType: 'Нет', simState: 'SIM отсутствует',
        signalPct: 0, signalDbm: -113, csq: 0, balance: '—', pollNote: 'Нет SIM (опрос 60с)',
        imei: 'UNKNOWN_COM5', imsi: '—', simNum: '—', firmware: 'Huawei E173', cardlock: '—',
        rxKbps: 0, txKbps: 0, checked: true, progressPct: 0, progressNote: 'Ожидание',
      },
      {
        id: 'm3', name: 'Нет-3', activePort: 'COM6', voicePort: '—', rasPort: '—',
        online: false, operator: 'Нет SIM-карты', netType: 'Нет', simState: 'SIM отсутствует',
        signalPct: 0, signalDbm: -113, csq: 0, balance: '—', pollNote: 'Нет SIM (опрос 60с)',
        imei: 'UNKNOWN_COM6', imsi: '—', simNum: '—', firmware: 'Huawei E173', cardlock: '—',
        rxKbps: 0, txKbps: 0, checked: true, progressPct: 0, progressNote: 'Ожидание',
      },
    ],
    netMode: 'Авто 2G/3G CS+PS',
    usbComp: 'Модем+SD (256)',
    ras: { apn: 'internet.mts.ru', dial: '*99#', user: '', pass: '', connected: false },
    smsMessages: [
      {
        id: 's1', folder: 'inbox', sender: '06.МТС Сервис (111)', cachedLabel: 'МТС-1 •5459',
        sourcePort: 'COM22', date: '2026-12-25 19:08', text: 'Ваш номер телефона 79894258592',
        unread: true, selected: false, partsCount: 1,
      },
    ],
    smsCounters: {
      simUsed: 0, simTotal: 5, modemUsed: 0, modemTotal: 23, dbTotal: 1,
      cnmi: '2,1,0,2,0', cpms: '"ME",0,23,"ME",0,23,"ME",0,23',
      cdsStatus: 'ожидание', cmtiCount: 68, tombstonesCount: 75,
      lastOffloadSummary: 'Выгружено в SQLite: +1 (очищено: 1)',
    },
    ussdMode: 'Авто CS+PS',
    ussdDcs: 'DCS 15',
    ussdLog: [
      { ts: '19:10:01', cmd: '*100#', dcs: 'DCS 15', resp: 'Баланс: 18,19р', sourcePort: 'COM22' },
      { ts: '19:09:09', cmd: '*111*0887#', dcs: 'DCS 15', resp: 'Запрос отправлен, по факту регистрации Вы получите SMS', sourcePort: 'COM22' },
      { ts: '15:09:05', cmd: '*100#', dcs: 'DCS 15', resp: 'Баланс: 18,71р', sourcePort: 'COM22' },
    ],
    ussdPresets: [
      { id: 'u1', code: '*100#', title: 'Баланс', dcs: 'DCS 15', checked: true },
      { id: 'u2', code: '*111*0887#', title: 'Мой номер (МТС)', dcs: 'DCS 15', checked: true },
      { id: 'u3', code: '*102#', title: 'Остатки пакетов', dcs: 'DCS 15', checked: true },
    ],
    callHistory: [
      { id: 'ch1', number: '+79154093115', label: '', callType: 'Пропущенный', dur: '00:00', cachedLabel: 'МТС-1 (COM22)', sourcePort: 'COM22', date: '2026-12-23 17:07:15', inContacts: false },
      { id: 'ch2', number: '+78002500890', label: '(02.МТС)', callType: 'Пропущенный', dur: '00:00', cachedLabel: 'МТС-1 (COM22)', sourcePort: 'COM22', date: '2026-12-23 16:38:27', inContacts: true },
      { id: 'ch3', number: '88002500520', label: '', callType: 'Исходящий', dur: '05:20', cachedLabel: 'МТС-1 (COM22)', sourcePort: 'COM22', date: '2026-12-23 16:31:14', inContacts: false },
      { id: 'ch4', number: '+78633092360', label: '(хофф)', callType: 'Исходящий', dur: '00:12', cachedLabel: 'МТС-1 (COM22)', sourcePort: 'COM22', date: '2026-12-25 19:09:57', inContacts: true },
    ],
    wavFiles: [{ name: 'phrase_1.wav', meta: '8 кГц · 16-бит моно · 5.0 с', durationSec: 5.0, sizeBytes: 80044 }],
    scenarioName: 'Проверка номера + Баланс + SMS',
    scenarioOp: '',
    scenarioAutoStart: false,
    scenarioContinueOnErr: true,
    scenarioSteps: [
      { id: 'st1', stepType: 'Номер USSD', param1: '*111*0887#', param2: 'DCS 15', param3: '' },
      { id: 'st2', stepType: 'Баланс', param1: '*100#', param2: 'DCS 15', param3: '' },
      { id: 'st3', stepType: 'Пауза (с)', param1: '2', param2: '', param3: '' },
      { id: 'st4', stepType: 'Баланс', param1: '*100#', param2: 'DCS 15', param3: '' },
    ],
    excelPreset: 'Полный',
    excelPresets: ['Полный', 'Краткий', 'Только баланс'],
    excelCols: [
      { key: 'timestamp', title: 'Дата / время', enabled: true },
      { key: 'modem_label', title: 'Модем', enabled: true },
      { key: 'imei', title: 'IMEI', enabled: true },
      { key: 'imsi', title: 'IMSI', enabled: true },
      { key: 'own_number', title: 'Свой номер', enabled: true },
      { key: 'balance_start', title: 'Баланс до', enabled: true },
      { key: 'balance_end', title: 'Баланс после', enabled: true },
      { key: 'balance_diff', title: 'Разница', enabled: true },
      { key: 'balance_status', title: 'Статус сверки', enabled: true },
    ],
    scenarioRuns: [
      { ts: '2026-12-01 11:51:20', cachedLabel: 'МТС-1 (COM22)', sourcePort: 'COM22', num: '—', balStart: '0.00 ₽', balEnd: '0.00 ₽', status: 'СОВПАЛ' },
      { ts: '2026-11-28 19:23:37', cachedLabel: 'МТС-1 (COM22)', sourcePort: 'COM22', num: '—', balStart: '1.00 ₽', balEnd: '1.00 ₽', status: 'СОВПАЛ' },
      { ts: '2026-11-28 19:21:22', cachedLabel: 'МТС-1 (COM22)', sourcePort: 'COM22', num: '—', balStart: '1.00 ₽', balEnd: '1.00 ₽', status: 'СОВПАЛ' },
    ],
    contacts: [
      { id: 'c1', name: '01.Служба спасения', phone: '112', source: 'SIM', slot: 'SIM #1' },
      { id: 'c2', name: '02.МТС', phone: '88002500890', source: 'SIM', slot: 'SIM #2' },
      { id: 'c3', name: '03.Мои расходы', phone: '*152#', source: 'SIM', slot: 'SIM #3' },
      { id: 'c4', name: '04.Баланс', phone: '*100#', source: 'SIM', slot: 'SIM #4' },
      { id: 'c5', name: '05.Мой номер', phone: '0887', source: 'SIM', slot: 'SIM #5' },
      { id: 'c6', name: '06.МТС Сервис', phone: '*111#', source: 'SIM', slot: 'SIM #6' },
      { id: 'c7', name: '07.Услуги МТС', phone: '0590', source: 'SIM', slot: 'SIM #7' },
      { id: 'c8', name: '08.Выручай', phone: '0880', source: 'SIM', slot: 'SIM #8' },
      { id: 'c9', name: '09.Копия контактов', phone: '*111*4002#', source: 'SIM', slot: 'SIM #9' },
      { id: 'c10', name: 'хофф', phone: '+78633092360', source: 'SQLite', slot: 'SQLite' },
      { id: 'c11', name: 'Основной', phone: '+79894258592', source: 'SQLite', slot: 'SQLite' },
    ],
    webdav: {
      provider: 'Яндекс Диск', url: 'https://webdav.yandex.ru', folder: '/HuaweiE173Studio',
      user: '', pass: '', syncDb: true, autoSync: false, status: 'не настроен',
    },
    settings: {
      theme: 'dark', lang: 'ru', logLevel: 'INFO', autoConnect: true,
      smsSound: true, smsPopup: true, smsAutoDb: true, smsDeleteAfterDb: true, callPopup: true,
      baud: '115200', manualPort: '', autoPin: false, hasSavedPin: false,
      smsSoundFile: 'Системный звук Windows', ringSoundFile: 'Системный звук Windows',
      smsVol: 80, ringVol: 85, intActive: 5, intIdle: 15, intTray: 30, intNoSim: 60,
      sidebarMode: 'full', mobileBottomBar: true, mobileStatusBarPos: 'bottom',
      statusBarButtons: ['modem_reset', 'app_restart', 'copy_session', 'update_rc'],
      topBarPresetIds: [],
      vadRmsThreshold: 380,
      vadMaxWaitSec: 45,
      muteMicInScenario: true,
      delayedBalanceSmsWaitSec: 120,
      balanceCusdResetBefore: false,
      balanceUssdRetrySec: 0,
      balancePostCallCooldownSec: 0,
      trayOnClose: true, trimMemoryOnMinimize: true, lowGpuMemoryMode: false, secretMode: 'Windows DPAPI', popupCorner: 'bottom-right', smsPopupTimeoutSec: 10, rememberLastBuilderPreset: true, rememberWindowState: true, lastActiveTab: 'modem', autostart: 'Выкл', autostartNeedsRepair: false, autostartDetail: 'Автозапуск отключён (по умолчанию)',
      autoBackup: false, backupWebdav: false, backupPeriodHours: 24, allowGithubCheck: false,
      dataDir: 'UserData/', settingsRevision: 23,
    },
    constructorState: {
      activePreset: 'Пресет 15:19',
      layout: 'freeform',
      presets: {
        'Оператор': ['modem', 'sms', 'calls'],
        'Автоматизация': ['ussd', 'modem'],
        'ussd-sms': ['ussd', 'sms'],
        'основа': ['modem', 'ussd', 'sms'],
        'Пресет 22:56': ['ussd', 'sms', 'modem'],
        'Пресет 15:19': ['ussd', 'sms', 'calls', 'modem'],
      },
      modules: ['ussd', 'sms', 'calls', 'modem'],
      minimized: {},
      windows: {
        ussd: { x: 16, y: 16, w: 500, h: 380, z: 1 },
        sms: { x: 532, y: 16, w: 520, h: 380, z: 2 },
        calls: { x: 16, y: 412, w: 500, h: 380, z: 3 },
        modem: { x: 532, y: 412, w: 520, h: 380, z: 4 },
      },
    },
    crashLog: { exists: true, path: 'UserData\\crash.log', sizeBytes: 9648 },
    resources: {
      cpuTotalPct: 0.6, cpuUserPct: 0.5, cpuKernelPct: 0.1, cpuPeakPct: 3.2,
      ramMb: 146.0, ramPrivateMb: 279.2, ramPeakMb: 274.8,
      handles: 512, gdiHandles: 35, userHandles: 39,
    },
    subsystems: [
      { name: 'COM_SCAN', calls: 203, avgMs: 2876.0, maxMs: 38410.2, sharePct: 4, errors: 0, isBottleneck: true },
      { name: 'AT', calls: 50, avgMs: 65.0, maxMs: 280.5, sharePct: 0, errors: 0, isBottleneck: false },
      { name: 'TELEMETRY', calls: 16761, avgMs: 955.5, maxMs: 30158.5, sharePct: 96, errors: 0, isBottleneck: true },
    ],
  };
}

export function createNeutralTauriSnapshot(): BootstrapSnapshotDto {
  const base = createInitialPreviewSnapshot();
  return {
    ...base,
    platform: 'windows',
    activeModemId: '',
    modems: [],
    smsMessages: [],
    smsCounters: {
      simUsed: 0,
      simTotal: 5,
      modemUsed: 0,
      modemTotal: 23,
      dbTotal: 0,
      cnmi: '—',
      cpms: '—',
      cdsStatus: 'ожидание',
      cmtiCount: 0,
      tombstonesCount: 0,
      lastOffloadSummary: 'Загрузка SQLite...',
    },
    ussdLog: [],
    ussdPresets: [],
    callHistory: [],
    wavFiles: [],
    scenarioName: '',
    scenarioSteps: [],
    scenarios: [],
    scenarioNames: [],
    scenarioRuns: [],
    contacts: [],
    crashLog: { exists: false, path: '', sizeBytes: 0 },
    resources: {
      cpuTotalPct: 0,
      cpuUserPct: 0,
      cpuKernelPct: 0,
      cpuPeakPct: 0,
      ramMb: 0,
      ramPrivateMb: 0,
      ramPeakMb: 0,
      handles: 0,
      gdiHandles: 0,
      userHandles: 0,
    },
    subsystems: [],
  };
}

function initForwarder() {
  if (!isTauriRuntime()) return;
  activityLogger.attachTauriForwarder(async (ev) => {
    const inv = getTauriInvoke();
    if (!inv) return;
    await inv('activity_record', {
      tag: ev.tag,
      source: ev.source,
      activePort: ev.activePort,
      sourcePort: ev.sourcePort,
      message: ev.message,
      durationMs: ev.durationMs,
      errorCode: ev.errorCode,
    });
  });
}

initForwarder();

export const tauriBridge = {
  appBootstrap: () =>
    invokeOrFallback<BootstrapSnapshotDto>('app_bootstrap', {}, () => ({
      ok: true,
      data: createInitialPreviewSnapshot(),
      message: 'Снимок загружен',
      durationMs: 2,
    })),

  modemScanPorts: (current: ModemDto[]) =>
    invokeOrFallback<ModemDto[]>('modem_scan_ports', {}, () => ({
      ok: true,
      data: current,
      message: `Поиск COM завершён: ${current.map((m) => m.activePort).join(', ')}`,
      durationMs: 18,
    })),

  modemSetActive: (modemId: string) =>
    invokeOrFallback<string>('modem_set_active', { modemId }, () => ({
      ok: true, data: modemId, message: 'Активный модем изменён', durationMs: 1,
    })),

  modemSetNetMode: (mode: string) =>
    invokeOrFallback<string>('modem_set_net_mode', { mode }, () => ({
      ok: true, data: mode, message: `Режим сети: ${mode}`, durationMs: 12,
    })),

  modemSetUsbComp: (comp: string) =>
    invokeOrFallback<string>('modem_set_usb_comp', { comp }, () => ({
      ok: true, data: comp, message: `USB-композиция: ${comp}`, durationMs: 14,
    })),

  modemSendNck: (nck: string) =>
    invokeOrFallback<string>('modem_send_nck', { nck }, () => {
      if (!/^\d{8}$/.test(nck.trim())) {
        throw new Error('NCK-код должен содержать ровно 8 цифр');
      }
      return { ok: true, data: 'OK', message: 'NCK-код отправлен (маскирован в логах)', durationMs: 24 };
    }),

  modemUnlockSim: (pin?: string, puk?: string, newPin?: string) =>
    invokeOrFallback<string>(
      'modem_unlock_sim',
      { pin: pin ?? null, puk: puk ?? null, newPin: newPin ?? null },
      () => {
        if (puk?.trim()) {
          if (!/^\d{8}$/.test(puk.trim())) throw new Error('PUK-код должен содержать ровно 8 цифр');
          if (!newPin?.trim() || !/^\d{4,8}$/.test(newPin.trim())) throw new Error('Новый PIN должен содержать 4-8 цифр');
          return { ok: true, data: 'SIM-карта успешно разблокирована (CPIN: READY)', message: 'Разблокировка по PUK выполнена', durationMs: 40 };
        }
        if (!pin?.trim() || !/^\d{4,8}$/.test(pin.trim())) throw new Error('PIN должен содержать от 4 до 8 цифр');
        return { ok: true, data: 'SIM-карта успешно разблокирована (CPIN: READY)', message: 'Разблокировка по PIN выполнена', durationMs: 30 };
      },
    ),

  modemPowerAction: (action: 'cfun' | 'reset' | 'usb_reset') =>
    invokeOrFallback<string>('modem_power_action', { action }, () => ({
      ok: true,
      data: action,
      message: action === 'cfun' ? 'AT+CFUN=0/1 выполнен' : action === 'reset' ? 'Перезагрузка модема (AT^RESET)' : 'Запрошен сброс USB (Админ)',
      durationMs: 35,
    })),

  modemToggleRas: (config: RasConfigDto) =>
    invokeOrFallback<RasConfigDto>('modem_toggle_ras', { config }, () => {
      const next = { ...config, connected: !config.connected };
      return { ok: true, data: next, message: next.connected ? 'RAS подключён' : 'RAS отключён', durationMs: 40 };
    }),

  multimodemRename: (modemId: string, name: string, current: ModemDto[]) =>
    invokeOrFallback<ModemDto[]>('multimodem_rename', { modemId, name }, () => ({
      ok: true,
      data: current.map((m) => (m.id === modemId ? { ...m, name: name.trim() } : m)),
      message: `Переименовано: ${name.trim()}`,
      durationMs: 4,
    })),

  multimodemRunBatch: (modemIds: string[], mode: string, scenario: string) =>
    invokeOrFallback<string>('multimodem_run_batch', { modemIds, mode, scenario }, () => ({
      ok: true, data: 'OK', message: `Запуск «${scenario}» (${mode}) на ${modemIds.length} модемах`, durationMs: 25,
    })),

  smsCheckSim: (current: SmsCountersDto) =>
    invokeOrFallback<SmsCountersDto>('sms_check_sim', {}, () => ({
      ok: true, data: current, message: 'Проверка SIM выполнена', durationMs: 16,
    })),

  smsSyncAll: (current: SmsCountersDto, currentMessages: SmsMessageDto[]) =>
    invokeOrFallback<SmsSyncResultDto>('sms_sync_all', {}, () => ({
      ok: true,
      data: {
        counters: { ...current, lastOffloadSummary: 'Синхронизация SIM+Модем завершена (+0 новых)' },
        messages: currentMessages,
        addedCount: 0,
        readCount: currentMessages.length,
        clearedCount: 0,
      },
      message: 'Синхронизация SIM+Модем выполнена',
      durationMs: 32,
    })),

  smsSend: (to: string, text: string, activeModem: ModemDto) =>
    invokeOrFallback<SmsMessageDto>('sms_send', { to, text }, () => {
      const parts = text.length <= 70 ? 1 : Math.ceil(text.length / 67);
      const msg: SmsMessageDto = {
        id: `s_${Date.now()}`,
        folder: 'sent',
        sender: to.trim(),
        cachedLabel: `${activeModem.name} (${activeModem.activePort})`,
        sourcePort: activeModem.activePort,
        date: `2026-12-26 ${nowTimeStr().slice(0, 5)}`,
        text: text.trim(),
        unread: false,
        selected: false,
        partsCount: parts,
      };
      return { ok: true, data: msg, message: `SMS отправлено (${parts} ч.)`, durationMs: 45 };
    }),

  smsMarkRead: (id: string) =>
    invokeOrFallback<boolean>('sms_mark_read', { id }, () => ({
      ok: true, data: true, message: 'Отмечено прочитанным', durationMs: 2,
    })),

  smsMoveTrash: (id: string) =>
    invokeOrFallback<boolean>('sms_move_trash', { id }, () => ({
      ok: true, data: true, message: 'Перемещено в корзину', durationMs: 2,
    })),

  smsSaveDraft: (to: string, text: string) =>
    invokeOrFallback<SmsMessageDto>('sms_save_draft', { to, text }, () => ({
      ok: true,
      data: {
        id: `draft_${Date.now()}`,
        folder: 'drafts',
        sender: to.trim() || 'Без адресата',
        cachedLabel: 'Черновик',
        sourcePort: '',
        date: `2026-12-27 ${nowTimeStr()}`,
        text: text.trim(),
        unread: false,
        selected: false,
        partsCount: 1,
      },
      message: 'Черновик SMS сохранён',
      durationMs: 4,
    })),

  callDelete: (id: string) =>
    invokeOrFallback<boolean>('call_delete', { id }, () => ({
      ok: true, data: true, message: 'Запись удалена', durationMs: 3,
    })),

  callClearAll: () =>
    invokeOrFallback<number>('call_clear_all', {}, () => ({
      ok: true, data: 0, message: 'Журнал звонков очищен', durationMs: 5,
    })),

  smsDeleteSelected: (folder: string, ids: string[]) =>
    invokeOrFallback<number>('sms_delete_selected', { folder, ids }, () => ({
      ok: true, data: ids.length, message: `Удалено: ${ids.length}`, durationMs: 5,
    })),

  smsClearSim: (current: SmsCountersDto) =>
    invokeOrFallback<SmsCountersDto>('sms_clear_sim', {}, () => ({
      ok: true, data: { ...current, simUsed: 0 }, message: 'Память SIM очищена', durationMs: 22,
    })),

  ussdSend: (cmd: string, dcs: string, activePort: string, mode?: string) =>
    invokeOrFallback<UssdLogDto>('ussd_send', { cmd, dcs, mode: mode ?? null }, () => {
      const map: Record<string, string> = {
        '*100#': 'Баланс: 18,19р',
        '*111*0887#': 'Запрос отправлен, по факту регистрации Вы получите SMS',
        '*102#': 'Остатки: 450 мин, 12.4 ГБ, 180 SMS',
      };
      const isCancel = dcs.trim().toUpperCase() === 'CUSD=2';
      const shownCmd = isCancel ? 'AT+CUSD=2' : cmd;
      const resp = isCancel ? 'OK (сессия отменена)' : (map[cmd] ?? `Ответ сети (${cmd}): OK`);
      return {
        ok: true,
        data: { ts: nowTimeStr(), cmd: shownCmd, dcs, resp, sourcePort: activePort },
        message: `USSD ${shownCmd}: ${resp}`,
        durationMs: 110,
      };
    }),

  ussdSavePreset: (title: string, code: string, dcs: string, checked = true) =>
    invokeOrFallback<UssdPresetDto>('ussd_save_preset', { title, code, dcs, checked }, () => ({
      ok: true,
      data: { id: `u_${Date.now()}`, title, code, dcs, checked },
      message: 'USSD-пресет добавлен',
      durationMs: 3,
    })),

  ussdTogglePreset: (id: string, checked: boolean) =>
    invokeOrFallback<boolean>('ussd_toggle_preset', { id, checked }, () => ({
      ok: true, data: checked, message: 'Флаг USSD-пресета сохранён', durationMs: 2,
    })),

  ussdDeletePreset: (id: string) =>
    invokeOrFallback<boolean>('ussd_delete_preset', { id }, () => ({
      ok: true, data: true, message: 'USSD-пресет удалён', durationMs: 2,
    })),

  ussdClearHistory: () =>
    invokeOrFallback<boolean>('ussd_clear_history', {}, () => ({
      ok: true, data: true, message: 'История USSD очищена', durationMs: 2,
    })),

  callDial: (number: string, activeModem: ModemDto) =>
    invokeOrFallback<CallHistoryDto>('call_dial', { number }, () => ({
      ok: true,
      data: {
        id: `ch_${Date.now()}`,
        number,
        label: '',
        callType: 'Исходящий',
        dur: '00:00',
        cachedLabel: `${activeModem.name} (${activeModem.activePort})`,
        sourcePort: activeModem.activePort,
        date: `2026-12-26 ${nowTimeStr()}`,
        inContacts: false,
      },
      message: `Вызов: ${number}`,
      durationMs: 20,
    })),

  callAnswer: (number?: string, activeModem?: ModemDto) =>
    invokeOrFallback<CallHistoryDto>(
      'call_answer',
      { number: number ?? null },
      () => ({
        ok: true,
        data: {
          id: `ch_${Date.now()}`,
          number: number ?? 'Входящий',
          label: '',
          callType: 'Входящий',
          dur: '00:00',
          cachedLabel: activeModem ? `${activeModem.name} (${activeModem.activePort})` : 'COM',
          sourcePort: activeModem?.activePort ?? '',
          date: `2026-12-26 ${nowTimeStr()}`,
          inContacts: false,
        },
        message: `Разговор начат: ${number ?? ''}`,
        durationMs: 15,
      }),
    ),

  callHangup: (number?: string, durationSec?: number) =>
    invokeOrFallback<string>(
      'call_hangup',
      { number: number ?? null, durationSec: durationSec ?? null },
      () => ({
        ok: true, data: 'OK', message: 'Вызов завершён (AT+CHUP)', durationMs: 8,
      }),
    ),

  callPollState: () =>
    invokeOrFallback<CallStateDto>('call_poll_state', {}, () => ({
      ok: true,
      data: { state: 'idle', code: -1, number: '', active: false },
      message: 'idle',
      durationMs: 0,
    })),

  callDtmf: (tone: string) =>
    invokeOrFallback<string>('call_dtmf', { tone }, () => ({
      ok: true, data: tone, message: `DTMF: ${tone}`, durationMs: 6,
    })),

  callCheckCvoice: () =>
    invokeOrFallback<string>('call_check_cvoice', {}, () => ({
      ok: true, data: '^CVOICE: 0', message: 'AT^CVOICE? → 0', durationMs: 9,
    })),

  callSetCvoiceZero: () =>
    invokeOrFallback<string>('call_set_cvoice_zero', {}, () => ({
      ok: true, data: 'OK', message: 'AT^CVOICE=0 → OK', durationMs: 9,
    })),

  callListAudioDevices: () =>
    invokeOrFallback<AudioDevicesDto>('call_list_audio_devices', {}, () => ({
      ok: true,
      data: { inputs: ['По умолчанию'], outputs: ['По умолчанию'] },
      message: 'Аудиоустройства обновлены',
      durationMs: 6,
    })),

  callSetAudioDevice: (output: string) =>
    invokeOrFallback<string>('call_set_audio_device', { output }, () => ({
      ok: true, data: output, message: `Вывод аудио: ${output}`, durationMs: 2,
    })),

  callWavList: (current: WavFileDto[] = []) =>
    invokeOrFallback<WavFileDto[]>('call_wav_list', {}, () => ({
      ok: true, data: current, message: `Библиотека WAV обновлена (${current.length})`, durationMs: 4,
    })),

  callWavImport: (name: string, bytes: number[]) =>
    invokeOrFallback<WavFileDto>('call_wav_import', { name, bytes }, () => {
      const clean = (name.trim().replace(/\.wav$/i, '') || 'imported') + '.wav';
      return {
        ok: true,
        data: { name: clean, meta: '8 кГц · 16-бит моно', durationSec: 1, sizeBytes: bytes.length },
        message: `Импортирован: ${clean}`,
        durationMs: 18,
      };
    }),

  callWavPlay: (name: string, volume = 85) =>
    invokeOrFallback<boolean>('call_wav_play', { name, volume }, () => ({
      ok: true, data: true, message: `Прослушивание: ${name}`, durationMs: 6,
    })),

  callWavInject: (name: string) =>
    invokeOrFallback<number>('call_wav_inject', { name }, () => ({
      ok: true, data: 16000, message: `В линию поставлен WAV: ${name}`, durationMs: 6,
    })),

  callRunVoicePreset: (
    number: string,
    durationSec: number,
    timelineSpec: string,
    stepId?: string,
  ) =>
    invokeOrFallback<string>(
      'call_run_voice_preset',
      { number, durationSec, timelineSpec, stepId: stepId ?? null },
      () => {
        const dur = Math.max(1, Math.min(1800, Math.round(durationSec) || 15));
        const spec = timelineSpec.trim() || '—';
        return {
          ok: true,
          data: `Звонок ${number} (${dur}с, превью: ${spec})`,
          message: `Предпросмотр голосового пресета ${number} (${dur}с)`,
          durationMs: 120,
        };
      },
    ),

  callWavRecord: (name: string) =>
    invokeOrFallback<WavFileDto>('call_wav_record', { name }, () => {
      const clean = (name.trim().replace(/\.wav$/i, '') || 'phrase') + '.wav';
      return {
        ok: true,
        data: { name: clean, meta: '8 кГц · 16-бит моно · 5.0 с', durationSec: 5, sizeBytes: 80044 },
        message: `Записано: ${clean}`,
        durationMs: 50,
      };
    }),

  callWavRecordStart: (name: string) =>
    invokeOrFallback<string>('call_wav_record_start', { name }, () => {
      const clean = (name.trim().replace(/\.wav$/i, '') || 'phrase') + '.wav';
      previewWavRec = { name: clean, startedAt: Date.now() };
      return {
        ok: true,
        data: clean,
        message: `Идёт запись: ${clean}`,
        durationMs: 12,
      };
    }),

  callWavRecordStop: () =>
    invokeOrFallback<WavFileDto>('call_wav_record_stop', {}, () => {
      const rec = previewWavRec;
      previewWavRec = null;
      const clean = rec?.name ?? 'phrase.wav';
      const dur = rec ? Math.max(0.5, (Date.now() - rec.startedAt) / 1000) : 2.5;
      const sizeBytes = Math.round(44 + dur * 16_000);
      return {
        ok: true,
        data: {
          name: clean,
          meta: `8 кГц · 16-бит моно · ${dur.toFixed(1)} с`,
          durationSec: dur,
          sizeBytes,
        },
        message: `Записано: ${clean} (${dur.toFixed(1)} с)`,
        durationMs: 18,
      };
    }),

  callWavDelete: (name: string) =>
    invokeOrFallback<boolean>('call_wav_delete', { name }, () => ({
      ok: true, data: true, message: `Удалено: ${name}`, durationMs: 4,
    })),

  scenarioSelect: (index: number, current: ScenarioItemDto[] = []) =>
    invokeOrFallback<ScenarioListStateDto>('scenario_select', { index }, () => ({
      ok: true,
      data: { activeIndex: index, items: current },
      message: 'Сценарий переключён',
      durationMs: 2,
    })),

  scenarioCreate: (name: string, current: ScenarioItemDto[] = []) =>
    invokeOrFallback<ScenarioListStateDto>('scenario_create', { name }, () => {
      const next: ScenarioItemDto = {
        id: `sc_${Date.now()}`,
        name: name.trim() || `Сценарий #${current.length + 1}`,
        opFilter: '',
        autoStart: false,
        continueOnErr: true,
        steps: [],
      };
      const items = [...current, next];
      return {
        ok: true,
        data: { activeIndex: items.length - 1, items },
        message: `Создан сценарий «${next.name}»`,
        durationMs: 3,
      };
    }),

  scenarioDuplicate: (index: number, current: ScenarioItemDto[] = []) =>
    invokeOrFallback<ScenarioListStateDto>('scenario_duplicate', { index }, () => {
      const src = current[index];
      if (!src) throw new Error('Сценарий не найден');
      const copy: ScenarioItemDto = {
        ...src,
        id: `sc_${Date.now()}`,
        name: `${src.name} (копия)`,
        steps: src.steps.map((s) => ({ ...s })),
      };
      const items = [...current, copy];
      return {
        ok: true,
        data: { activeIndex: items.length - 1, items },
        message: `Создана копия «${copy.name}»`,
        durationMs: 3,
      };
    }),

  scenarioMove: (fromIndex: number, toIndex: number, current: ScenarioItemDto[] = [], activeIndex = 0) =>
    invokeOrFallback<ScenarioListStateDto>('scenario_move', { fromIndex, toIndex }, () => {
      if (fromIndex < 0 || toIndex < 0 || fromIndex >= current.length || toIndex >= current.length) {
        throw new Error('Некорректный индекс сценария');
      }
      const activeId = current[activeIndex]?.id;
      const items = [...current];
      const [moved] = items.splice(fromIndex, 1);
      items.splice(toIndex, 0, moved);
      const nextActive = activeId ? Math.max(0, items.findIndex((s) => s.id === activeId)) : activeIndex;
      return {
        ok: true,
        data: { activeIndex: nextActive, items },
        message: `«${moved.name}» перемещён на позицию #${toIndex + 1}`,
        durationMs: 2,
      };
    }),

  scenarioDelete: (index: number, current: ScenarioItemDto[] = []) =>
    invokeOrFallback<ScenarioListStateDto>('scenario_delete', { index }, () => {
      if (current.length <= 1) throw new Error('Нельзя удалить последний сценарий');
      const items = current.filter((_, i) => i !== index);
      return {
        ok: true,
        data: { activeIndex: Math.min(index, items.length - 1), items },
        message: 'Сценарий удалён',
        durationMs: 3,
      };
    }),

  scenarioStop: () =>
    invokeOrFallback<boolean>('scenario_stop', {}, () => ({
      ok: true, data: true, message: 'Запрошена остановка сценария', durationMs: 1,
    })),

  scenarioSaveHeader: (name: string, opFilter: string, autoStart: boolean, continueOnErr: boolean) =>
    invokeOrFallback<boolean>('scenario_save_header', { name, opFilter, autoStart, continueOnErr }, () => ({
      ok: true, data: true, message: 'Шапка сценария сохранена', durationMs: 4,
    })),

  scenarioSaveSteps: (steps: ScenarioStepDto[]) =>
    invokeOrFallback<ScenarioStepDto[]>('scenario_save_steps', { steps }, () => ({
      ok: true, data: steps, message: 'Шаги сценария обновлены', durationMs: 4,
    })),

  scenarioRun: (activeModem: ModemDto) =>
    invokeOrFallback<ScenarioRunDto>('scenario_run', {}, () => ({
      ok: true,
      data: {
        ts: `2026-12-26 ${nowTimeStr()}`,
        cachedLabel: `${activeModem.name} (${activeModem.activePort})`,
        sourcePort: activeModem.activePort,
        num: activeModem.simNum,
        balStart: '18.19 ₽',
        balEnd: '18.19 ₽',
        status: 'СОВПАЛ',
      },
      message: 'Сценарий выполнен и записан в Excel',
      durationMs: 65,
    })),

  excelSaveColumns: (preset: string, presets: string[], cols: ExcelColumnDto[]) =>
    invokeOrFallback<boolean>('excel_save_columns', { preset, presets, cols }, () => ({
      ok: true, data: true, message: 'Колонки Excel сохранены', durationMs: 4,
    })),

  excelRebuild: () =>
    invokeOrFallback<string>('excel_rebuild', {}, () => ({
      ok: true,
      data: 'UserData/Excel/scenario_results.xlsx',
      message: 'Excel пересобран: scenario_results.xlsx',
      durationMs: 30,
    })),

  contactsAdd: (
    name: string,
    phone: string,
    target: 'sqlite' | 'sim',
    simCount: number,
    extra?: { workPhone?: string; homePhone?: string; email?: string; notes?: string },
  ) =>
    invokeOrFallback<ContactDto>(
      'contacts_add',
      {
        name,
        phone,
        target,
        workPhone: extra?.workPhone ?? null,
        homePhone: extra?.homePhone ?? null,
        email: extra?.email ?? null,
        notes: extra?.notes ?? null,
      },
      () => ({
        ok: true,
        data: {
          id: `c_${Date.now()}`,
          name: name.trim(),
          phone: phone.trim(),
          source: target === 'sim' ? 'SIM' : 'SQLite',
          slot: target === 'sim' ? `SIM #${simCount + 1}` : 'SQLite',
          workPhone: extra?.workPhone ?? '',
          homePhone: extra?.homePhone ?? '',
          email: extra?.email ?? '',
          notes: extra?.notes ?? '',
        },
        message: 'Контакт добавлен',
        durationMs: 6,
      }),
    ),

  contactsUpdate: (
    id: string,
    name: string,
    phone: string,
    extra?: { workPhone?: string; homePhone?: string; email?: string; notes?: string },
  ) =>
    invokeOrFallback<ContactDto>(
      'contacts_update',
      {
        id,
        name,
        phone,
        workPhone: extra?.workPhone ?? null,
        homePhone: extra?.homePhone ?? null,
        email: extra?.email ?? null,
        notes: extra?.notes ?? null,
      },
      () => ({
        ok: true,
        data: {
          id,
          name: name.trim(),
          phone: phone.trim(),
          source: 'SQLite',
          slot: 'SQLite',
          workPhone: extra?.workPhone ?? '',
          homePhone: extra?.homePhone ?? '',
          email: extra?.email ?? '',
          notes: extra?.notes ?? '',
        },
        message: 'Контакт обновлён',
        durationMs: 5,
      }),
    ),

  contactsDelete: (id: string) =>
    invokeOrFallback<boolean>('contacts_delete', { id }, () => ({
      ok: true, data: true, message: 'Контакт удалён (SIM+БД)', durationMs: 6,
    })),

  atSendCommand: (command: string, activeModem: ModemDto) =>
    invokeOrFallback<string[]>('at_send_command', { command }, () => {
      const c = command.trim().toUpperCase();
      const map: Record<string, string[]> = {
        ATI: ['Manufacturer: huawei', 'Model: E173', 'Revision: 11.126.85.00.209', `IMEI: ${activeModem.imei}`, 'OK'],
        'AT+CPIN?': activeModem.online ? ['+CPIN: READY', 'OK'] : ['+CME ERROR: 10 (SIM not inserted)'],
        'AT+CSQ': [activeModem.online ? '+CSQ: 23,99' : '+CSQ: 99,99', 'OK'],
        'AT+CREG?': [activeModem.online ? '+CREG: 0,1' : '+CREG: 0,0', 'OK'],
        'AT+COPS?': [activeModem.online ? '+COPS: 0,0,"MTS RUS",2' : '+COPS: 0', 'OK'],
        'AT^SYSINFO': [activeModem.online ? '^SYSINFO:2,3,0,5,1,,4' : '^SYSINFO:0,0,0,0,255,,0', 'OK'],
        'AT^CARDLOCK?': ['^CARDLOCK: 2,10,0', 'OK'],
      };
      return { ok: true, data: map[c] ?? ['OK'], message: `Выполнена ${c}`, durationMs: 14 };
    }),

  atClearHistory: () =>
    invokeOrFallback<boolean>('at_clear_history', {}, () => ({
      ok: true, data: true, message: 'История AT очищена', durationMs: 2,
    })),

  clipboardCopyText: (text: string) =>
    invokeOrFallback<boolean>('clipboard_copy_text', { text }, () => ({
      ok: true, data: true, message: 'Скопировано в буфер обмена', durationMs: 1,
    })),

  activityQuery: (scope: 'session' | 'history', tagFilter: LogTag, offset = 0, limit = 500) =>
    invokeOrFallback<ActivityPageDto>('activity_query', { scope, tagFilter, offset, limit }, () => ({
      ok: true,
      data: activityLogger.query(scope, tagFilter, offset, limit),
      message: 'Журнал получен',
      durationMs: 2,
    })),

  activityClearSession: () =>
    invokeOrFallback<boolean>('activity_clear_session', {}, () => {
      activityLogger.clearSession();
      return { ok: true, data: true, message: 'Журнал текущей сессии очищен', durationMs: 2 };
    }),

  debugGetTelemetry: (snap: BootstrapSnapshotDto) =>
    invokeOrFallback<DebugTelemetryDto>('debug_get_telemetry', {}, () => ({
      ok: true,
      data: {
        resources: snap.resources,
        subsystems: snap.subsystems,
        crashLog: snap.crashLog,
        env: {
          version: snap.version,
          os: snap.platform,
          arch: 'x86_64',
          dataDir: snap.settings.dataDir,
          readOnly: Boolean(snap.readOnlyWarning),
          readOnlyReason: snap.readOnlyWarning ?? null,
          launchArgs: 'нет',
          startedMinimized: false,
          minimizedToTray: false,
          trayReady: false,
          workerRunning: true,
          hotplugActive: false,
          autostartMode: snap.settings.autostart,
          autostartDetail: 'Web Preview',
          autostartNeedsRepair: false,
          dbSmsCount: snap.smsMessages.length,
          dbCallsCount: snap.callHistory.length,
          dbContactsCount: snap.contacts.length,
          dbRunsCount: snap.scenarioRuns.length,
          dbTombstonesCount: snap.smsCounters.tombstonesCount,
          lastScanAt: nowTimeStr(),
          lastScanMs: 18,
        },
        portDiagnostics: snap.modems.map((m) => ({
          port: m.activePort,
          source: 'Preview',
          role: 'PC UI (AT)',
          description: 'Huawei E173 (Preview)',
          vidPid: '12D1:1001',
          openMs: 4,
          probeMs: 14,
          status: m.online ? 'OK (Huawei AT)' : 'Нет SIM',
          detail: `${m.operator} · ${m.signalPct}%`,
        })),
      },
      message: 'Телеметрия обновлена',
      durationMs: 2,
    })),

  debugRunFullDiag: (port: string) =>
    invokeOrFallback<string>('debug_run_full_diag', {}, () => ({
      ok: true,
      data: `Полная AT-диагностика (15 команд) на ${port}: завершена`,
      message: 'AT-диагностика завершена',
      durationMs: 140,
    })),

  debugCaptureScreenshot: (note = '') =>
    invokeOrFallback<ScreenshotResultDto>('debug_capture_screenshot', { note }, () => {
      const fn = `UserData/Logs/screenshots/screen_${new Date().toISOString().replace(/[:.]/g, '-').slice(0, 19)}.png`;
      return {
        ok: true,
        data: { saved: true, path: fn, note: note || 'Зарегистрирован запрос скриншота F9' },
        message: `F9 Скриншот сохранён: ${fn}`,
        durationMs: 10,
      };
    }),

  debugMarkF8: (activeTab: string, activeModem: string, activePort: string, note = '') =>
    invokeOrFallback<ScreenshotResultDto>(
      'debug_mark_f8',
      { activeTab, activeModem, activePort, note },
      () => {
        const ts = new Date().toISOString().replace('T', ' ').slice(0, 23);
        const fn = `UserData/Logs/screenshots/mark_f8_${new Date().toISOString().replace(/[:.]/g, '-').slice(0, 19)}.png`;
        activityLogger.log('MARK', 'F8', `[F8 · ${ts}] вкладка=${activeTab} | модем=${activeModem} | ${note || 'Визуальная отметка'}`, { activePort });
        return {
          ok: true,
          data: { saved: true, path: fn, note: `F8 · ${ts} · вкладка «${activeTab}»` },
          message: `F8 отметка зафиксирована (${ts} · вкладка «${activeTab}»)`,
          durationMs: 2,
        };
      },
    ),

  debugBuildSessionReport: (
    scope: 'session' | 'history',
    activeTab: string,
    version: string,
    extraHeader = '',
  ) =>
    invokeOrFallback<SessionReportResultDto>(
      'debug_build_session_report',
      { scope, activeTab, extraHeader },
      () => {
        const text = activityLogger.formatTextBundle(scope, version, `ActiveTab: ${activeTab}\n${extraHeader}`.trim());
        return {
          ok: true,
          data: {
            text,
            entriesCount: text.split('\n').length,
            marksCount: 0,
            sizeBytes: text.length,
          },
          message: 'Отчёт сессии сформирован (preview)',
          durationMs: 5,
        };
      },
    ),

  debugExportUnifiedBundle: (
    scope: 'session' | 'history',
    version: string,
    extraHeader: string,
    activeTab = '',
  ) =>
    invokeOrFallback<ExportBundleResultDto>(
      'debug_export_unified_bundle',
      { scope, extraHeader, activeTab },
      () => {
      const content = activityLogger.formatTextBundle(scope, version, extraHeader);
      const blob = new Blob([content], { type: 'text/plain;charset=utf-8' });
      const fn = `unified_dump_${new Date().toISOString().replace(/[:.]/g, '-').slice(0, 19)}.txt`;
      const url = URL.createObjectURL(blob);
      const a = document.createElement('a');
      a.href = url;
      a.download = fn;
      a.click();
      URL.revokeObjectURL(url);
      return {
        ok: true,
        data: { path: `UserData/Logs/${fn}`, entriesWritten: content.split('\n').length, sizeBytes: content.length },
        message: `Экспорт дампа (.txt) выполнен: ${fn}`,
        durationMs: 12,
      };
    }),

  webdavSaveConfig: (config: WebDavConfigDto) =>
    invokeOrFallback<WebDavConfigDto>('webdav_save_config', { config }, () => ({
      ok: true,
      data: { ...config, status: config.url.trim() && config.user.trim() ? 'настроен' : 'не настроен' },
      message: 'Настройки WebDAV сохранены',
      durationMs: 6,
    })),

  webdavAction: (action: 'check' | 'upload' | 'download' | 'sync', current: WebDavConfigDto) =>
    invokeOrFallback<WebDavConfigDto>('webdav_action', { action }, () => ({
      ok: true,
      data: action === 'sync' ? { ...current, status: 'синхронизирован' } : current,
      message:
        action === 'check'
          ? 'Соединение WebDAV: OK'
          : action === 'upload'
            ? 'Выгружено в WebDAV'
            : action === 'download'
              ? 'Загружено из WebDAV'
              : 'Умная синхронизация завершена',
      durationMs: 42,
    })),

  settingsSave: (settings: AppSettingsDto) =>
    invokeOrFallback<AppSettingsDto>('settings_save', { settings }, () => ({
      ok: true,
      data: {
        ...settings,
        autostartNeedsRepair: false,
        settingsRevision: settings.settingsRevision + 1,
      },
      message: 'Сохранено в UserData/settings.tauri.json',
      durationMs: 8,
    })),

  settingsRepairAutostart: () =>
    invokeOrFallback<AppSettingsDto>('settings_repair_autostart', {}, () => ({
      ok: true,
      data: {
        ...createInitialPreviewSnapshot().settings,
        autostartNeedsRepair: false,
        autostartDetail: 'Путь автозапуска актуален (preview)',
      },
      message: 'Путь автозапуска обновлён',
      durationMs: 6,
    })),

  settingsSetMasterPassword: (password: string) =>
    invokeOrFallback<boolean>('settings_set_master_password', { password }, () => ({
      ok: true,
      data: Boolean(password.trim()),
      message: password.trim()
        ? 'Мастер-пароль применён в текущей сессии (preview)'
        : 'Мастер-пароль очищен (preview)',
      durationMs: 4,
    })),

  settingsSavePin: (pin: string) =>
    invokeOrFallback<boolean>('settings_save_pin', { pin }, () => {
      const t = pin.trim();
      if (t && !/^\d{4,8}$/.test(t)) {
        throw new Error('PIN должен содержать 4–8 цифр (либо пусто для сброса)');
      }
      return {
        ok: true,
        data: Boolean(t),
        message: t ? 'PIN сохранён в SecretStore' : 'PIN очищен',
        durationMs: 5,
      };
    }),

  backupCreateNow: () =>
    invokeOrFallback<string>('backup_create_now', {}, () => ({
      ok: true, data: 'UserData/Backups/', message: 'Бэкап создан в UserData/Backups/', durationMs: 28,
    })),

  updaterCheckReleases: () =>
    invokeOrFallback<UpdateCheckResultDto>('updater_check_releases', {}, () => ({
      ok: true,
      data: {
        currentVersion: APP_VERSION_FALLBACK,
        latestVersion: APP_VERSION_FALLBACK,
        updateAvailable: false,
        releaseUrl: 'https://github.com/sasha89sp/modemii/releases',
        message: `Установлена актуальная версия v${APP_VERSION_FALLBACK}`,
      },
      message: 'Проверка обновлений завершена',
      durationMs: 36,
    })),

  checkAppUpdate: async (
    repo: string | null,
    includePrereleases: boolean,
  ): Promise<AppUpdateCheckResult> => {
    const inv = getTauriInvoke();
    if (inv) {
      return inv<AppUpdateCheckResult>('check_app_update', { repo, includePrereleases });
    }
    const cleanRepo = repo?.trim() || 'sasha89sp/modemii';
    const isRc = includePrereleases;
    return {
      currentVersion: APP_VERSION_FALLBACK,
      currentBuild: 0,
      latestVersion: isRc ? '1.5.5-rc.1' : APP_VERSION_FALLBACK,
      latestBuild: isRc ? 42 : 0,
      latestTag: isRc ? 'v1.5.5-rc.1' : `v${APP_VERSION_FALLBACK}`,
      isPrerelease: isRc,
      updateAvailable: isRc,
      assetName: isRc ? 'huawei-e173-studio-portable-x64.zip' : null,
      assetUrl: isRc ? `https://github.com/${cleanRepo}/releases/download/v1.5.5-rc.1/huawei-e173-studio-portable-x64.zip` : null,
      assetSize: isRc ? 14_820_000 : null,
      checksumsUrl: isRc ? `https://github.com/${cleanRepo}/releases/download/v1.5.5-rc.1/checksums.txt` : null,
      releaseUrl: `https://github.com/${cleanRepo}/releases`,
      releaseNotes: isRc
        ? 'Предрелизная сборка RC (web-preview): потоковое скачивание, проверка SHA-256 и горячая замена portable .exe.'
        : 'Установлена актуальная стабильная сборка.',
      channel: isRc ? 'rc' : 'stable',
      source: 'GitHub API (Preview)',
      message: isRc
        ? 'Доступен RC v1.5.5-rc.1 · сборка #42 (Preview)'
        : `Установлена актуальная версия v${APP_VERSION_FALLBACK} (Preview)`,
    };
  },

  downloadAndInstallAppUpdate: async (
    assetUrl: string,
    assetName: string,
    checksumsUrl: string | null,
    onPreviewProgress?: (ev: UpdateProgressEvent) => void,
  ): Promise<string> => {
    const inv = getTauriInvoke();
    if (inv) {
      return inv<string>('download_and_install_app_update', {
        assetUrl,
        assetName,
        checksumsUrl,
      });
    }
    const steps: UpdateProgressEvent[] = [
      { stage: 'checksum', progressPct: 5, downloadedMb: 0, totalMb: 14.1, message: 'Загрузка checksums.txt...' },
      { stage: 'downloading', progressPct: 35, downloadedMb: 4.8, totalMb: 14.1, message: `Скачивание ${assetName}: 4.80 МБ` },
      { stage: 'downloading', progressPct: 72, downloadedMb: 10.6, totalMb: 14.1, message: `Скачивание ${assetName}: 10.60 МБ` },
      { stage: 'verifying', progressPct: 87, downloadedMb: 14.1, totalMb: 14.1, message: 'Проверка контрольной суммы SHA-256...' },
      { stage: 'backing_up', progressPct: 91, downloadedMb: 14.1, totalMb: 14.1, message: 'ZIP-бэкап UserData/ и checkpoint WAL...' },
      { stage: 'applying', progressPct: 96, downloadedMb: 14.1, totalMb: 14.1, message: 'Подготовка горячей замены .exe...' },
      { stage: 'completed', progressPct: 100, downloadedMb: 14.1, totalMb: 14.1, message: 'Предпросмотр: обновление готово (в Tauri .exe перезапустится)' },
    ];
    for (const s of steps) {
      onPreviewProgress?.(s);
      await new Promise((r) => window.setTimeout(r, 220));
    }
    return `Предпросмотр: ${assetName} проверен по SHA-256`;
  },

  openUpdatesFolder: async (): Promise<string> => {
    const inv = getTauriInvoke();
    if (inv) {
      return inv<string>('open_updates_folder', {});
    }
    return 'UserData/Updates';
  },

  getAboutBundle: async (): Promise<AboutBundlePayload> => {
    const inv = getTauriInvoke();
    if (inv) {
      return inv<AboutBundlePayload>('get_about_bundle', {});
    }
    return {
      appName: 'Huawei E173 Studio',
      version: APP_VERSION_FALLBACK,
      buildNumber: 0,
      platform: 'web-preview',
      arch: 'x86_64',
      repo: 'sasha89sp/modemii',
      updatesDir: 'UserData/Updates',
      changelogMd: DEFAULT_CHANGELOG,
      licenses: [
        { name: 'Huawei E173 Studio', license: 'MIT', purpose: 'Основное приложение (Rust + Tauri v2 + React)', url: 'https://github.com/sasha89sp/modemii' },
        { name: 'Tauri v2', license: 'Apache-2.0 / MIT', purpose: 'Кроссплатформенный runtime (Windows / Android)', url: 'https://tauri.app' },
        { name: 'React & TypeScript', license: 'MIT / Apache-2.0', purpose: 'Реактивный интерфейс и типизация', url: 'https://react.dev' },
        { name: 'SQLite / rusqlite', license: 'Public Domain / MIT', purpose: 'Локальное WAL-хранилище SMS и звонков', url: 'https://sqlite.org' },
      ],
    };
  },

  constructorSaveState: (constructorState: ConstructorStateDto) =>
    invokeOrFallback<boolean>('constructor_save_state', { constructorState }, () => ({
      ok: true, data: true, message: 'Конструктор сохранён', durationMs: 2,
    })),

  appRestart: () =>
    invokeOrFallback<boolean>('app_restart', {}, () => {
      window.location.reload();
      return { ok: true, data: true, message: 'Перезапуск...', durationMs: 1 };
    }),

  popupPush: (alert: PopupAlert) =>
    invokeOrFallback<PopupAlert[]>('popup_push', { alert }, () => ({
      ok: true, data: [alert], message: 'OK', durationMs: 1,
    })),

  popupDismiss: (id: string) =>
    invokeOrFallback<PopupAlert[]>('popup_dismiss', { id }, () => ({
      ok: true, data: [], message: 'OK', durationMs: 1,
    })),

  popupGetAll: () =>
    invokeOrFallback<PopupAlert[]>('popup_get_all', {}, () => ({
      ok: true, data: [], message: 'OK', durationMs: 1,
    })),

  popupGetTheme: () =>
    invokeOrFallback<string>('popup_get_theme', {}, () => ({
      ok: true, data: 'dark', message: 'OK', durationMs: 0,
    })),

  popupResize: (height: number) =>
    invokeOrFallback<boolean>('popup_resize', { height }, () => ({
      ok: true, data: true, message: 'OK', durationMs: 0,
    })),

  popupAction: (id: string, action: string) =>
    invokeOrFallback<boolean>('popup_action', { id, action }, () => ({
      ok: true, data: true, message: 'OK', durationMs: 1,
    })),

  testAlertSound: (kind: 'sms' | 'call') =>
    invokeOrFallback<string>('test_alert_sound', { kind }, () => ({
      ok: true, data: `Тест звука (${kind})`, message: `Тест звука (${kind}) — preview`, durationMs: 5,
    })),

  windowSaveActiveTab: (tab: string) =>
    invokeOrFallback<boolean>('window_save_active_tab', { tab }, () => ({
      ok: true, data: true, message: 'OK', durationMs: 1,
    })),

  windowMarkReady: (uiReadyMs?: number) =>
    invokeOrFallback<boolean>('window_mark_ready', { uiReadyMs: uiReadyMs ?? null }, () => ({
      ok: true, data: true, message: 'OK', durationMs: 1,
    })),

  settingsMigrateSecretsToArgon2: (password: string) =>
    invokeOrFallback<number>('settings_migrate_secrets_to_argon2', { password }, () => ({
      ok: true, data: 0, message: 'Секреты перешифрованы в Argon2 (preview)', durationMs: 10,
    })),

  backupList: () =>
    invokeOrFallback<BackupEntryDto[]>('backup_list', {}, () => ({
      ok: true, data: [], message: 'Найдено копий: 0', durationMs: 2,
    })),

  backupRestore: (name: string) =>
    invokeOrFallback<string>('backup_restore', { name }, () => ({
      ok: true, data: name, message: `Восстановление из «${name}» (preview)`, durationMs: 10,
    })),

  automationGetConfig: () =>
    invokeOrFallback<[AutomationConfigDto, SchedulerConfigDto]>('automation_get_config', {}, () => ({
      ok: true,
      data: [
        {
          enabled: false,
          forwardSms: true,
          forwardMissedCall: true,
          telegramEnabled: false,
          telegramChatId: '',
          hasTelegramToken: false,
          webhookEnabled: false,
          webhookUrl: '',
          senderFilter: '',
          smsForwardMode: 'new_only',
          gatewayUseProxyFallback: true,
        },
        {
          enabled: false,
          timeHhmm: '09:00',
          scenarioName: '',
          runOnAllModems: false,
          lastRunDate: '',
        },
      ],
      message: 'OK',
      durationMs: 1,
    })),

  automationSaveConfig: (config: AutomationConfigDto, telegramToken: string | null) =>
    invokeOrFallback<AutomationConfigDto>('automation_save_config', { config, telegramToken }, () => ({
      ok: true,
      data: { ...config, hasTelegramToken: config.hasTelegramToken || Boolean(telegramToken?.trim()) },
      message: 'Правила автопересылки сохранены',
      durationMs: 4,
    })),

  automationTestSend: () =>
    invokeOrFallback<string>('automation_test_send', {}, () => ({
      ok: true, data: 'OK', message: 'Тест отправки (preview)', durationMs: 12,
    })),

  automationDetectTelegramChatId: (telegramToken?: string | null) =>
    invokeOrFallback<string>(
      'automation_detect_telegram_chat_id',
      { telegramToken: telegramToken ?? null },
      () => ({
        ok: true,
        data: '123456789',
        message: 'Найден Chat ID: 123456789 (preview)',
        durationMs: 18,
      }),
    ),

  schedulerSaveConfig: (config: SchedulerConfigDto) =>
    invokeOrFallback<SchedulerConfigDto>('scheduler_save_config', { config }, () => ({
      ok: true, data: config, message: 'Расписание сохранено', durationMs: 4,
    })),

  smsForwardGetConfig: () =>
    invokeOrFallback<DesktopForwardConfigDto>('sms_forward_get_config', {}, () => ({
      ok: true,
      data: {
        enabled: false,
        mode: 'telegram_deeplink',
        target: '',
        exeFilter: 'Telegram.exe',
        titleFilter: '',
        browserTabIndex: 0,
        autoSend: false,
        template: '[{modem}] {sender}: {text}',
        contentMode: 'full_text',
        senderFilterMode: 'ignore',
        senderFilterList: '',
        delayMs: 600,
        lastStatus: '',
      },
      message: 'OK',
      durationMs: 1,
    })),

  smsForwardSaveConfig: (config: DesktopForwardConfigDto) =>
    invokeOrFallback<DesktopForwardConfigDto>('sms_forward_save_config', { config }, () => ({
      ok: true,
      data: config,
      message: 'Настройки автопересылки (буфер / Telegram / окно) сохранены',
      durationMs: 3,
    })),

  smsForwardTest: (config?: DesktopForwardConfigDto) =>
    invokeOrFallback<string>('sms_forward_test', { config: config ?? null }, () => ({
      ok: true,
      data: 'Тестовое сообщение поставлено в очередь (preview)',
      message: 'Тестовое сообщение поставлено в очередь (preview)',
      durationMs: 5,
    })),

  taskPresetsSave: (presets: TaskPresetsStore) =>
    invokeOrFallback<TaskPresetsStore>('task_presets_save', { presets }, () => {
      try {
        localStorage.setItem('e173_task_presets_v1', JSON.stringify(presets));
      } catch {
        // ignore storage quota errors in preview
      }
      return {
        ok: true,
        data: presets,
        message: 'Пресеты задач сохранены',
        durationMs: 2,
      };
    }),
};
