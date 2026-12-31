export const APP_VERSION_FALLBACK = '2.0.4';

export type NavTabId =
  | 'modem'
  | 'multimodem'
  | 'sms'
  | 'ussd'
  | 'calls'
  | 'scenarios'
  | 'tasks'
  | 'contacts'
  | 'at'
  | 'debug'
  | 'webdav'
  | 'settings'
  | 'constructor';

export type ThemeMode = 'system' | 'light' | 'dark';
export type ViewportMode = 'desktop' | 'tablet' | 'phone';
export type SidebarMode = 'full' | 'icons' | 'hidden';
export type StatusBarPos = 'bottom' | 'top' | 'hidden';
export type StatusBarButtonId = 'modem_reset' | 'app_restart' | 'copy_session' | 'update_rc';
export const DEFAULT_STATUS_BAR_BUTTONS: StatusBarButtonId[] = [
  'modem_reset',
  'app_restart',
  'copy_session',
  'update_rc',
];
export const STATUS_BAR_BUTTON_META: Array<{ id: StatusBarButtonId; label: string; shortLabel: string; hint: string }> = [
  { id: 'modem_reset', label: 'Перезагрузка модема', shortLabel: '↻ Модем', hint: 'AT^RESET / откат AT+CFUN=1,1' },
  { id: 'app_restart', label: 'Перезагрузка программы', shortLabel: '↻ Программа', hint: 'Сохранение БД и перезапуск .exe' },
  { id: 'copy_session', label: 'Копировать сессию', shortLabel: 'Копир. сессию', hint: 'Полный отчёт текущей сессии в буфер обмена' },
  { id: 'update_rc', label: 'Обновление (RC / Тест)', shortLabel: '↓ Обновить RC', hint: 'Автопроверка, загрузка SHA-256 и установка тестовой версии' },
];
export type PopupCorner = 'bottom-right' | 'top-right' | 'bottom-left' | 'top-left';
export type LogTag = 'ALL' | 'TX' | 'RX' | 'URC' | 'MARK' | 'UI' | 'INFO' | 'WARN' | 'ERR' | 'DIAG';

export interface ApiResult<T> {
  ok: boolean;
  data: T;
  message: string;
  durationMs: number;
}

export interface ModemDto {
  id: string;
  name: string;
  activePort: string;
  voicePort: string;
  rasPort: string;
  online: boolean;
  operator: string;
  netType: string;
  simState: string;
  signalPct: number;
  signalDbm: number;
  csq: number;
  balance: string;
  pollNote: string;
  imei: string;
  imsi: string;
  simNum: string;
  firmware: string;
  cardlock: string;
  lac?: string;
  cellId?: string;
  rxKbps: number;
  txKbps: number;
  checked: boolean;
  progressPct: number;
  progressNote: string;
}

export const EMPTY_MODEM: ModemDto = {
  id: 'none',
  name: 'Нет модема',
  activePort: '—',
  voicePort: '—',
  rasPort: '—',
  online: false,
  operator: 'Модем не подключён',
  netType: '—',
  simState: 'Нажмите «Поиск COM»',
  signalPct: 0,
  signalDbm: -113,
  csq: 0,
  balance: '—',
  pollNote: 'Ожидание подключения USB-модема',
  imei: '—',
  imsi: '—',
  simNum: '—',
  firmware: '—',
  cardlock: '—',
  lac: '—',
  cellId: '—',
  rxKbps: 0,
  txKbps: 0,
  checked: false,
  progressPct: 0,
  progressNote: 'Ожидание',
};

export interface RasConfigDto {
  apn: string;
  dial: string;
  user: string;
  pass: string;
  connected: boolean;
}

export interface SmsMessageDto {
  id: string;
  folder: 'inbox' | 'sent' | 'drafts' | 'trash' | string;
  sender: string;
  cachedLabel: string;
  sourcePort: string;
  date: string;
  text: string;
  unread: boolean;
  selected: boolean;
  partsCount: number;
}

export interface SmsCountersDto {
  simUsed: number;
  simTotal: number;
  modemUsed: number;
  modemTotal: number;
  dbTotal: number;
  cnmi: string;
  cpms: string;
  cdsStatus: string;
  cmtiCount: number;
  tombstonesCount: number;
  lastOffloadSummary: string;
}

export interface SmsSyncResultDto {
  counters: SmsCountersDto;
  messages: SmsMessageDto[];
  addedCount: number;
  readCount: number;
  clearedCount: number;
}

export interface UssdLogDto {
  ts: string;
  cmd: string;
  dcs: string;
  resp: string;
  sourcePort: string;
}

export interface UssdPresetDto {
  id: string;
  code: string;
  title: string;
  dcs: string;
  checked: boolean;
  lastRunAt?: string;
}

export interface AtHistoryEntryDto {
  id: number;
  ts: string;
  modemImei: string;
  port: string;
  cmd: string;
  response: string;
  isError: boolean;
}

export interface CallHistoryDto {
  id: string;
  number: string;
  label: string;
  callType: string;
  dur: string;
  cachedLabel: string;
  sourcePort: string;
  date: string;
  inContacts: boolean;
}

export interface WavFileDto {
  name: string;
  meta: string;
  durationSec: number;
  sizeBytes: number;
}

export interface AudioDevicesDto {
  inputs: string[];
  outputs: string[];
}

export interface ScenarioStepDto {
  id: string;
  stepType: string;
  param1: string;
  param2: string;
  param3: string;
  enabled?: boolean;
  note?: string;
  lastRunAt?: string;
}

export interface CustomStepTemplateDto {
  id: string;
  label: string;
  stepType: string;
  param1: string;
  param2: string;
  param3: string;
  note: string;
}

export interface ScenarioItemDto {
  id: string;
  name: string;
  opFilter: string;
  autoStart: boolean;
  continueOnErr: boolean;
  steps: ScenarioStepDto[];
}

export interface ScenarioListStateDto {
  activeIndex: number;
  items: ScenarioItemDto[];
}

export interface ScenarioProgressEventDto {
  modemId: string;
  pct: number;
  text: string;
  stepId?: string | null;
  stepStatus?: string | null;
  stepCommand?: string | null;
  stepResult?: string | null;
}

export interface ExcelColumnDto {
  key: string;
  title: string;
  enabled: boolean;
}

export interface ScenarioRunDto {
  ts: string;
  cachedLabel: string;
  sourcePort: string;
  num: string;
  balStart: string;
  balEnd: string;
  status: string;
}

export interface ContactDto {
  id: string;
  name: string;
  phone: string;
  source: 'SIM' | 'SQLite' | string;
  slot: string;
  workPhone?: string;
  homePhone?: string;
  email?: string;
  notes?: string;
}

export interface ActivityEventDto {
  seq: number;
  sessionId: string;
  ts: string;
  tag: Exclude<LogTag, 'ALL'> | string;
  source: string;
  activePort: string;
  sourcePort: string;
  message: string;
  durationMs: number | null;
  errorCode: string | null;
}

export interface ActivityPageDto {
  sessionId: string;
  totalCount: number;
  errorCount: number;
  warnCount: number;
  offset: number;
  limit: number;
  hasMore: boolean;
  items: ActivityEventDto[];
}

export interface ResourceMetricsDto {
  cpuTotalPct: number;
  cpuUserPct: number;
  cpuKernelPct: number;
  cpuPeakPct: number;
  ramMb: number;
  ramPrivateMb: number;
  ramPeakMb: number;
  handles: number;
  gdiHandles: number;
  userHandles: number;
}

export interface SubsystemProfileDto {
  name: string;
  calls: number;
  avgMs: number;
  maxMs: number;
  sharePct: number;
  errors: number;
  isBottleneck: boolean;
}

export interface DebugPortDiagnosticDto {
  port: string;
  source: string;
  role: string;
  description: string;
  vidPid: string;
  openMs: number;
  probeMs: number;
  status: string;
  detail: string;
}

export interface DebugEnvironmentDto {
  version: string;
  os: string;
  arch: string;
  dataDir: string;
  readOnly: boolean;
  readOnlyReason?: string | null;
  launchArgs: string;
  startedMinimized: boolean;
  minimizedToTray: boolean;
  trayReady: boolean;
  workerRunning: boolean;
  hotplugActive: boolean;
  autostartMode: string;
  autostartDetail: string;
  autostartNeedsRepair: boolean;
  dbSmsCount: number;
  dbCallsCount: number;
  dbContactsCount: number;
  dbRunsCount: number;
  dbTombstonesCount: number;
  lastScanAt: string;
  lastScanMs: number;
}

export interface DebugTelemetryDto {
  resources: ResourceMetricsDto;
  subsystems: SubsystemProfileDto[];
  crashLog: CrashLogInfoDto;
  env: DebugEnvironmentDto;
  portDiagnostics: DebugPortDiagnosticDto[];
}

export interface StateSyncEventDto {
  modems: ModemDto[];
  activeModemId: string;
  smsMessages: SmsMessageDto[];
  smsCounters: SmsCountersDto;
  callHistory: CallHistoryDto[];
  scenarioRuns?: ScenarioRunDto[];
  reason: string;
}

export type TaskPresetKind = 'calls' | 'ussd' | 'sms' | 'contacts';

export interface TaskPresetColumn {
  key: string;
  title: string;
  visible: boolean;
}

export interface TaskPresetRow {
  id: string;
  checked: boolean;
  target: string;
  paramA: string;
  paramB: string;
  delaySec: number;
  note: string;
  status?: 'idle' | 'running' | 'ok' | 'error';
  lastResult?: string;
}

export interface TaskPresetProfile {
  id: string;
  name: string;
  kind: TaskPresetKind;
  builtin?: boolean;
  columns: TaskPresetColumn[];
  rows: TaskPresetRow[];
}

export interface TaskPresetsStore {
  activePresetId: string;
  profiles: TaskPresetProfile[];
}

export interface WebDavConfigDto {
  provider: string;
  url: string;
  folder: string;
  user: string;
  pass: string;
  syncDb: boolean;
  autoSync: boolean;
  status: string;
}

export interface AppSettingsDto {
  theme: ThemeMode;
  lang: 'ru' | 'en';
  logLevel: 'ERROR' | 'WARN' | 'INFO' | 'DEBUG';
  autoConnect: boolean;
  smsSound: boolean;
  smsPopup: boolean;
  smsAutoDb: boolean;
  smsDeleteAfterDb: boolean;
  callPopup: boolean;
  baud: string;
  manualPort: string;
  autoPin: boolean;
  hasSavedPin: boolean;
  smsSoundFile: string;
  ringSoundFile: string;
  smsVol: number;
  ringVol: number;
  intActive: number;
  intIdle: number;
  intTray: number;
  intNoSim: number;
  sidebarMode: SidebarMode;
  mobileBottomBar: boolean;
  mobileStatusBarPos: StatusBarPos;
  statusBarButtons: StatusBarButtonId[];
  topBarPresetIds?: string[];
  customStepTemplates?: CustomStepTemplateDto[];
  vadRmsThreshold?: number;
  vadMaxWaitSec?: number;
  muteMicInScenario?: boolean;
  delayedBalanceSmsWaitSec?: number;
  balanceCusdResetBefore?: boolean;
  balanceUssdRetrySec?: number;
  balancePostCallCooldownSec?: number;
  trayOnClose: boolean;
  trimMemoryOnMinimize?: boolean;
  lowGpuMemoryMode?: boolean;
  secretMode: string;
  popupCorner: PopupCorner;
  smsPopupTimeoutSec: number;
  rememberLastBuilderPreset: boolean;
  rememberWindowState: boolean;
  lastActiveTab: NavTabId | string;
  autostart: string;
  autostartNeedsRepair?: boolean;
  autostartDetail?: string;
  autoBackup: boolean;
  backupWebdav: boolean;
  backupPeriodHours: number;
  allowGithubCheck: boolean;
  dataDir: string;
  settingsRevision: number;
}

export interface ConstructorWindowRectDto {
  x: number;
  y: number;
  w: number;
  h: number;
  z: number;
}

export interface ConstructorStateDto {
  activePreset: string;
  layout: 'freeform' | 'grid2x2' | 'strip4x1' | 'cols2' | string;
  presets: Record<string, string[]>;
  modules: string[];
  minimized: Record<string, boolean>;
  windows?: Record<string, ConstructorWindowRectDto>;
}

export interface CrashLogInfoDto {
  exists: boolean;
  path: string;
  sizeBytes: number;
}

export interface ScreenshotResultDto {
  saved: boolean;
  path: string;
  note: string;
}

export interface ExportBundleResultDto {
  path: string;
  entriesWritten: number;
  sizeBytes: number;
}

export interface UpdateCheckResultDto {
  currentVersion: string;
  latestVersion: string;
  updateAvailable: boolean;
  releaseUrl: string;
  message: string;
}

export interface AppUpdateCheckResult {
  currentVersion: string;
  currentBuild: number;
  latestVersion: string;
  latestBuild: number;
  latestTag: string;
  isPrerelease: boolean;
  updateAvailable: boolean;
  assetName: string | null;
  assetUrl: string | null;
  assetSize: number | null;
  checksumsUrl: string | null;
  releaseUrl: string;
  releaseNotes: string;
  channel: 'stable' | 'rc' | string;
  source: string;
  message: string;
}

export interface UpdateProgressEvent {
  stage: string;
  progressPct: number;
  downloadedMb: number;
  totalMb: number;
  message: string;
}

export interface OpenLicenseItem {
  name: string;
  license: string;
  purpose: string;
  url: string;
}

export interface AboutBundlePayload {
  appName: string;
  version: string;
  buildNumber: number;
  platform: string;
  arch: string;
  repo: string;
  updatesDir: string;
  changelogMd: string;
  licenses: OpenLicenseItem[];
}

export interface SessionReportResultDto {
  text: string;
  entriesCount: number;
  marksCount: number;
  sizeBytes: number;
}

export interface BootstrapSnapshotDto {
  version: string;
  sessionId: string;
  platform: string;
  changelogMd: string;
  activeModemId: string;
  modems: ModemDto[];
  netMode: string;
  usbComp: string;
  ras: RasConfigDto;
  smsMessages: SmsMessageDto[];
  smsCounters: SmsCountersDto;
  ussdMode: string;
  ussdDcs: string;
  ussdLog: UssdLogDto[];
  ussdPresets: UssdPresetDto[];
  callHistory: CallHistoryDto[];
  wavFiles: WavFileDto[];
  scenarioName: string;
  scenarioOp: string;
  scenarioAutoStart: boolean;
  scenarioContinueOnErr: boolean;
  scenarioSteps: ScenarioStepDto[];
  activeScenarioIdx?: number;
  scenarios?: ScenarioItemDto[];
  excelPreset: string;
  excelPresets: string[];
  excelCols: ExcelColumnDto[];
  excelPresetCols?: Record<string, ExcelColumnDto[]>;
  scenarioNames?: string[];
  scenarioRuns: ScenarioRunDto[];
  contacts: ContactDto[];
  atHistory?: AtHistoryEntryDto[];
  webdav: WebDavConfigDto;
  settings: AppSettingsDto;
  constructorState: ConstructorStateDto;
  crashLog: CrashLogInfoDto;
  resources: ResourceMetricsDto;
  subsystems: SubsystemProfileDto[];
  readOnlyWarning?: string | null;
  taskPresets?: TaskPresetsStore | null;
}

export interface ToastItem {
  id: string;
  message: string;
  variant: 'cyan' | 'emerald' | 'amber' | 'rose';
}

export interface CallStateDto {
  state: 'idle' | 'active' | 'held' | 'dialing' | 'alerting' | 'incoming' | 'waiting' | 'busy' | 'unknown' | string;
  code: number;
  number: string;
  active: boolean;
}

export interface BackupEntryDto {
  name: string;
  kind: 'zip' | 'dir' | string;
  sizeBytes: number;
  modified: string;
}

export interface AutomationConfigDto {
  enabled: boolean;
  forwardSms: boolean;
  forwardMissedCall: boolean;
  telegramEnabled: boolean;
  telegramChatId: string;
  hasTelegramToken: boolean;
  webhookEnabled: boolean;
  webhookUrl: string;
  senderFilter: string;
  smsForwardMode?: 'new_only' | 'all_unread' | string;
  gatewayUseProxyFallback?: boolean;
}

export interface DesktopForwardConfigDto {
  enabled: boolean;
  mode: 'clipboard_only' | 'telegram_deeplink' | 'window_match';
  target: string;
  exeFilter: string;
  titleFilter: string;
  browserTabIndex: number;
  autoSend: boolean;
  template: string;
  contentMode: 'full_text' | 'otp_only';
  senderFilterMode: 'ignore' | 'only';
  senderFilterList: string;
  delayMs: number;
  lastStatus: string;
}

export interface QuickBarPresetItem {
  id: string;
  label: string;
  hint: string;
  kind: 'scenario' | 'step' | 'calls' | 'ussd' | 'sms' | 'contacts';
}

export interface SchedulerConfigDto {
  enabled: boolean;
  timeHhmm: string;
  scenarioName: string;
  runOnAllModems: boolean;
  lastRunDate: string;
}

export interface PopupAlert {
  id: string;
  kind: 'sms' | 'call';
  title: string;
  subtitle: string;
  phone: string;
  body: string;
}
