# ARCHITECTURE.md — Архитектура Huawei E173 Studio

## 1. Трёхслойная архитектура
Проект строго разделён на три независимых слоя, обеспечивающих кроссплатформенность (Windows x64, Linux, Android):

```
┌──────────────────────────────────────────────────────────┐
│  ui/ (Slint)                                             │
│  main_window · status_bar · detached_window · builder    │
│  modules/* (11 переиспользуемых компонентов + Builder)   │
└──────────────────────────▲───────────────────────────────┘
                           │ Slint ViewModel / Callbacks
┌──────────────────────────▼───────────────────────────────┐
│  src/core/ (Чистый Rust, без привязки к ОС)              │
│  EventBus · ModemManager · ModemInstance · AtParser      │
│  PduCodec · ScenarioEngine · Database · ExcelExporter    │
│  AudioBridge · WebDavClient · PortableStorage · Profiler │
└──────────────────────────▲───────────────────────────────┘
                           │ Platform Traits (Serial/Hotplug/RAS/Tray/Metrics)
┌──────────────────────────▼───────────────────────────────┐
│  src/platform/                                           │
│  windows/ (Win32 SetupAPI, WM_DEVICECHANGE, rasapi32,    │
│            tray-icon, cpal/rodio, GetProcessMemoryInfo)  │
│  linux/   (udev / serialport stubs)                      │
│  android/ (JNI / USB Host stubs)                         │
└──────────────────────────────────────────────────────────┘
```

## 2. Шина событий (EventBus) и ModemManager
- **`EventBus`** (`src/core/events.rs`): асинхронный broadcast-канал (`tokio::sync::broadcast`) для потокобезопасной рассылки событий между модемами, фоновыми службами и UI:
  - `ModemAttached / ModemDetached`
  - `TelemetryUpdated(ModemSnapshot)` (эмитится только при изменении состояния — защита от лишних перерисовок)
  - `UrcReceived { modem_id, urc }` (`+CMTI`, `RING`, `+CLIP:`, `^CONN:`, `^CEND:`, `+CUSD:`, `^RSSI:`)
  - `ScenarioProgress / ScenarioCompleted`
  - `WebDavSyncStateChanged`
- **`ModemManager`** (`src/core/modem_manager.rs`): управляет коллекцией независимых `ModemInstance`, каждая из которых имеет собственную приоритетную очередь AT-команд (Critical > Interactive > Background), таймауты и URC-диспетчер.

## 3. Принцип Single Source of Truth для Slint UI
- Каждый раздел (`ui/modules/network.slint`, `sms.slint`, `ussd.slint`, `calls.slint`, и т.д.) является самостоятельным компонентом Slint, принимающим свойства активного модема и колбэки.
- Компонент без дублирования логики встраивается в:
  1. Основную область `MainWindow` (`ui/main_window.slint`).
  2. Нативное открепляемое окно `DetachedWindow` (`ui/detached_window.slint`).
  3. Карточки 3-колоночной сетки `WorkspaceBuilder` (`ui/workspace_builder.slint`).

## 4. Схема SQLite и автомиграции (`UserData/modem_data.db`)
Используется `rusqlite` с флагом `bundled` (нулевые внешние DLL).

Таблицы:
- `schema_meta(version INTEGER PRIMARY KEY, applied_at TEXT NOT NULL)`
- `sms_messages(id INTEGER PRIMARY KEY, modem_imei TEXT, folder TEXT, sender TEXT, body TEXT, timestamp TEXT, unread INTEGER, status_report TEXT, pdu_hash TEXT UNIQUE)`
- `sms_tombstones(pdu_hash TEXT PRIMARY KEY, deleted_at TEXT NOT NULL)`
- `call_history(id INTEGER PRIMARY KEY, modem_imei TEXT, modem_label TEXT, number TEXT, contact_name TEXT, direction TEXT, duration_sec INTEGER, timestamp TEXT)`
- `contacts(id INTEGER PRIMARY KEY, name TEXT, number TEXT, storage TEXT, sim_index INTEGER)`
- `scenario_runs(id INTEGER PRIMARY KEY, started_at TEXT, finished_at TEXT, modem_label TEXT, imei TEXT, imsi TEXT, scenario_name TEXT, own_number TEXT, balance_start REAL, balance_end REAL, balance_diff REAL, balance_status TEXT, details_json TEXT)`
- `operation_log(id INTEGER PRIMARY KEY, timestamp TEXT, modem_label TEXT, action TEXT, result TEXT)`
- `system_log(id INTEGER PRIMARY KEY, timestamp TEXT, level TEXT, modem_label TEXT, message TEXT)`

### Автомиграция при замене `.exe`
1. Проверка версии в `UserData/settings.json` и `schema_meta`.
2. Если версия бинарника новее — копирование `settings.json` и `modem_data.db` в `UserData/Backups/backup_<timestamp>/` с ротацией (хранить последние 3 копии).
3. Десериализация `settings.json` через `#[serde(default)]` — новые поля автоматически заполняются дефолтами без затирания пользовательских настроек.
4. Последовательное применение транзакционных SQL-миграций.
