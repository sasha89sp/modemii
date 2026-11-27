# ATLAS.md — Карта файлов и модулей проекта

## Корень репозитория и проектная память
| Файл | Назначение |
| --- | --- |
| `AGENTS.md` | Регламент модульности, портативности и сопровождения документации |
| `SPEC.md` | Полная функциональная спецификация 12 модулей |
| `ARCHITECTURE.md` | Трёхслойная архитектура, EventBus, схема SQLite и миграции |
| `ATLAS.md` | Данная карта файлов и ответственности каждого модуля |
| `DECISIONS.md` | Журнал архитектурных решений (ADR) |
| `HANDOFF.yaml` | Машиночитаемый статус проекта и точка входа |
| `BUGS.md` | Трекер багов и особенностей прошивок Huawei E173 |
| `CHANGELOG.md` | История версий программы |
| `Cargo.toml` | Конфигурация Rust-крейта и зависимостей (`slint`, `rusqlite`, `rust_xlsxwriter`, `cpal`, `serialport`, `reqwest`, `tray-icon`, и др.) |
| `build.rs` | Скрипт компиляции Slint UI (`slint-build`) |
| `.github/workflows/build.yml` | CI/CD сборка портативного Windows x64 `.exe` (`+crt-static`) |

## Слой приложения и связки UI ↔ Core (`src/`)
| Файл | Назначение |
| --- | --- |
| `src/main.rs` | Точка входа, инициализация `UserData/`, запуск `UsbHotplugWatcher`, адаптивный опрос COM/URC, 1с таймер профилировщика/PCM, трей |
| `src/app_state.rs` | `AppRuntime`: состояние модемов, синхронизация моделей Slint, `PopupWindow` поверх всех окон |
| `src/wiring_modem.rs` | Обработчики сети (`AT^SYSCFG`, `AT^U2DIAG`, RAS, NCK, CFUN), Мультимодема, SMS PDU/SQLite, USSD и голосовых вызовов 8 кГц PCM |
| `src/wiring_tools.rs` | Обработчики Сценариев/Excel, Контактов SIM/SQLite, Терминала/CSV/Syslog, Профилировщика, WebDAV, Настроек и Конструктора |

## Слой Core (`src/core/` — чистый Rust)
| Файл | Назначение |
| --- | --- |
| `src/core/mod.rs` | Экспорт подмодулей ядра |
| `src/core/events.rs` | Шина событий `EventBus` и типы событий (`ModemEvent`, `UrcEvent`, `ModemSnapshot`) |
| `src/core/storage.rs` | Портативное хранилище `UserData/`, ротация бэкапов (3 копии), `settings.json` (v2) + обфускация паролей WebDAV |
| `src/core/at_parser.rs` | Парсер AT-ответов, URC-диспетчер (`+CMTI`, `+CLIP`, `^CONN`, `+CUSD`, `^RSSI`), приоритетная очередь |
| `src/core/serial_session.rs` | Живая COM-сессия `SerialSession`: зондирование телеметрии, `AT+CMGL=4`, `AT+CMGS` UCS-2, USSD DCS 15/72, SIM `AT+CPBR`/`AT+CPBW` |
| `src/core/modem_manager.rs` | `ModemManager`, `ModemInstance`, энергосбережение и пропуск лишних UI-обновлений |
| `src/core/pdu.rs` | Полный PDU-кодек (GSM-7, UCS-2, 8-bit, UDH multipart склейка, SMS-SUBMIT UCS-2, USSD DCS 15/72) |
| `src/core/scenarios.rs` | Структуры 7 типов шагов сценариев, `ScenarioRunResult`, `AutoRunGuard` |
| `src/core/scenario_runner.rs` | Исполнитель пошаговых и мультимодемных сценариев (параллельно/по очереди), парсинг номера/баланса, сверка и автоэкспорт Excel |
| `src/core/db.rs` | Слой SQLite (`rusqlite` bundled): CRUD для SMS + `sms_tombstones`, звонков, контактов, сценариев, истории операций CSV и системного журнала |
| `src/core/excel.rs` | Генератор `UserData/Excel/scenario_results.xlsx` (`rust_xlsxwriter`), конструктор колонок, защита от блокировки Excel |
| `src/core/audio_bridge.rs` | Параметры PCM 8 кГц 16-бит моно (320 байт/20 мс) и ресэмплинг WAV (`hound`) |
| `src/core/voice_service.rs` | Аудиомост `cpal` + COM-порт голоса, очередь воспроизведения WAV-фраз и запись фраз с микрофона ПК в `UserData/Sounds/` |
| `src/core/webdav.rs` | Асинхронный WebDAV-клиент (Яндекс Диск, Mail.ru, Custom URL): MKCOL, тест, выгрузка, загрузка и умная синхронизация |
| `src/core/profiler.rs` | Выключаемый профилировщик подсистем и экспорт диагностического отчёта `.txt` в `UserData/Exports/` |

## Слой Platform (`src/platform/`)
| Файл | Назначение |
| --- | --- |
| `src/platform/mod.rs` | Трейт `PlatformBackend`, `ProcessMetrics` (CPU Total/User/Kernel/Peak + RAM/Handles/GDI/USER), `play_alert_beep()` |
| `src/platform/windows/mod.rs` | Сборка Windows-реализации `WindowsPlatform` |
| `src/platform/windows/serial_pnp.rs` | Поиск COM-портов с группировкой Huawei VID `0x12D1` (`PC UI`, `Application`, `Modem`) + fallback для общих COM-портов |
| `src/platform/windows/hotplug.rs` | Невидимое Win32-окно `WM_DEVICECHANGE` (`DBT_DEVICEARRIVAL` / `DBT_DEVICEREMOVECOMPLETE` / `DBT_DEVNODES_CHANGED`) |
| `src/platform/windows/ras.rs` | Подключение/отключение Windows RAS Dial-Up через `rasdial.exe` (`CREATE_NO_WINDOW`) |
| `src/platform/windows/tray.rs` | Системный трей Windows (`tray-icon`), пункты «Показать» / «Выход» |
| `src/platform/windows/alerts.rs` | Звуковое уведомление Windows (`user32::MessageBeep`) |
| `src/platform/windows/metrics.rs` | Метрики процесса Windows: `GetProcessTimes` (CPU Total/User/Kernel/Peak), Working Set, Private Bytes, Handles, GDI/USER |
| `src/platform/linux/mod.rs` | Интерфейс и задел для будущей сборки под Linux |
| `src/platform/android/mod.rs` | Интерфейс и задел для будущей сборки под Android |

## Слой Slint UI (`ui/`)
| Файл | Назначение |
| --- | --- |
| `ui/theme.slint` | Палитра Windows 11 Fluent Design (светлая/тёмная темы) |
| `ui/widgets.slint` | Переиспользуемые Fluent-компоненты (`FluentCard`, `FluentButton`, `FluentNavItem`, `FluentInput`, `FluentKpiCard`, `FluentToggle`) |
| `ui/status_bar.slint` | Постоянный нижний статус-бар (ПК и компактный мобильный) |
| `ui/main_window.slint` | Главное адаптивное окно, левый Navigation Drawer + кнопки `↗`, связка всех 12 модулей и экспорт моделей |
| `ui/detached_window.slint` | Оболочка открепляемого нативного окна Windows |
| `ui/popup_window.slint` | Всплывающее окно поверх всех окон (`always-on-top`) для входящего звонка (`+CLIP`) и нового SMS (`+CMTI`) |
| `ui/workspace_builder.slint` | Динамический Конструктор рабочего пространства (видимость, ширина 1/3–3/3, порядок, пресеты в `settings.json`) |
| `ui/modules/*.slint` | 11 самодостаточных модулей (`network`, `multimodem`, `sms`, `ussd`, `calls`, `scenarios`, `contacts`, `terminal`, `profiler`, `webdav`, `settings`) |
