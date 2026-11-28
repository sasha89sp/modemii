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
| `build.rs` | Скрипт компиляции Slint UI (`slint-build`) и генерация `BUILD_DATE` |
| `.github/workflows/build.yml` | CI/CD сборка портативного Windows x64 `.exe` (`+crt-static`) |

## Слой приложения и связки UI ↔ Core (`src/`)
| Файл | Назначение |
| --- | --- |
| `src/main.rs` | Точка входа, инициализация `UserData/`, синхронизация `AppStore` для `MainWindow` и `DetachedWindow`, `UsbHotplugWatcher`, автозапуск сценариев по оператору, безопасный опрос COM/URC (`+CLIP`/`+CMTI`/`+CDS`/`+CUSD`/`^CONN:`/`^CEND:` + `AT+CLCC` каждые 2с во время звонка), 1с таймер профилировщика + анализатора узких мест, трей |
| `src/app_state.rs` | `AppRuntime`: единый реестр окон (`MainWindow` + `DetachedWindow`), мьютекс `com_lock`, вещание состояния через `AppStore`, встроенный `CHANGELOG.md`, упаковка 3-колоночной сетки Конструктора, поиск контактов, аудиоустройства, кастомные WAV-оповещения с громкостью (`play_notification_sound`), `PopupWindow` |
| `src/wiring_modem.rs` | Обработчики сети (`AT^SYSCFG`, `AT^U2DIAG`, портативный RAS `.pbk`), Мультимодема, SMS (поиск, массовое удаление, CNMI/CPMS/+CDS), USSD (чекбоксы выбора, ожидание `+CUSD:`, автобаланс) и звонков (импорт `.wav`, выбор микрофона/динамика, статус `AT+CLCC`, перезвон, прослушивание/удаление WAV) |
| `src/wiring_tools.rs` | Обработчики редактора сценариев (7 типов шагов + редактирование шага на месте + автозапуск), конструктора колонок Excel (`↑`/`↓`/переименование/сброс), Контактов (поиск + удаление с SIM `AT+CPBW=<индекс>`), Терминала/CSV/Syslog, Отладки, Профилировщика (буфер обмена + анализатор), WebDAV, Настроек (интервалы + WAV-рингтоны) и Конструктора |

## Слой Core (`src/core/` — чистый Rust)
| Файл | Назначение |
| --- | --- |
| `src/core/mod.rs` | Экспорт подмодулей ядра |
| `src/core/events.rs` | Шина событий `EventBus` и типы событий (`ModemEvent`, `UrcEvent::DeliveryReport`, `ModemSnapshot` с `cardlock`) |
| `src/core/storage.rs` | Портативное хранилище `UserData/`, ротация бэкапов (3 копии), `settings.json` (v5: `excel_presets`, `SavedUssdEntry.enabled`, `sms_sound_file`, `call_ringtone_file`, `audio_input_device`, `audio_output_device`, интервалы опроса, `scenarios`, `modem_labels`, `ras_pbk_path()`) |
| `src/core/at_parser.rs` | Парсер AT-ответов, URC-диспетчер (`+CMTI`, `+CDS`, `+CLIP`, `^CONN`, `^CEND`, `+CUSD`, `^RSSI`), приоритетная очередь |
| `src/core/serial_session.rs` | Живая COM-сессия `SerialSession`: зондирование телеметрии + `AT^CARDLOCK?`, `AT+CNMI?`/`AT+CPMS?`, полная AT-диагностика, `AT+CMGL=4`, `AT+CMGS` UCS-2, многострочный USSD `+CUSD:`, `AT+CLCC` статус звонка, SIM `AT+CPBR`/`AT+CPBW` (запись и удаление слота) |
| `src/core/modem_manager.rs` | `ModemManager`, `ModemInstance`, энергосбережение и пропуск лишних UI-обновлений |
| `src/core/pdu.rs` | Полный PDU-кодек (GSM-7, UCS-2, 8-bit, UDH multipart склейка, SMS-SUBMIT UCS-2, USSD DCS 15/72) |
| `src/core/scenarios.rs` | Структуры 7 типов шагов сценариев, `ScenarioRunResult`, `AutoRunGuard` |
| `src/core/scenario_runner.rs` | Исполнитель пошаговых и мультимодемных сценариев с IMSI-кэшем номера, ожиданием ответа `AT+CLCC`/`^CONN:` в голосовом шаге, живым прогрессом (`ProgressCallback`), отменой (`stop_flag`), описанием (`describe_step`), редактированием (`step_to_editor_fields`), сверкой баланса и автоэкспортом Excel |
| `src/core/db.rs` | Слой SQLite (`rusqlite` bundled): CRUD для SMS + `sms_tombstones` + `unread_sms_count`, `imsi_number_cache`, звонков, контактов (с `sim_index` и `get_contact`), сценариев, истории операций CSV и системного журнала |
| `src/core/excel.rs` | Генератор `UserData/Excel/scenario_results.xlsx` (`rust_xlsxwriter`), конструктор колонок и пресеты, защита от блокировки Excel |
| `src/core/audio_bridge.rs` | Параметры PCM 8 кГц 16-бит моно (320 байт/20 мс) и ресэмплинг WAV (`hound`) |
| `src/core/voice_service.rs` | Аудиомост `cpal` + COM-порт голоса, выбор микрофона/динамика (`list_audio_devices`), импорт `.wav` с ресэмплингом (`import_wav_file`), запись с микрофона, воспроизведение с громкостью `0–100%` (`play_wav_on_speaker`) и удаление WAV |
| `src/core/webdav.rs` | Асинхронный WebDAV-клиент (Яндекс Диск, Mail.ru, Custom URL): MKCOL, тест, выгрузка, загрузка и умная синхронизация |
| `src/core/profiler.rs` | Выключаемый профилировщик подсистем, анализатор узких мест (с учётом пика RAM), формирование отчёта с `BUILD_DATE` и экспорт `.txt` |

## Слой Platform (`src/platform/`)
| Файл | Назначение |
| --- | --- |
| `src/platform/mod.rs` | Трейт `PlatformBackend`, `ProcessMetrics` (CPU Total/User/Kernel/Peak + RAM/Handles/GDI/USER), `play_alert_beep()`, `copy_to_clipboard()`, `pick_wav_file()` |
| `src/platform/windows/mod.rs` | Сборка Windows-реализации `WindowsPlatform` |
| `src/platform/windows/serial_pnp.rs` | Поиск COM-портов с группировкой Huawei VID `0x12D1` (`PC UI`, `Application`, `Modem`), общие COM-порты и Read-Only резервное чтение реестра `HKLM\HARDWARE\DEVICEMAP\SERIALCOMM` |
| `src/platform/windows/hotplug.rs` | Невидимое Win32-окно `WM_DEVICECHANGE` (`DBT_DEVICEARRIVAL` / `DBT_DEVICEREMOVECOMPLETE` / `DBT_DEVNODES_CHANGED`) |
| `src/platform/windows/ras.rs` | Автогенерация портативного `UserData/rasphone.pbk` и подключение/отключение Windows RAS Dial-Up через `rasdial.exe /PHONEBOOK:` с логином/паролем (`CREATE_NO_WINDOW`) |
| `src/platform/windows/tray.rs` | Системный трей Windows (`tray-icon`), пункты «Показать» / «Выход» |
| `src/platform/windows/alerts.rs` | Win32 FFI утилиты: звуковое уведомление (`MessageBeep`), копирование текста в буфер обмена (`CF_UNICODETEXT`) и системный диалог выбора `.wav` (`comdlg32::GetOpenFileNameW`) |
| `src/platform/windows/metrics.rs` | Метрики процесса Windows: `GetProcessTimes` (CPU Total/User/Kernel/Peak), Working Set, PeakWorkingSetSize, Private Bytes, Handles, GDI/USER |
| `src/platform/linux/mod.rs` | Интерфейс и задел для будущей сборки под Linux |
| `src/platform/android/mod.rs` | Интерфейс и задел для будущей сборки под Android |

## Слой Slint UI (`ui/`)
| Файл | Назначение |
| --- | --- |
| `ui/app_store.slint` | Глобальное хранилище `global AppStore` и общие структуры данных/колбэки (Single Source of Truth для `MainWindow`, `DetachedWindow` и `WorkspaceBuilder`) |
| `ui/theme.slint` | Палитра Windows 11 Fluent Design (светлая/тёмная темы) |
| `ui/icons.slint` | Набор векторных SVG `Path`-иконок (`FluentIcon` с `icon-color`) без зависимости от системных шрифтов Windows |
| `ui/widgets.slint` | Переиспользуемые Fluent-компоненты (`FluentCard`, `FluentButton`, `FluentNavItem` с бейджем непрочитанных, `FluentInput`, `FluentKpiCard`, `FluentToggle`) |
| `ui/status_bar.slint` | Постоянный нижний статус-бар (ПК и компактный мобильный) |
| `ui/main_window.slint` | Главное адаптивное окно, левый Navigation Drawer + кнопки `↗`, живой бейдж подключённых модемов, связка всех модулей через `AppStore` |
| `ui/detached_window.slint` | Оболочка открепляемого нативного окна Windows с полной синхронизацией `AppStore` и темы (включая «Отладку») |
| `ui/popup_window.slint` | Всплывающее окно поверх всех окон (`always-on-top`) для входящего звонка (`+CLIP`) и нового SMS (`+CMTI`) |
| `ui/workspace_builder.slint` | Динамический 3-колоночный Конструктор рабочего пространства (сетка 1/3–3/3 рядом в строках, порядок, пресеты в `settings.json`) |
| `ui/modules/*.slint` | 12 самодостаточных модулей (`network`, `multimodem`, `sms`, `ussd`, `calls`, `scenarios`, `contacts`, `terminal`, `debug`, `profiler`, `webdav`, `settings`), привязанных к `AppStore` |
