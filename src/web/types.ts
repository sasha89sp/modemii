export type ModuleId =
  | 'dashboard'
  | 'multimodem'
  | 'sms'
  | 'ussd'
  | 'calls'
  | 'scenarios'
  | 'contacts'
  | 'terminal'
  | 'profiler'
  | 'webdav'
  | 'settings'
  | 'builder';

export type NetworkMode = 'auto' | '3g_pref' | '3g_only' | '2g_only';
export type UsbComposition = 'modem_only' | 'modem_sd' | 'factory';
export type SmsFolder = 'inbox' | 'sent' | 'trash';
export type CallDirection = 'incoming' | 'outgoing' | 'missed';
export type LogLevel = 'TX' | 'RX' | 'INFO' | 'WARN' | 'ERR' | 'DIAG';
export type WebDavPreset = 'yandex' | 'mailru' | 'custom';

export interface ModemDevice {
  id: string;
  label: string;
  model: string;
  manufacturer: string;
  portAt: string;
  portAudio: string;
  portRas: string;
  imei: string;
  imsi: string;
  firmware: string;
  cardlock: string;
  operator: string;
  mccMnc: string;
  networkType: string;
  signalPercent: number;
  signalDbm: number;
  simReady: boolean;
  balance: string;
  selectedForBatch: boolean;
  batchProgress: number;
  statusText: string;
}

export interface SmsMessage {
  id: number;
  modemId: string;
  folder: SmsFolder;
  sender: string;
  body: string;
  time: string;
  unread: boolean;
  coding: 'GSM-7' | 'UCS-2' | '8-bit';
  multipart?: string;
  deliveryReport?: boolean;
  pduHash: string;
}

export interface SavedUssd {
  id: string;
  name: string;
  code: string;
  dcs: '15' | '72';
  selectedForBatch: boolean;
}

export interface CallRecord {
  id: number;
  modemLabel: string;
  number: string;
  contactName: string | null;
  direction: CallDirection;
  duration: string;
  time: string;
}

export interface WavPhrase {
  id: string;
  fileName: string;
  durationSec: number;
  sampleRate: string;
  sizeKb: number;
}

export type ScenarioStepType =
  | 'detect_number'
  | 'ussd_query'
  | 'check_balance'
  | 'send_sms'
  | 'pause'
  | 'voice_call'
  | 'send_dtmf';

export interface ScenarioStep {
  id: string;
  type: ScenarioStepType;
  label: string;
  param: string;
  extra?: string;
}

export interface ScenarioDef {
  id: string;
  name: string;
  operatorFilter: string;
  autoRun: boolean;
  errorPolicy: 'stop' | 'continue';
  steps: ScenarioStep[];
}

export interface ScenarioRunRow {
  id: number;
  time: string;
  modemLabel: string;
  imei: string;
  imsi: string;
  scenarioName: string;
  ownNumber: string;
  balStart: number;
  balEnd: number;
  diff: number;
  status: 'СОВПАЛ' | 'НЕ СОВПАЛ';
}

export interface ExcelColumn {
  key: keyof ScenarioRunRow;
  header: string;
  enabled: boolean;
}

export interface ContactItem {
  id: string;
  name: string;
  number: string;
  storage: 'SIM' | 'Локально';
}

export interface OperationLogRow {
  id: number;
  time: string;
  modemLabel: string;
  action: string;
  result: string;
}

export interface SystemLogRow {
  id: number;
  time: string;
  level: LogLevel;
  modemLabel: string;
  message: string;
}

export interface SubsystemProfile {
  name: string;
  calls: number;
  avgMs: number;
  maxMs: number;
  sharePct: number;
  slowCount: number;
  errors: number;
}

export interface BuilderSlot {
  id: Exclude<ModuleId, 'builder'>;
  title: string;
  enabled: boolean;
  span: 1 | 2 | 3;
}

export interface BuilderPreset {
  id: string;
  name: string;
  builtin?: boolean;
  modules: { id: Exclude<ModuleId, 'builder'>; span: 1 | 2 | 3 }[];
}

export interface DetachedWin {
  id: ModuleId;
  title: string;
  x: number;
  y: number;
  w: number;
  h: number;
  z: number;
}
