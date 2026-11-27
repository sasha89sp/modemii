import React, { createContext, useContext, useEffect, useRef, useState } from 'react';
import {
  BUILTIN_BUILDER_PRESETS,
  DEFAULT_EXCEL_COLUMNS,
  INITIAL_BUILDER_SLOTS,
  INITIAL_CALLS,
  INITIAL_CONTACTS,
  INITIAL_MODEMS,
  INITIAL_OPERATIONS,
  INITIAL_RUNS,
  INITIAL_SCENARIOS,
  INITIAL_SMS,
  INITIAL_SUBSYSTEMS,
  INITIAL_SYSTEM_LOG,
  INITIAL_USSD,
  INITIAL_WAV_PHRASES,
} from './initialState';
import type {
  BuilderPreset,
  BuilderSlot,
  CallRecord,
  ContactItem,
  DetachedWin,
  ExcelColumn,
  LogLevel,
  ModemDevice,
  ModuleId,
  NetworkMode,
  OperationLogRow,
  SavedUssd,
  ScenarioDef,
  ScenarioRunRow,
  SmsFolder,
  SmsMessage,
  SubsystemProfile,
  SystemLogRow,
  UsbComposition,
  WavPhrase,
  WebDavPreset,
} from './types';

export interface AppSettingsState {
  baudRate: number;
  autoConnect: boolean;
  minimizeToTray: boolean;
  pollActiveSec: number;
  pollIdleSec: number;
  pollTraySec: number;
  smsSoundEnabled: boolean;
  smsSoundVolume: number;
  smsPopupEnabled: boolean;
  deleteSmsFromModem: boolean;
  callRingtoneEnabled: boolean;
  callRingtoneVolume: number;
}

export interface WebDavState {
  preset: WebDavPreset;
  url: string;
  username: string;
  appPassword: string;
  remoteDir: string;
  autoSync: boolean;
  includeDb: boolean;
  status: string;
  lastSynced: string;
}

interface StudioContextValue {
  theme: 'dark' | 'light';
  toggleTheme: () => void;
  deviceMode: 'desktop' | 'mobile';
  setDeviceMode: (m: 'desktop' | 'mobile') => void;
  activeTab: ModuleId;
  setActiveTab: (id: ModuleId) => void;
  sidebarCollapsed: boolean;
  setSidebarCollapsed: React.Dispatch<React.SetStateAction<boolean>>;
  mobileDrawerOpen: boolean;
  setMobileDrawerOpen: React.Dispatch<React.SetStateAction<boolean>>;
  minimizedToTray: boolean;
  setMinimizedToTray: (v: boolean) => void;
  builderFullscreen: boolean;
  setBuilderFullscreen: React.Dispatch<React.SetStateAction<boolean>>;

  // Modems & Network
  modems: ModemDevice[];
  activeModemId: string;
  activeModem: ModemDevice;
  setActiveModemId: (id: string) => void;
  renameModem: (id: string, label: string) => void;
  toggleModemBatch: (id: string) => void;
  batchRunning: boolean;
  batchMode: 'parallel' | 'sequential';
  setBatchMode: (m: 'parallel' | 'sequential') => void;
  batchDelaySec: number;
  setBatchDelaySec: (n: number) => void;
  runBatchScenario: (scenarioId: string) => void;
  stopBatchScenario: () => void;

  netMode: NetworkMode;
  setNetMode: (mode: NetworkMode) => void;
  usbComp: UsbComposition;
  setUsbComp: (comp: UsbComposition) => void;
  rasConnected: boolean;
  rasProfile: { apn: string; dialNumber: string; username: string; password: string };
  setRasProfile: React.Dispatch<React.SetStateAction<{ apn: string; dialNumber: string; username: string; password: string }>>;
  toggleRas: () => void;
  sendNckUnlock: (code: string) => void;
  rebootActiveModem: () => void;

  // SMS
  smsFolder: SmsFolder;
  setSmsFolder: (f: SmsFolder) => void;
  smsList: SmsMessage[];
  tombstoneCount: number;
  cmtiCount: number;
  lastSmsSync: string;
  sendSms: (to: string, body: string, deliveryReport: boolean) => void;
  syncSmsNow: () => void;
  markSmsRead: (ids: number[]) => void;
  moveSmsFolder: (ids: number[], folder: SmsFolder) => void;
  deleteSmsForever: (ids: number[]) => void;

  // USSD
  ussdList: SavedUssd[];
  ussdLog: string[];
  ussdBatchRunning: boolean;
  sendUssd: (code: string, dcs: '15' | '72') => void;
  closeUssdSession: () => void;
  addSavedUssd: (name: string, code: string, dcs: '15' | '72') => void;
  deleteSavedUssd: (id: string) => void;
  toggleUssdBatchCheck: (id: string) => void;
  runUssdBatch: (pauseSec: number, repeats: number) => void;
  stopUssdBatch: () => void;

  // Voice & Calls
  dialNumber: string;
  setDialNumber: (v: string) => void;
  callActive: boolean;
  callDurationSec: number;
  cvoiceEnabled: boolean;
  enableCvoice: () => void;
  muteMic: boolean;
  setMuteMic: React.Dispatch<React.SetStateAction<boolean>>;
  muteSpk: boolean;
  setMuteSpk: React.Dispatch<React.SetStateAction<boolean>>;
  pcmTx: number;
  pcmRx: number;
  startOrHangupCall: (num?: string) => void;
  sendDtmf: (digits: string) => void;
  callHistory: CallRecord[];
  deleteCallRecord: (id: number) => void;
  wavPhrases: WavPhrase[];
  playWavInCall: (fileName: string) => void;
  addWavPhrase: (fileName: string) => void;
  deleteWavPhrase: (id: string) => void;

  // Scenarios & Excel
  scenarios: ScenarioDef[];
  setScenarios: React.Dispatch<React.SetStateAction<ScenarioDef[]>>;
  scenarioRunning: boolean;
  activeScenarioStatus: string;
  scenarioLiveLog: string[];
  scenarioRuns: ScenarioRunRow[];
  runSingleScenario: (scenarioId: string) => void;
  excelColumns: ExcelColumn[];
  setExcelColumns: React.Dispatch<React.SetStateAction<ExcelColumn[]>>;
  rebuildExcel: () => void;

  // Contacts
  contacts: ContactItem[];
  addContact: (name: string, number: string, storage: 'SIM' | 'Локально') => void;
  deleteContact: (id: string) => void;
  resolveContactName: (number: string) => string | null;

  // Terminal & Logs
  operations: OperationLogRow[];
  systemLog: SystemLogRow[];
  sendAtCommand: (cmd: string) => void;
  clearSystemLog: () => void;

  // Profiler
  profilerEnabled: boolean;
  setProfilerEnabled: (on: boolean) => void;
  profMetrics: {
    cpuTotal: number;
    cpuUser: number;
    cpuKernel: number;
    cpuPeak: number;
    ramWorkingSet: number;
    ramPrivate: number;
    ramPeak: number;
    handles: number;
    gdi: number;
    userObj: number;
  };
  subsystems: SubsystemProfile[];

  // WebDAV
  webdav: WebDavState;
  setWebdav: React.Dispatch<React.SetStateAction<WebDavState>>;
  testWebdavConnection: () => void;
  syncWebdav: (mode: 'upload' | 'download' | 'smart') => void;

  // Settings
  settings: AppSettingsState;
  setSettings: React.Dispatch<React.SetStateAction<AppSettingsState>>;

  // Builder & Detached Windows
  builderSlots: BuilderSlot[];
  builderPresets: BuilderPreset[];
  activePresetId: string;
  toggleBuilderSlot: (id: Exclude<ModuleId, 'builder'>) => void;
  setBuilderSpan: (id: Exclude<ModuleId, 'builder'>, span: 1 | 2 | 3) => void;
  moveBuilderSlot: (id: Exclude<ModuleId, 'builder'>, dir: -1 | 1) => void;
  applyBuilderPreset: (presetId: string) => void;
  saveCustomBuilderPreset: (name: string) => void;
  deleteBuilderPreset: (presetId: string) => void;

  detachedWindows: DetachedWin[];
  openDetachedWindow: (id: ModuleId, title: string) => void;
  closeDetachedWindow: (id: ModuleId) => void;
  focusDetachedWindow: (id: ModuleId) => void;
  moveDetachedWindow: (id: ModuleId, x: number, y: number) => void;

  // Popups & Toast
  incomingCallPopup: boolean;
  setIncomingCallPopup: (v: boolean) => void;
  incomingSmsPopup: boolean;
  setIncomingSmsPopup: (v: boolean) => void;
  toastMessage: string | null;
  notify: (msg: string) => void;
}

const StudioContext = createContext<StudioContextValue | null>(null);

function nowTime() {
  return new Date().toTimeString().slice(0, 8);
}

function nowShort() {
  return new Date().toTimeString().slice(0, 5);
}

export function StudioProvider({ children }: { children: React.ReactNode }) {
  const [theme, setTheme] = useState<'dark' | 'light'>('dark');
  const [deviceMode, setDeviceMode] = useState<'desktop' | 'mobile'>('desktop');
  const [activeTab, setActiveTab] = useState<ModuleId>('dashboard');
  const [sidebarCollapsed, setSidebarCollapsed] = useState(false);
  const [mobileDrawerOpen, setMobileDrawerOpen] = useState(false);
  const [minimizedToTray, setMinimizedToTray] = useState(false);
  const [builderFullscreen, setBuilderFullscreen] = useState(false);

  const [modems, setModems] = useState<ModemDevice[]>(INITIAL_MODEMS);
  const [activeModemId, setActiveModemId] = useState<string>('m1');
  const [batchRunning, setBatchRunning] = useState(false);
  const [batchMode, setBatchMode] = useState<'parallel' | 'sequential'>('parallel');
  const [batchDelaySec, setBatchDelaySec] = useState(3);
  const batchTimerRef = useRef<number | null>(null);

  const [netMode, setNetModeState] = useState<NetworkMode>('auto');
  const [usbComp, setUsbCompState] = useState<UsbComposition>('modem_sd');
  const [rasConnected, setRasConnected] = useState(false);
  const [rasProfile, setRasProfile] = useState({
    apn: 'internet.mts.ru',
    dialNumber: '*99#',
    username: 'mts',
    password: 'mts',
  });

  const [smsFolder, setSmsFolder] = useState<SmsFolder>('inbox');
  const [smsList, setSmsList] = useState<SmsMessage[]>(INITIAL_SMS);
  const [tombstoneCount, setTombstoneCount] = useState(3);
  const [cmtiCount, setCmtiCount] = useState(14);
  const [lastSmsSync, setLastSmsSync] = useState('14:22:08');

  const [ussdList, setUssdList] = useState<SavedUssd[]>(INITIAL_USSD);
  const [ussdLog, setUssdLog] = useState<string[]>([
    '> AT+CUSD=1,"AA180C3602",15',
    '< +CUSD: 0,"Баланс: 450.00 р. Номер: +79180001122",72',
  ]);
  const [ussdBatchRunning, setUssdBatchRunning] = useState(false);
  const ussdBatchRef = useRef<number | null>(null);

  const [dialNumber, setDialNumber] = useState('+79185550192');
  const [callActive, setCallActive] = useState(false);
  const [callDurationSec, setCallDurationSec] = useState(0);
  const [cvoiceEnabled, setCvoiceEnabled] = useState(true);
  const [muteMic, setMuteMic] = useState(false);
  const [muteSpk, setMuteSpk] = useState(false);
  const [pcmTx, setPcmTx] = useState(0);
  const [pcmRx, setPcmRx] = useState(0);
  const [callHistory, setCallHistory] = useState<CallRecord[]>(INITIAL_CALLS);
  const [wavPhrases, setWavPhrases] = useState<WavPhrase[]>(INITIAL_WAV_PHRASES);

  const [scenarios, setScenarios] = useState<ScenarioDef[]>(INITIAL_SCENARIOS);
  const [scenarioRunning, setScenarioRunning] = useState(false);
  const [activeScenarioStatus, setActiveScenarioStatus] = useState('Ожидание');
  const [scenarioLiveLog, setScenarioLiveLog] = useState<string[]>([
    '[14:05:01] Запуск «Проверка номера + Баланс + SMS» на МТС-1 (COM3)',
    '[14:05:04] Шаг 1: Номер +79180001122, баланс ДО = 450.00 ₽',
    '[14:05:18] Шаг 5: Баланс ПОСЛЕ = 450.00 ₽ -> СОВПАЛ (0.00 ₽)',
  ]);
  const [scenarioRuns, setScenarioRuns] = useState<ScenarioRunRow[]>(INITIAL_RUNS);
  const [excelColumns, setExcelColumns] = useState<ExcelColumn[]>(DEFAULT_EXCEL_COLUMNS);

  const [contacts, setContacts] = useState<ContactItem[]>(INITIAL_CONTACTS);
  const [operations, setOperations] = useState<OperationLogRow[]>(INITIAL_OPERATIONS);
  const [systemLog, setSystemLog] = useState<SystemLogRow[]>(INITIAL_SYSTEM_LOG);

  const [profilerEnabled, setProfilerEnabled] = useState(false);
  const [profMetrics, setProfMetrics] = useState({
    cpuTotal: 0.4,
    cpuUser: 0.3,
    cpuKernel: 0.1,
    cpuPeak: 1.8,
    ramWorkingSet: 18.4,
    ramPrivate: 12.1,
    ramPeak: 21.6,
    handles: 142,
    gdi: 28,
    userObj: 19,
  });
  const [subsystems] = useState<SubsystemProfile[]>(INITIAL_SUBSYSTEMS);

  const [webdav, setWebdav] = useState<WebDavState>({
    preset: 'yandex',
    url: 'https://webdav.yandex.ru',
    username: 'modem.sync@yandex.ru',
    appPassword: '••••••••••••',
    remoteDir: '/HuaweiE173Studio',
    autoSync: true,
    includeDb: false,
    status: 'WebDAV OK',
    lastSynced: '14:18',
  });

  const [settings, setSettings] = useState<AppSettingsState>({
    baudRate: 115200,
    autoConnect: true,
    minimizeToTray: true,
    pollActiveSec: 5,
    pollIdleSec: 15,
    pollTraySec: 30,
    smsSoundEnabled: true,
    smsSoundVolume: 80,
    smsPopupEnabled: true,
    deleteSmsFromModem: false,
    callRingtoneEnabled: true,
    callRingtoneVolume: 85,
  });

  const [builderSlots, setBuilderSlots] = useState<BuilderSlot[]>(INITIAL_BUILDER_SLOTS);
  const [builderPresets, setBuilderPresets] = useState<BuilderPreset[]>(BUILTIN_BUILDER_PRESETS);
  const [activePresetId, setActivePresetId] = useState<string>('operator');

  const [detachedWindows, setDetachedWindows] = useState<DetachedWin[]>([]);
  const nextZRef = useRef(60);

  const [incomingCallPopup, setIncomingCallPopup] = useState(false);
  const [incomingSmsPopup, setIncomingSmsPopup] = useState(false);
  const [toastMessage, setToastMessage] = useState<string | null>(null);
  const toastTimerRef = useRef<number | null>(null);

  const activeModem = modems.find((m) => m.id === activeModemId) ?? modems[0];

  useEffect(() => {
    document.documentElement.classList.toggle('dark', theme === 'dark');
  }, [theme]);

  const notify = (msg: string) => {
    setToastMessage(msg);
    if (toastTimerRef.current) window.clearTimeout(toastTimerRef.current);
    toastTimerRef.current = window.setTimeout(() => setToastMessage(null), 2600);
  };

  const pushSystemLog = (level: LogLevel, message: string, modemLabel?: string) => {
    setSystemLog((prev) => [
      { id: Date.now() + Math.random(), time: nowTime(), level, modemLabel: modemLabel ?? activeModem.label, message },
      ...prev.slice(0, 120),
    ]);
  };

  const pushOperation = (action: string, result: string, modemLabel?: string) => {
    setOperations((prev) => [
      { id: Date.now() + Math.random(), time: nowTime(), modemLabel: modemLabel ?? activeModem.label, action, result },
      ...prev.slice(0, 80),
    ]);
  };

  // Live audio PCM counters & opt-in profiler ticks
  useEffect(() => {
    if (!callActive && !profilerEnabled) return;
    const id = window.setInterval(() => {
      if (callActive) {
        setCallDurationSec((s) => s + 1);
        setPcmTx((v) => v + (muteMic ? 0 : 16000));
        setPcmRx((v) => v + (muteSpk ? 0 : 16000));
      }
      if (profilerEnabled) {
        setProfMetrics((prev) => {
          const user = Number((0.2 + Math.random() * 0.5).toFixed(1));
          const kernel = Number((0.1 + Math.random() * 0.2).toFixed(1));
          const total = Number((user + kernel).toFixed(1));
          const ws = Number((18.1 + Math.random() * 0.7).toFixed(1));
          return {
            ...prev,
            cpuUser: user,
            cpuKernel: kernel,
            cpuTotal: total,
            cpuPeak: Math.max(prev.cpuPeak, total),
            ramWorkingSet: ws,
            ramPrivate: Number((ws - 6.1).toFixed(1)),
            ramPeak: Math.max(prev.ramPeak, ws),
          };
        });
      }
    }, 1000);
    return () => window.clearInterval(id);
  }, [callActive, muteMic, muteSpk, profilerEnabled]);

  const toggleTheme = () => setTheme((t) => (t === 'dark' ? 'light' : 'dark'));

  const renameModem = (id: string, label: string) => {
    setModems((prev) => prev.map((m) => (m.id === id ? { ...m, label } : m)));
  };

  const toggleModemBatch = (id: string) => {
    setModems((prev) =>
      prev.map((m) => (m.id === id && m.simReady ? { ...m, selectedForBatch: !m.selectedForBatch } : m))
    );
  };

  const stopBatchScenario = () => {
    if (batchTimerRef.current) window.clearTimeout(batchTimerRef.current);
    setBatchRunning(false);
    setActiveScenarioStatus('Остановлено');
    setModems((prev) => prev.map((m) => (m.simReady ? { ...m, batchProgress: 0, statusText: 'Готов' } : m)));
    notify('Групповой запуск остановлен');
  };

  const runBatchScenario = (scenarioId: string) => {
    const sc = scenarios.find((s) => s.id === scenarioId) ?? scenarios[0];
    const targets = modems.filter((m) => m.selectedForBatch && m.simReady);
    if (targets.length === 0) {
      notify('Выберите хотя бы один модем с готовой SIM');
      return;
    }
    setBatchRunning(true);
    setActiveScenarioStatus(`${sc.name} (${targets.length})`);
    setModems((prev) =>
      prev.map((m) =>
        m.selectedForBatch && m.simReady ? { ...m, batchProgress: 25, statusText: `Шаг 1: USSD (${batchMode === 'parallel' ? 'паралл.' : 'очередь'})` } : m
      )
    );
    pushOperation(`Групповой запуск: ${sc.name}`, `${targets.length} мод. (${batchMode})`, 'Мультимодем');

    batchTimerRef.current = window.setTimeout(() => {
      setModems((prev) =>
        prev.map((m) =>
          m.selectedForBatch && m.simReady ? { ...m, batchProgress: 70, statusText: 'Шаг 2: Сверка баланса...' } : m
        )
      );
      batchTimerRef.current = window.setTimeout(() => {
        setBatchRunning(false);
        setActiveScenarioStatus('Завершён');
        setModems((prev) =>
          prev.map((m) =>
            m.selectedForBatch && m.simReady ? { ...m, batchProgress: 100, statusText: 'Готово (Excel обновлён)' } : m
          )
        );
        const newRows: ScenarioRunRow[] = targets.map((m, idx) => ({
          id: Date.now() + idx,
          time: nowShort(),
          modemLabel: m.label,
          imei: m.imei,
          imsi: m.imsi,
          scenarioName: sc.name,
          ownNumber: m.id === 'm1' ? '+79180001122' : '+79035554433',
          balStart: m.id === 'm1' ? 450 : 180.5,
          balEnd: m.id === 'm1' ? 450 : 180.5,
          diff: 0,
          status: 'СОВПАЛ',
        }));
        setScenarioRuns((prev) => [...newRows, ...prev]);
        notify(`Групповой сценарий завершён (${targets.length} мод.). Обновлён scenario_results.xlsx`);
      }, 900);
    }, 750);
  };

  const setNetMode = (mode: NetworkMode) => {
    setNetModeState(mode);
    const cmdMap: Record<NetworkMode, string> = {
      auto: 'AT^SYSCFG=2,2,3FFFFFFF,1,2',
      '3g_pref': 'AT^SYSCFG=2,2,3FFFFFFF,1,2',
      '3g_only': 'AT^SYSCFG=14,2,3FFFFFFF,1,2',
      '2g_only': 'AT^SYSCFG=13,1,3FFFFFFF,1,2',
    };
    pushSystemLog('TX', cmdMap[mode]);
    pushSystemLog('RX', 'OK');
    pushOperation('Смена режима сети', cmdMap[mode]);
    notify(`Отправлено ${cmdMap[mode]}`);
  };

  const setUsbComp = (comp: UsbComposition) => {
    setUsbCompState(comp);
    const map: Record<UsbComposition, string> = {
      modem_only: 'AT^U2DIAG=0',
      modem_sd: 'AT^U2DIAG=256',
      factory: 'AT^U2DIAG=255',
    };
    pushSystemLog('TX', map[comp]);
    pushSystemLog('RX', 'OK');
    pushOperation('USB-композиция', map[comp]);
    notify(`Применена команда ${map[comp]}`);
  };

  const toggleRas = () => {
    setRasConnected((prev) => {
      const next = !prev;
      pushOperation('Windows RAS Dial-Up', next ? `Подключено (${rasProfile.apn})` : 'Отключено');
      pushSystemLog('INFO', next ? `RAS соединение установлено: APN=${rasProfile.apn}` : 'RAS соединение разорвано');
      notify(next ? `RAS подключено (${rasProfile.apn})` : 'RAS отключено');
      return next;
    });
  };

  const sendNckUnlock = (code: string) => {
    if (!code.trim()) return;
    pushSystemLog('TX', `AT^CARDLOCK="${code.trim()}"`);
    pushSystemLog('RX', 'OK');
    pushOperation('Разблокировка NCK', 'Команда принята модемом');
    notify('NCK-код отправлен в модем');
  };

  const rebootActiveModem = () => {
    pushSystemLog('TX', 'AT+CFUN=1,1');
    pushSystemLog('RX', 'OK');
    pushOperation('Перезагрузка модема', 'AT+CFUN=1,1');
    notify(`Модем ${activeModem.label} перезагружается (AT+CFUN=1,1)`);
  };

  const sendSms = (to: string, body: string, deliveryReport: boolean) => {
    if (!to.trim() || !body.trim()) return;
    const item: SmsMessage = {
      id: Date.now(),
      modemId: activeModem.id,
      folder: 'sent',
      sender: to.trim(),
      body: body.trim(),
      time: nowShort(),
      unread: false,
      coding: 'UCS-2',
      deliveryReport,
      pduHash: Math.random().toString(16).slice(2, 14),
    };
    setSmsList((prev) => [item, ...prev]);
    pushSystemLog('TX', `AT+CMGS (UCS-2 -> ${to.trim()}${deliveryReport ? ', +CDS' : ''})`);
    pushSystemLog('RX', '+CMGS: 42 · OK');
    pushOperation('Отправка SMS', `${to.trim()} (UCS-2)`);
    notify(`SMS отправлено на ${to.trim()}`);
  };

  const syncSmsNow = () => {
    setLastSmsSync(nowTime());
    setCmtiCount((c) => c + 1);
    pushSystemLog('TX', 'AT+CMGL=4');
    pushSystemLog('RX', `OK (tombstones отфильтровано: ${tombstoneCount})`);
    notify('Синхронизация SMS (AT+CMGL=4) выполнена');
  };

  const markSmsRead = (ids: number[]) => {
    setSmsList((prev) => prev.map((s) => (ids.includes(s.id) ? { ...s, unread: false } : s)));
  };

  const moveSmsFolder = (ids: number[], folder: SmsFolder) => {
    setSmsList((prev) => prev.map((s) => (ids.includes(s.id) ? { ...s, folder } : s)));
    notify(folder === 'trash' ? 'Перемещено в корзину' : 'Восстановлено из корзины');
  };

  const deleteSmsForever = (ids: number[]) => {
    setSmsList((prev) => prev.filter((s) => !ids.includes(s.id)));
    setTombstoneCount((c) => c + ids.length);
    pushOperation('Удаление SMS навсегда', `Добавлено ${ids.length} записей в sms_tombstones`);
    notify(`Удалено навсегда (+${ids.length} в sms_tombstones)`);
  };

  const sendUssd = (code: string, dcs: '15' | '72') => {
    if (!code.trim()) return;
    setUssdLog((prev) => [
      ...prev,
      `> AT+CUSD=1,"${code.trim()}",${dcs}`,
      `< +CUSD: 0,"(${activeModem.label}) Баланс: ${activeModem.balance} · Номер: ${activeModem.id === 'm1' ? '+79180001122' : '+79035554433'}",${dcs}`,
    ]);
    pushSystemLog('TX', `AT+CUSD=1,"${code.trim()}",${dcs}`);
    pushOperation('USSD-запрос', `${code.trim()} (DCS ${dcs})`);
  };

  const closeUssdSession = () => {
    setUssdLog((prev) => [...prev, '> AT+CUSD=2', '< OK (USSD-сессия закрыта)']);
    pushSystemLog('TX', 'AT+CUSD=2');
    notify('USSD-сессия закрыта');
  };

  const addSavedUssd = (name: string, code: string, dcs: '15' | '72') => {
    if (!name.trim() || !code.trim()) return;
    setUssdList((prev) => [...prev, { id: `u_${Date.now()}`, name: name.trim(), code: code.trim(), dcs, selectedForBatch: false }]);
    notify(`Команда «${name.trim()}» сохранена`);
  };

  const deleteSavedUssd = (id: string) => setUssdList((prev) => prev.filter((u) => u.id !== id));

  const toggleUssdBatchCheck = (id: string) => {
    setUssdList((prev) => prev.map((u) => (u.id === id ? { ...u, selectedForBatch: !u.selectedForBatch } : u)));
  };

  const stopUssdBatch = () => {
    if (ussdBatchRef.current) window.clearTimeout(ussdBatchRef.current);
    setUssdBatchRunning(false);
    notify('Пакетный USSD остановлен');
  };

  const runUssdBatch = (pauseSec: number, repeats: number) => {
    const selected = ussdList.filter((u) => u.selectedForBatch);
    if (!selected.length) {
      notify('Отметьте USSD-команды чекбоксами');
      return;
    }
    setUssdBatchRunning(true);
    setUssdLog((prev) => [...prev, `--- Пакетный USSD: ${selected.length} ком. × ${repeats} повт. (пауза ${pauseSec}с) ---`]);
    selected.forEach((item) => sendUssd(item.code, item.dcs));
    ussdBatchRef.current = window.setTimeout(() => {
      setUssdBatchRunning(false);
      notify('Пакетный запуск USSD завершён');
    }, 900);
  };

  const resolveContactName = (number: string) => {
    const norm = number.replace(/\D/g, '').slice(-10);
    const found = contacts.find((c) => c.number.replace(/\D/g, '').slice(-10) === norm);
    return found ? found.name : null;
  };

  const enableCvoice = () => {
    setCvoiceEnabled(true);
    pushSystemLog('TX', 'AT^CVOICE=0');
    pushSystemLog('RX', 'OK');
    notify('Голосовой канал активирован (AT^CVOICE=0)');
  };

  const startOrHangupCall = (num?: string) => {
    const target = (num ?? dialNumber).trim();
    if (!callActive) {
      if (!target) return;
      setDialNumber(target);
      setCallActive(true);
      setCallDurationSec(0);
      setPcmTx(0);
      setPcmRx(0);
      pushSystemLog('TX', `ATD${target};`);
      pushSystemLog('RX', '^CONN:1,0 -> AT^DDSETEX=2 (PCM 8kHz active)');
      pushOperation('Исходящий звонок', target);
    } else {
      const mins = String(Math.floor(callDurationSec / 60)).padStart(2, '0');
      const secs = String(callDurationSec % 60).padStart(2, '0');
      setCallHistory((prev) => [
        {
          id: Date.now(),
          modemLabel: activeModem.label,
          number: dialNumber,
          contactName: resolveContactName(dialNumber),
          direction: 'outgoing',
          duration: `${mins}:${secs}`,
          time: nowShort(),
        },
        ...prev,
      ]);
      setCallActive(false);
      pushSystemLog('TX', 'AT+CHUP');
      pushSystemLog('RX', `^CEND:1,${callDurationSec}`);
      notify('Вызов завершён и записан в историю');
    }
  };

  const sendDtmf = (digits: string) => {
    if (!digits) return;
    pushSystemLog('TX', `AT+VTS="${digits}"`);
    pushSystemLog('RX', 'OK');
    notify(`DTMF отправлено: ${digits}`);
  };

  const deleteCallRecord = (id: number) => setCallHistory((prev) => prev.filter((c) => c.id !== id));

  const playWavInCall = (fileName: string) => {
    pushSystemLog('INFO', `Аудиомост PCM (320B/20ms): воспроизведение ${fileName}`);
    notify(`Фраза ${fileName} воспроизведена в линию`);
  };

  const addWavPhrase = (fileName: string) => {
    const clean = fileName.endsWith('.wav') ? fileName : `${fileName}.wav`;
    setWavPhrases((prev) => [
      { id: `w_${Date.now()}`, fileName: clean, durationSec: 3.1, sampleRate: '8 кГц · 16-бит · моно', sizeKb: 50 },
      ...prev,
    ]);
    notify(`Файл ${clean} ресэмплирован и добавлен в UserData/Sounds/`);
  };

  const deleteWavPhrase = (id: string) => setWavPhrases((prev) => prev.filter((w) => w.id !== id));

  const runSingleScenario = (scenarioId: string) => {
    const sc = scenarios.find((s) => s.id === scenarioId) ?? scenarios[0];
    setScenarioRunning(true);
    setActiveScenarioStatus(sc.name);
    setScenarioLiveLog([`[${nowTime()}] Запуск «${sc.name}» на ${activeModem.label} (${activeModem.portAt})`]);
    window.setTimeout(() => {
      setScenarioLiveLog((prev) => [...prev, `[${nowTime()}] Выполнено шагов: ${sc.steps.length} · Сверка баланса: СОВПАЛ`]);
      setScenarioRuns((prev) => [
        {
          id: Date.now(),
          time: nowShort(),
          modemLabel: activeModem.label,
          imei: activeModem.imei,
          imsi: activeModem.imsi,
          scenarioName: sc.name,
          ownNumber: activeModem.id === 'm1' ? '+79180001122' : '+79035554433',
          balStart: 450.0,
          balEnd: 450.0,
          diff: 0.0,
          status: 'СОВПАЛ',
        },
        ...prev,
      ]);
      setScenarioRunning(false);
      setActiveScenarioStatus('Завершён');
      pushOperation(`Сценарий: ${sc.name}`, 'СОВПАЛ -> scenario_results.xlsx');
      notify('Сценарий завершён: баланс СОВПАЛ');
    }, 850);
  };

  const rebuildExcel = () => {
    pushOperation('Пересборка Excel', `UserData/Excel/scenario_results.xlsx (${scenarioRuns.length} строк)`);
    notify(`Таблица scenario_results.xlsx пересобрана (${scenarioRuns.length} строк)`);
  };

  const addContact = (name: string, number: string, storage: 'SIM' | 'Локально') => {
    if (!name.trim() || !number.trim()) return;
    setContacts((prev) => [{ id: `c_${Date.now()}`, name: name.trim(), number: number.trim(), storage }, ...prev]);
    setCallHistory((prev) =>
      prev.map((c) => (c.number.replace(/\D/g, '').slice(-10) === number.replace(/\D/g, '').slice(-10) ? { ...c, contactName: name.trim() } : c))
    );
    if (storage === 'SIM') {
      pushSystemLog('TX', `AT+CPBW=,"${number.trim()}",145,"${name.trim()}" (UCS-2)`);
    }
    pushOperation('Сохранение контакта', `${name.trim()} (${storage})`);
    notify(`Контакт «${name.trim()}» сохранён (${storage})`);
  };

  const deleteContact = (id: string) => setContacts((prev) => prev.filter((c) => c.id !== id));

  const sendAtCommand = (cmd: string) => {
    const clean = cmd.trim().toUpperCase();
    if (!clean) return;
    pushSystemLog('TX', clean);
    const replyMap: Record<string, string> = {
      ATI: `Manufacturer: ${activeModem.manufacturer} | Model: ${activeModem.model} | Revision: ${activeModem.firmware}`,
      'AT+CPIN?': activeModem.simReady ? '+CPIN: READY' : '+CME ERROR: 10 (SIM not inserted)',
      'AT+CSQ': `+CSQ: 26,99 (${activeModem.signalPercent}%, ${activeModem.signalDbm} dBm)`,
      'AT+CREG?': '+CREG: 0,1 (Registered, home network)',
      'AT+COPS?': `+COPS: 0,0,"${activeModem.operator}",2`,
      'AT^SYSINFO': '^SYSINFO:2,3,0,5,1,,4',
      'AT+CNMI?': '+CNMI: 2,1,0,0,0',
      'AT+CPMS?': '+CPMS: "SM",4,30,"SM",4,30,"SM",4,30',
      'AT^CARDLOCK?': `^CARDLOCK: ${activeModem.cardlock}`,
    };
    pushSystemLog('RX', replyMap[clean] ?? 'OK');
  };

  const clearSystemLog = () => setSystemLog([]);

  const testWebdavConnection = () => {
    setWebdav((prev) => ({ ...prev, status: 'WebDAV OK' }));
    pushOperation('WebDAV тест', `OPTIONS ${webdav.url} -> 200 OK`, 'WebDAV');
    notify(`Соединение с ${webdav.url} успешно`);
  };

  const syncWebdav = (mode: 'upload' | 'download' | 'smart') => {
    const t = nowShort();
    const label = mode === 'upload' ? 'Загружено в облако' : mode === 'download' ? 'Скачано из облака' : 'Умная синхронизация';
    setWebdav((prev) => ({ ...prev, status: 'WebDAV OK', lastSynced: t }));
    pushOperation(`WebDAV: ${label}`, `${webdav.url}${webdav.remoteDir}`, 'WebDAV');
    notify(`${label} выполнена (${t})`);
  };

  // Builder controls
  const toggleBuilderSlot = (id: Exclude<ModuleId, 'builder'>) => {
    setBuilderSlots((prev) => prev.map((s) => (s.id === id ? { ...s, enabled: !s.enabled } : s)));
  };

  const setBuilderSpan = (id: Exclude<ModuleId, 'builder'>, span: 1 | 2 | 3) => {
    setBuilderSlots((prev) => prev.map((s) => (s.id === id ? { ...s, span } : s)));
  };

  const moveBuilderSlot = (id: Exclude<ModuleId, 'builder'>, dir: -1 | 1) => {
    setBuilderSlots((prev) => {
      const idx = prev.findIndex((s) => s.id === id);
      const target = idx + dir;
      if (idx < 0 || target < 0 || target >= prev.length) return prev;
      const copy = [...prev];
      [copy[idx], copy[target]] = [copy[target], copy[idx]];
      return copy;
    });
  };

  const applyBuilderPreset = (presetId: string) => {
    const preset = builderPresets.find((p) => p.id === presetId);
    if (!preset) return;
    setActivePresetId(presetId);
    setBuilderSlots((prev) => {
      const map = new Map(preset.modules.map((m) => [m.id, m.span]));
      const ordered: BuilderSlot[] = [];
      for (const pm of preset.modules) {
        const found = prev.find((s) => s.id === pm.id);
        if (found) ordered.push({ ...found, enabled: true, span: pm.span });
      }
      for (const s of prev) {
        if (!map.has(s.id)) ordered.push({ ...s, enabled: false });
      }
      return ordered;
    });
    notify(`Применён пресет «${preset.name}»`);
  };

  const saveCustomBuilderPreset = (name: string) => {
    if (!name.trim()) return;
    const id = `custom_${Date.now()}`;
    const enabled = builderSlots.filter((s) => s.enabled).map((s) => ({ id: s.id, span: s.span }));
    setBuilderPresets((prev) => [...prev, { id, name: name.trim(), modules: enabled }]);
    setActivePresetId(id);
    notify(`Пресет «${name.trim()}» сохранён в settings.json`);
  };

  const deleteBuilderPreset = (presetId: string) => {
    setBuilderPresets((prev) => prev.filter((p) => p.id !== presetId || p.builtin));
    if (activePresetId === presetId) setActivePresetId('operator');
    notify('Пользовательский пресет удалён');
  };

  // Detached windows
  const openDetachedWindow = (id: ModuleId, title: string) => {
    setDetachedWindows((prev) => {
      const exists = prev.find((w) => w.id === id);
      if (exists) {
        return prev.map((w) => (w.id === id ? { ...w, z: ++nextZRef.current } : w));
      }
      const offset = (prev.length % 5) * 32;
      return [
        ...prev,
        {
          id,
          title,
          x: 180 + offset,
          y: 44 + offset,
          w: id === 'builder' ? 820 : 580,
          h: id === 'builder' ? 540 : 420,
          z: ++nextZRef.current,
        },
      ];
    });
  };

  const closeDetachedWindow = (id: ModuleId) => setDetachedWindows((prev) => prev.filter((w) => w.id !== id));

  const focusDetachedWindow = (id: ModuleId) => {
    setDetachedWindows((prev) => prev.map((w) => (w.id === id ? { ...w, z: ++nextZRef.current } : w)));
  };

  const moveDetachedWindow = (id: ModuleId, x: number, y: number) => {
    setDetachedWindows((prev) => prev.map((w) => (w.id === id ? { ...w, x: Math.max(0, x), y: Math.max(0, y) } : w)));
  };

  return (
    <StudioContext.Provider
      value={{
        theme,
        toggleTheme,
        deviceMode,
        setDeviceMode,
        activeTab,
        setActiveTab,
        sidebarCollapsed,
        setSidebarCollapsed,
        mobileDrawerOpen,
        setMobileDrawerOpen,
        minimizedToTray,
        setMinimizedToTray,
        builderFullscreen,
        setBuilderFullscreen,
        modems,
        activeModemId,
        activeModem,
        setActiveModemId,
        renameModem,
        toggleModemBatch,
        batchRunning,
        batchMode,
        setBatchMode,
        batchDelaySec,
        setBatchDelaySec,
        runBatchScenario,
        stopBatchScenario,
        netMode,
        setNetMode,
        usbComp,
        setUsbComp,
        rasConnected,
        rasProfile,
        setRasProfile,
        toggleRas,
        sendNckUnlock,
        rebootActiveModem,
        smsFolder,
        setSmsFolder,
        smsList,
        tombstoneCount,
        cmtiCount,
        lastSmsSync,
        sendSms,
        syncSmsNow,
        markSmsRead,
        moveSmsFolder,
        deleteSmsForever,
        ussdList,
        ussdLog,
        ussdBatchRunning,
        sendUssd,
        closeUssdSession,
        addSavedUssd,
        deleteSavedUssd,
        toggleUssdBatchCheck,
        runUssdBatch,
        stopUssdBatch,
        dialNumber,
        setDialNumber,
        callActive,
        callDurationSec,
        cvoiceEnabled,
        enableCvoice,
        muteMic,
        setMuteMic,
        muteSpk,
        setMuteSpk,
        pcmTx,
        pcmRx,
        startOrHangupCall,
        sendDtmf,
        callHistory,
        deleteCallRecord,
        wavPhrases,
        playWavInCall,
        addWavPhrase,
        deleteWavPhrase,
        scenarios,
        setScenarios,
        scenarioRunning,
        activeScenarioStatus,
        scenarioLiveLog,
        scenarioRuns,
        runSingleScenario,
        excelColumns,
        setExcelColumns,
        rebuildExcel,
        contacts,
        addContact,
        deleteContact,
        resolveContactName,
        operations,
        systemLog,
        sendAtCommand,
        clearSystemLog,
        profilerEnabled,
        setProfilerEnabled,
        profMetrics,
        subsystems,
        webdav,
        setWebdav,
        testWebdavConnection,
        syncWebdav,
        settings,
        setSettings,
        builderSlots,
        builderPresets,
        activePresetId,
        toggleBuilderSlot,
        setBuilderSpan,
        moveBuilderSlot,
        applyBuilderPreset,
        saveCustomBuilderPreset,
        deleteBuilderPreset,
        detachedWindows,
        openDetachedWindow,
        closeDetachedWindow,
        focusDetachedWindow,
        moveDetachedWindow,
        incomingCallPopup,
        setIncomingCallPopup,
        incomingSmsPopup,
        setIncomingSmsPopup,
        toastMessage,
        notify,
      }}
    >
      {children}
    </StudioContext.Provider>
  );
}

export function useStudio() {
  const ctx = useContext(StudioContext);
  if (!ctx) throw new Error('useStudio must be used inside StudioProvider');
  return ctx;
}
