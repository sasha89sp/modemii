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
| `src/main.rs` | Точка входа, инициализация `UserData/`, синхронизация `AppStore` для `MainWindow` и `DetachedWindow`, `UsbHotplugWatcher`, автозапуск сценариев по оператору, безопасный опрос COM/URC через `com_lock.try_lock()` (`+CLIP`/`+CMTI`/`+CDS`/`+CUSD`), 1с таймер профилировщика/PCM, трей |
| `src/app_state.rs` | `AppRuntime`: единый реестр окон (`MainWindow` + `DetachedWindow`), мьютекс `com_lock`, вещание состояния через `AppStore`, встроенный `CHANGELOG.md`, упаковка 3-колоночной сетки Конструктора (`pack_builder_rows`), выбор/прогресс модемов, поиск/выделение SMS, `PopupWindow` |
| `src/wiring_modem.rs` | Обработчики сети (`AT^SYSCFG`, `AT^U2DIAG`, портативный RAS `.pbk` с логином/паролем, NCK, CFUN), Мультимодема, SMS (поиск, массовое удаление, CNMI/CPMS/+CDS), USSD (ожидание `+CUSD:`, автобаланс, трассировка в Отладку, очистка) и звонков (перезвон, прослушивание/удаление WAV) |
| `src/wiring_tools.rs` | Обработчики редактора нескольких сценариев (7 типов шагов + автозапуск), Контактов SIM/SQLite, Терминала/CSV/Syslog, модуля «Отладка» (полная AT-диагностика + экспорт `.txt`), Профилировщика, WebDAV, Настроек и 3-колоночного Конструктора |

## Слой Core (`src/core/` — чистый Rust)
| Файл | Назначение |
| --- | --- |
| `src/core/mod.rs` | Экспорт подмодулей ядра |
| `src/core/events.rs` | Шина событий `EventBus` и типы событий (`ModemEvent`, `UrcEvent::DeliveryReport`, `ModemSnapshot` с `cardlock`) |
| `src/core/storage.rs` | Портативное хранилище `UserData/`, ротация бэкапов (3 копии), `settings.json` (v3: `scenarios`, `modem_labels`, `ras_username`/`ras_password_obf`, `ras_pbk_path()`) |
| `src/core/at_parser.rs` | Парсер AT-ответов, URC-диспетчер (`+CMTI`, `+CDS`, `+CLIP`, `^CONN`, `+CUSD`, `^RSSI`), приоритетная очередь |
| `src/core/serial_session.rs` | Живая COM-сессия `SerialSession`: зондирование телеметрии + авточтение `AT^CARDLOCK?`, диагностика `AT+CNMI?`/`AT+CPMS?`, полная AT-диагностика (`run_full_diagnostics`), `AT+CMGL=4`, `AT+CMGS` UCS-2, многострочный USSD `+CUSD:` с plain-text fallback, SIM `AT+CPBR`/`AT+CPBW` |
| `src/core/modem_manager.rs` | `ModemManager`, `ModemInstance`, энергосбережение и пропуск лишних UI-обновлений |
| `src/core/pdu.rs` | Полный PDU-кодек (GSM-7, UCS-2, 8-bit, UDH multipart склейка, SMS-SUBMIT UCS-2, USSD DCS 15/72) |
| `src/core/scenarios.rs` | Структуры 7 типов шагов сценариев, `ScenarioRunResult`, `AutoRunGuard` |
| `src/core/scenario_runner.rs` | Исполнитель пошаговых и мультимодемных сценариев с живым прогрессом (`ProgressCallback`), отменой (`stop_flag`), описанием шагов (`describe_step`), сверкой баланса и автоэкспортом Excel |
| `src/core/db.rs` | Слой SQLite (`rusqlite` bundled): CRUD для SMS + `sms_tombstones`, звонков, контактов, сценариев, истории операций CSV и системного журнала |
| `src/core/excel.rs` | Генератор `UserData/Excel/scenario_results.xlsx` (`rust_xlsxwriter`), конструктор колонок, защита от блокировки Excel |
| `src/core/audio_bridge.rs` | Параметры PCM 8 кГц 16-бит моно (320 байт/20 мс) и ресэмплинг WAV (`hound`) |
| `src/core/voice_service.rs` | Аудиомост `cpal` + COM-порт голоса, очередь WAV-фраз, запись с микрофона ПК, локальное прослушивание (`preview_wav_locally`) и удаление WAV |
| `src/core/webdav.rs` | Асинхронный WebDAV-клиент (Яндекс Диск, Mail.ru, Custom URL): MKCOL, тест, выгрузка, загрузка и умная синхронизация |
| `src/core/profiler.rs` | Выключаемый профилировщик подсистем и экспорт диагностического отчёта `.txt` в `UserData/Exports/` |

## Слой Platform (`src/platform/`)
| Файл | Назначение |
| --- | --- |
| `src/platform/mod.rs` | Трейт `PlatformBackend`, `ProcessMetrics` (CPU Total/User/Kernel/Peak + RAM/Handles/GDI/USER), `play_alert_beep()` |
| `src/platform/windows/mod.rs` | Сборка Windows-реализации `WindowsPlatform` |
| `src/platform/windows/serial_pnp.rs` | Поиск COM-портов с группировкой Huawei VID `0x12D1` (`PC UI`, `Application`, `Modem`) + fallback для общих COM-портов |
| `src/platform/windows/hotplug.rs` | Невидимое Win32-окно `WM_DEVICECHANGE` (`DBT_DEVICEARRIVAL` / `DBT_DEVICEREMOVECOMPLETE` / `DBT_DEVNODES_CHANGED`) |
| `src/platform/windows/ras.rs` | Автогенерация портативного `UserData/rasphone.pbk` и подключение/отключение Windows RAS Dial-Up через `rasdial.exe /PHONEBOOK:` с логином/паролем (`CREATE_NO_WINDOW`) |
| `src/platform/windows/tray.rs` | Системный трей Windows (`tray-icon`), пункты «Показать» / «Выход» |
| `src/platform/windows/alerts.rs` | Звуковое уведомление Windows (`user32::MessageBeep`) |
| `src/platform/windows/metrics.rs` | Метрики процесса Windows: `GetProcessTimes` (CPU Total/User/Kernel/Peak), Working Set, Private Bytes, Handles, GDI/USER |
| `src/platform/linux/mod.rs` | Интерфейс и задел для будущей сборки под Linux |
| `src/platform/android/mod.rs` | Интерфейс и задел для будущей сборки под Android |

## Слой Slint UI (`ui/`)
| Файл | Назначение |
| --- | --- |
| `ui/app_store.slint` | Глобальное хранилище `global AppStore` и общие структуры данных/колбэки (Single Source of Truth для `MainWindow`, `DetachedWindow` и `WorkspaceBuilder`) |
| `ui/theme.slint` | Палитра Windows 11 Fluent Design (светлая/тёмная темы) |
| `ui/icons.slint` | Набор векторных SVG `Path`-иконок (`FluentIcon`) без зависимости от системных шрифтов Windows |
| `ui/widgets.slint` | Переиспользуемые Fluent-компоненты (`FluentCard`, `FluentButton` с `compact`/`icon-only`, `FluentNavItem`, `FluentInput`, `FluentKpiCard`, `FluentToggle`) |
| `ui/status_bar.slint` | Постоянный нижний статус-бар (ПК и компактный мобильный) |
| `ui/main_window.slint` | Главное адаптивное окно, левый Navigation Drawer + кнопки `↗`, живой бейдж подключённых модемов, связка всех модулей через `AppStore` |
| `ui/detached_window.slint` | Оболочка открепляемого нативного окна Windows с полной синхронизацией `AppStore` и темы (включая «Отладку») |
| `ui/popup_window.slint` | Всплывающее окно поверх всех окон (`always-on-top`) для входящего звонка (`+CLIP`) и нового SMS (`+CMTI`) |
| `ui/workspace_builder.slint` | Динамический 3-колоночный Конструктор рабочего пространства (сетка 1/3–3/3 рядом в строках, порядок, пресеты в `settings.json`) |
| `ui/modules/*.slint` | 12 самодостаточных модулей (`network`, `multimodem`, `sms`, `ussd`, `calls`, `scenarios`, `contacts`, `terminal`, `debug`, `profiler`, `webdav`, `settings`), привязанных к `AppStore` |
