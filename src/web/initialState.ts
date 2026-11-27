import type {
  BuilderPreset,
  BuilderSlot,
  CallRecord,
  ContactItem,
  ExcelColumn,
  ModemDevice,
  OperationLogRow,
  SavedUssd,
  ScenarioDef,
  ScenarioRunRow,
  SmsMessage,
  SubsystemProfile,
  SystemLogRow,
  WavPhrase,
} from './types';

export const APP_VERSION = '1.0.0';
export const BUILD_DATE = '2026-11-27';

export const INITIAL_MODEMS: ModemDevice[] = [
  {
    id: 'm1',
    label: 'МТС-1',
    model: 'Huawei E173',
    manufacturer: 'Huawei Technologies',
    portAt: 'COM3',
    portAudio: 'COM4',
    portRas: 'COM5',
    imei: '861234010011223',
    imsi: '250019801122334',
    firmware: '11.126.85.00.209',
    cardlock: 'UNLOCKED (2,10,0)',
    operator: 'МТС',
    mccMnc: '250-01',
    networkType: '3G HSPA+',
    signalPercent: 84,
    signalDbm: -65,
    simReady: true,
    balance: '450.00 ₽',
    selectedForBatch: true,
    batchProgress: 0,
    statusText: 'Готов',
  },
  {
    id: 'm2',
    label: 'Билайн-2',
    model: 'Huawei E173u-1',
    manufacturer: 'Huawei Technologies',
    portAt: 'COM7',
    portAudio: 'COM8',
    portRas: 'COM9',
    imei: '861234010099887',
    imsi: '250991104455667',
    firmware: '11.126.15.00.209',
    cardlock: 'UNLOCKED (2,10,0)',
    operator: 'Билайн',
    mccMnc: '250-99',
    networkType: '3G UMTS',
    signalPercent: 72,
    signalDbm: -73,
    simReady: true,
    balance: '180.50 ₽',
    selectedForBatch: true,
    batchProgress: 0,
    statusText: 'Готов',
  },
  {
    id: 'm3',
    label: 'МегаФон-3',
    model: 'Huawei E173',
    manufacturer: 'Huawei Technologies',
    portAt: 'COM11',
    portAudio: 'COM12',
    portRas: 'COM13',
    imei: '861234010055441',
    imsi: '—',
    firmware: '11.126.85.00.209',
    cardlock: 'UNLOCKED (2,10,0)',
    operator: 'Нет сети',
    mccMnc: '—',
    networkType: '—',
    signalPercent: 0,
    signalDbm: -113,
    simReady: false,
    balance: '—',
    selectedForBatch: false,
    batchProgress: 0,
    statusText: 'Нет SIM (опрос 60с)',
  },
];

export const INITIAL_SMS: SmsMessage[] = [
  {
    id: 1,
    modemId: 'm1',
    folder: 'inbox',
    sender: 'MTS',
    body: 'Баланс: 450.00 руб. Тариф: Базовый. Лимит расходов не превышен.',
    time: '14:22',
    unread: true,
    coding: 'UCS-2',
    pduHash: 'a91f0c41e21b',
  },
  {
    id: 2,
    modemId: 'm1',
    folder: 'inbox',
    sender: '+7 (918) 555-01-92',
    body: 'Код подтверждения сессии: 482910. Склейка multipart UDH (2/2) выполнена без потерь.',
    time: '13:40',
    unread: false,
    coding: 'UCS-2',
    multipart: 'UDH 2/2',
    pduHash: '7be23d8801ac',
  },
  {
    id: 3,
    modemId: 'm2',
    folder: 'sent',
    sender: '+7 (928) 111-22-33',
    body: 'Проверка канала отправки SMS (UCS-2, отчёт о доставке +CDS получен).',
    time: '12:15',
    unread: false,
    coding: 'UCS-2',
    deliveryReport: true,
    pduHash: '3cd90f1244e1',
  },
  {
    id: 4,
    modemId: 'm1',
    folder: 'trash',
    sender: 'PromoInfo',
    body: 'Специальное предложение: скидка 20% на пакет минут.',
    time: 'Вчера',
    unread: false,
    coding: 'GSM-7',
    pduHash: '9fa11200cc34',
  },
];

export const INITIAL_USSD: SavedUssd[] = [
  { id: 'u1', name: 'Баланс (МТС / Билайн)', code: '*100#', dcs: '15', selectedForBatch: true },
  { id: 'u2', name: 'Мой номер (МТС)', code: '*111*0887#', dcs: '15', selectedForBatch: true },
  { id: 'u3', name: 'Остатки пакетов', code: '*102#', dcs: '15', selectedForBatch: false },
  { id: 'u4', name: 'Баланс UCS-2 (DCS 72)', code: '*100#', dcs: '72', selectedForBatch: false },
];

export const INITIAL_CALLS: CallRecord[] = [
  {
    id: 1,
    modemLabel: 'МТС-1',
    number: '+7 (918) 555-01-92',
    contactName: null,
    direction: 'incoming',
    duration: '01:24',
    time: '14:10',
  },
  {
    id: 2,
    modemLabel: 'МТС-1',
    number: '+7 (928) 111-22-33',
    contactName: 'Офис',
    direction: 'outgoing',
    duration: '00:45',
    time: '11:30',
  },
  {
    id: 3,
    modemLabel: 'Билайн-2',
    number: '+7 (903) 777-88-99',
    contactName: null,
    direction: 'missed',
    duration: '00:00',
    time: '09:05',
  },
];

export const INITIAL_WAV_PHRASES: WavPhrase[] = [
  { id: 'w1', fileName: 'greeting_8k.wav', durationSec: 4.2, sampleRate: '8 кГц · 16-бит · моно', sizeKb: 67 },
  { id: 'w2', fileName: 'confirm_code_8k.wav', durationSec: 2.8, sampleRate: '8 кГц · 16-бит · моно', sizeKb: 45 },
  { id: 'w3', fileName: 'ivr_operator_8k.wav', durationSec: 5.5, sampleRate: '8 кГц · 16-бит · моно', sizeKb: 88 },
];

export const INITIAL_SCENARIOS: ScenarioDef[] = [
  {
    id: 'sc1',
    name: 'Проверка номера + Баланс + SMS',
    operatorFilter: 'МТС',
    autoRun: true,
    errorPolicy: 'continue',
    steps: [
      { id: 's1', type: 'detect_number', label: 'Определить свой номер (USSD)', param: '*111*0887#', extra: 'Раздельный разбор номера и баланса' },
      { id: 's2', type: 'check_balance', label: 'Проверить баланс ДО', param: '*100#', extra: 'Ожидание SMS 15с (отправитель: MTS)' },
      { id: 's3', type: 'send_sms', label: 'Отправить тестовое SMS', param: '+79281112233', extra: 'Порог баланса >= 50 ₽' },
      { id: 's4', type: 'pause', label: 'Пауза', param: '3 сек' },
      { id: 's5', type: 'check_balance', label: 'Проверить баланс ПОСЛЕ', param: '*100#', extra: 'Сверка баланса (СОВПАЛ / НЕ СОВПАЛ)' },
    ],
  },
  {
    id: 'sc2',
    name: 'Голосовой прозвон + WAV + DTMF',
    operatorFilter: 'Все операторы',
    autoRun: false,
    errorPolicy: 'stop',
    steps: [
      { id: 's21', type: 'check_balance', label: 'Проверить баланс ДО', param: '*100#' },
      { id: 's22', type: 'voice_call', label: 'Голосовой вызов (15 сек)', param: '+78002500890', extra: '3с: greeting_8k.wav · 8с: DTMF 1#' },
      { id: 's23', type: 'send_dtmf', label: 'Отправить DTMF', param: '2#' },
      { id: 's24', type: 'check_balance', label: 'Проверить баланс ПОСЛЕ', param: '*100#' },
    ],
  },
];

export const INITIAL_RUNS: ScenarioRunRow[] = [
  {
    id: 101,
    time: '14:05',
    modemLabel: 'МТС-1',
    imei: '861234010011223',
    imsi: '250019801122334',
    scenarioName: 'Проверка номера + Баланс + SMS',
    ownNumber: '+79180001122',
    balStart: 450.0,
    balEnd: 450.0,
    diff: 0.0,
    status: 'СОВПАЛ',
  },
  {
    id: 102,
    time: '12:40',
    modemLabel: 'Билайн-2',
    imei: '861234010099887',
    imsi: '250991104455667',
    scenarioName: 'Проверка номера + Баланс + SMS',
    ownNumber: '+79035554433',
    balStart: 185.5,
    balEnd: 180.5,
    diff: -5.0,
    status: 'НЕ СОВПАЛ',
  },
];

export const DEFAULT_EXCEL_COLUMNS: ExcelColumn[] = [
  { key: 'time', header: 'Время', enabled: true },
  { key: 'modemLabel', header: 'Модем', enabled: true },
  { key: 'imei', header: 'IMEI', enabled: true },
  { key: 'imsi', header: 'IMSI', enabled: false },
  { key: 'ownNumber', header: 'Номер', enabled: true },
  { key: 'balStart', header: 'Баланс ДО', enabled: true },
  { key: 'balEnd', header: 'Баланс ПОСЛЕ', enabled: true },
  { key: 'diff', header: 'Разница', enabled: true },
  { key: 'status', header: 'Сверка', enabled: true },
];

export const INITIAL_CONTACTS: ContactItem[] = [
  { id: 'c1', name: 'Офис', number: '+7 (928) 111-22-33', storage: 'SIM' },
  { id: 'c2', name: 'Сервис МТС', number: '+7 (800) 250-08-90', storage: 'Локально' },
  { id: 'c3', name: 'Диспетчерская', number: '+7 (918) 444-33-22', storage: 'SIM' },
];

export const INITIAL_OPERATIONS: OperationLogRow[] = [
  { id: 1, time: '14:22:08', modemLabel: 'МТС-1', action: 'SMS sync (+CMTI SM,12)', result: 'Сохранено в SQLite (UCS-2)' },
  { id: 2, time: '14:05:19', modemLabel: 'МТС-1', action: 'Экспорт scenario_results.xlsx', result: 'СОВПАЛ (450.00 ₽)' },
  { id: 3, time: '13:52:01', modemLabel: 'МегаФон-3', action: 'SIM check (AT+CPIN?)', result: 'Нет SIM -> интервал 60с' },
];

export const INITIAL_SYSTEM_LOG: SystemLogRow[] = [
  { id: 1, time: '14:20:01', level: 'TX', modemLabel: 'МТС-1', message: 'ATI' },
  { id: 2, time: '14:20:01', level: 'RX', modemLabel: 'МТС-1', message: 'Manufacturer: huawei | Model: E173 | Revision: 11.126.85.00.209' },
  { id: 3, time: '14:20:02', level: 'TX', modemLabel: 'МТС-1', message: 'AT+CSQ' },
  { id: 4, time: '14:20:02', level: 'RX', modemLabel: 'МТС-1', message: '+CSQ: 26,99 (84%, -65 dBm)' },
  { id: 5, time: '14:21:10', level: 'INFO', modemLabel: 'Система', message: 'PnP-группировка портов Huawei завершена: найдено 3 модема' },
  { id: 6, time: '14:21:15', level: 'WARN', modemLabel: 'МегаФон-3', message: 'SIM не обнаружена (+CME ERROR: 10), переключено в энергосберегающий опрос 60с' },
];

export const INITIAL_SUBSYSTEMS: SubsystemProfile[] = [
  { name: 'USB Hotplug (WM_DEVICECHANGE)', calls: 4, avgMs: 0.4, maxMs: 1.1, sharePct: 2, slowCount: 0, errors: 0 },
  { name: 'PnP Serial Enumerator', calls: 6, avgMs: 6.2, maxMs: 14.5, sharePct: 11, slowCount: 0, errors: 0 },
  { name: 'AT Queue & URC Dispatcher', calls: 128, avgMs: 1.8, maxMs: 9.4, sharePct: 26, slowCount: 0, errors: 0 },
  { name: 'SMS PDU + SQLite WAL', calls: 19, avgMs: 2.3, maxMs: 8.1, sharePct: 14, slowCount: 0, errors: 0 },
  { name: 'Audio Bridge (8 kHz PCM)', calls: 420, avgMs: 0.3, maxMs: 1.9, sharePct: 19, slowCount: 0, errors: 0 },
  { name: 'Scenario Engine & Excel', calls: 7, avgMs: 18.4, maxMs: 41.0, sharePct: 16, slowCount: 0, errors: 0 },
  { name: 'WebDAV Sync Client', calls: 2, avgMs: 34.0, maxMs: 52.0, sharePct: 8, slowCount: 0, errors: 0 },
  { name: 'Slint UI Render Loop', calls: 64, avgMs: 0.9, maxMs: 3.2, sharePct: 4, slowCount: 0, errors: 0 },
];

export const INITIAL_BUILDER_SLOTS: BuilderSlot[] = [
  { id: 'dashboard', title: 'Модем и сеть', enabled: true, span: 1 },
  { id: 'ussd', title: 'USSD', enabled: true, span: 1 },
  { id: 'sms', title: 'SMS', enabled: true, span: 1 },
  { id: 'calls', title: 'Звонки', enabled: true, span: 2 },
  { id: 'scenarios', title: 'Сценарии и Excel', enabled: true, span: 1 },
  { id: 'multimodem', title: 'Мультимодем', enabled: false, span: 2 },
  { id: 'contacts', title: 'Контакты', enabled: false, span: 1 },
  { id: 'terminal', title: 'AT-терминал', enabled: false, span: 2 },
  { id: 'profiler', title: 'Профилировщик', enabled: false, span: 1 },
  { id: 'webdav', title: 'WebDAV', enabled: false, span: 1 },
  { id: 'settings', title: 'Настройки', enabled: false, span: 1 },
];

export const BUILTIN_BUILDER_PRESETS: BuilderPreset[] = [
  {
    id: 'operator',
    name: 'Оператор: Сеть + USSD + SMS + Звонки',
    builtin: true,
    modules: [
      { id: 'dashboard', span: 1 },
      { id: 'ussd', span: 1 },
      { id: 'sms', span: 1 },
      { id: 'calls', span: 2 },
      { id: 'scenarios', span: 1 },
    ],
  },
  {
    id: 'automation',
    name: 'Автоматизация: Мультимодем + Сценарии + Терминал',
    builtin: true,
    modules: [
      { id: 'multimodem', span: 2 },
      { id: 'webdav', span: 1 },
      { id: 'scenarios', span: 2 },
      { id: 'terminal', span: 1 },
    ],
  },
  {
    id: 'all',
    name: 'Все модули',
    builtin: true,
    modules: [
      { id: 'dashboard', span: 1 },
      { id: 'multimodem', span: 2 },
      { id: 'sms', span: 1 },
      { id: 'ussd', span: 1 },
      { id: 'calls', span: 1 },
      { id: 'scenarios', span: 2 },
      { id: 'contacts', span: 1 },
      { id: 'terminal', span: 2 },
      { id: 'webdav', span: 1 },
    ],
  },
];

export const CHANGELOG_ENTRIES = [
  {
    version: 'v1.0.0',
    date: '2026-11-27',
    items: [
      'Портативное ядро Rust + Slint с хранением данных исключительно в UserData/ рядом с .exe.',
      'Мультимодем: параллельный и последовательный запуск сценариев с общей SQLite и Excel.',
      'Сценарии (7 типов шагов), сверка баланса (СОВПАЛ / НЕ СОВПАЛ), конструктор колонок Excel и защита от блокировки файла.',
      'SMS PDU (GSM-7 / UCS-2 / UDH multipart), +CMTI, sms_tombstones и оповещения.',
      'Голосовой аудиомост 8 кГц 16-бит моно PCM (AT^DDSETEX=2), история звонков и библиотека WAV-фраз.',
      'Конструктор рабочего пространства (3-колоночная сетка 1/3–3/3, пресеты) и вынос любого модуля в отдельное окно (↗).',
      'WebDAV синхронизация (Яндекс Диск / Облако Mail.ru) и сборка Windows x64 +crt-static через GitHub Actions.',
    ],
  },
];
