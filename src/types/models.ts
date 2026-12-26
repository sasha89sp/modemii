export const APP_VERSION_FALLBACK = '1.5.3';

export type NavTabId =
  | 'modem'
  | 'multimodem'
  | 'sms'
  | 'ussd'
  | 'calls'
  | 'scenarios'
  | 'contacts'
  | 'at'
  | 'debug'
  | 'webdav'
  | 'settings'
  | 'constructor';

export type ThemeMode = 'system' | 'light' | 'dark';
export type SidebarMode = 'full' | 'icons' | 'hidden';
export type StatusBarPos = 'bottom' | 'top' | 'hidden';
export type LogTag = 'ALL' | 'TX' | 'RX' | 'URC' | 'INFO' | 'WARN' | 'ERR' | 'DIAG';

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
  folder: 'inbox' | 'sent' | 'trash' | string;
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

export interface ScenarioStepDto {
  id: string;
  stepType: string;
  param1: string;
  param2: string;
  param3: string;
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
  trayOnClose: boolean;
  secretMode: string;
  autostart: string;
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
  excelPreset: string;
  excelPresets: string[];
  excelCols: ExcelColumnDto[];
  scenarioRuns: ScenarioRunDto[];
  contacts: ContactDto[];
  webdav: WebDavConfigDto;
  settings: AppSettingsDto;
  constructorState: ConstructorStateDto;
  crashLog: CrashLogInfoDto;
  resources: ResourceMetricsDto;
  subsystems: SubsystemProfileDto[];
  readOnlyWarning?: string | null;
}

export interface ToastItem {
  id: string;
  message: string;
  variant: 'cyan' | 'emerald' | 'amber' | 'rose';
}

export interface PopupAlert {
  id: string;
  kind: 'sms' | 'call';
  title: string;
  subtitle: string;
  phone: string;
  body: string;
}
