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
| `Cargo.toml` | Конфигурация Rust-крейта и зависимостей (`slint`, `rusqlite`, `rust_xlsxwriter`, `cpal`, `serialport`, `reqwest`, `tray-icon`, `winres` для Windows) |
| `build.rs` | Скрипт компиляции Slint UI (`slint-build`), генерация `BUILD_DATE` и встраивание `assets/app_icon.ico` в Windows `.exe` (`winres`) |
| `assets/app_icon.png` / `assets/app_icon.ico` | Иконка приложения для окон Slint (`Window.icon`) и исполняемого файла Windows Explorer |
| `.github/workflows/build.yml` | CI/CD сборка портативного Windows x64 `.exe` (`+crt-static`) |

## Слой приложения и связки UI ↔ Core (`src/`)
| Файл | Назначение |
| --- | --- |
| `src/main.rs` | Точка входа, инициализация `UserData/`, восстановление и сохранение геометрии `MainWindow` и `DetachedWindow`, 4-уровневый энергосберегающий опрос (`compute_poll_interval`), пропуск перерисовки при неизменном снимке (`sync_snapshots`), публикация URC в `EventBus`, `UsbHotplugWatcher`, автозапуск сценариев, трей |
| `src/app_state/mod.rs` | `AppRuntime`: единый реестр окон (`MainWindow` + `DetachedWindow`), `EventBus`, `ModemManager`, `com_lock`, отслеживание активности/трея (`PowerState`), сканирование модемов с диффингом (`sync_snapshots`), аудиоустройства и кастомные WAV-оповещения |
| `src/app_state/sync.rs` | Вещание состояния `AppStore` во все открытые окна, синхронизация `active-cvoice-status`, встроенный `CHANGELOG.md`, упаковка 3-колоночной сетки Конструктора (`pack_builder_rows`), форматирование `format_system_log` |
| `src/app_state/popups.rs` | Всплывающие окна `PopupWindow` (`+CLIP` входящий звонок с подстановкой контакта и `+CMTI` новое SMS) |
| `src/wiring_modem/mod.rs` | Композитор привязок модемных модулей (`network`, `sms`, `ussd_voice`) |
| `src/wiring_modem/network.rs` | Обработчики сети (`AT^SYSCFG`, `AT^U2DIAG`, `AT+CFUN=1,1`, портативный RAS `.pbk`) и Мультимодема |
| `src/wiring_modem/sms.rs` | Обработчики SMS (живой поиск, папки, массовое удаление, отправка UCS-2, диагностика `AT+CNMI?`/`AT+CPMS?` и `+CDS:`) |
| `src/wiring_modem/ussd_voice.rs` | Обработчики USSD (выборочный пакетный запуск, ожидание `+CUSD:`, автобаланс) и звонков (`AT^CVOICE?`, `AT^CVOICE=0`, импорт `.wav`, выбор микрофона/динамика, `AT+CLCC`, перезвон, прослушивание/удаление WAV) |
| `src/wiring_tools/mod.rs` | Композитор привязок инструментальных модулей (`scenarios_excel`, `contacts_debug`, `system_builder`) |
| `src/wiring_tools/scenarios_excel.rs` | Обработчики редактора сценариев (7 типов шагов, редактирование на месте, автозапуск, публикация прогресса в `EventBus`) и конструктора колонок Excel (порядок, переименование, сброс, пресеты) |
| `src/wiring_tools/contacts_debug.rs` | Обработчики Контактов (живой поиск, синхронизация SIM, удаление с SIM `AT+CPBW=<индекс>`), AT-терминала/CSV/Syslog и модуля Отладки (полная AT-диагностика + экспорт дампа) |
| `src/wiring_tools/system_builder.rs` | Обработчики Профилировщика (пик RAM, буфер обмена, анализатор узких мест, фильтруемый журнал), WebDAV (с публикацией `WebDavSynced` в `EventBus`), Настроек (интервалы, WAV-рингтоны) и Конструктора |

## Слой Core (`src/core/` — чистый Rust)
| Файл | Назначение |
| --- | --- |
| `src/core/mod.rs` | Экспорт подмодулей ядра |
| `src/core/events.rs` | Шина событий `EventBus` и типы событий (`ModemEvent`, `UrcEvent`, `ModemSnapshot` с `cardlock` и `cvoice_status`) |
| `src/core/storage.rs` | Портативное хранилище `UserData/`, ротация бэкапов (3 копии), `settings.json` (v6: `WindowGeometry` для `main_window_geo` и `detached_window_geos`, `excel_presets`, `SavedUssdEntry.enabled`, WAV-оповещения, аудиоустройства, 4 интервала опроса, `scenarios`, `modem_labels`, `ras_pbk_path()`) |
| `src/core/at_parser.rs` | Парсер AT-ответов, URC-диспетчер (`+CMTI`, `+CDS`, `+CLIP`, `^CONN`, `^CEND`, `+CUSD`, `^RSSI`), приоритетная очередь |
| `src/core/serial_session.rs` | Живая COM-сессия `SerialSession`: зондирование телеметрии + `AT^CARDLOCK?` + `AT^CVOICE?`, `AT+CNMI?`/`AT+CPMS?`, полная AT-диагностика, `AT+CMGL=4`, `AT+CMGS` UCS-2, многострочный USSD `+CUSD:`, `AT+CLCC`, SIM `AT+CPBR`/`AT+CPBW` |
| `src/core/modem_manager.rs` | `ModemManager`, `ModemInstance`, 4-уровневое энергосбережение (`compute_poll_interval`) и диффинг снимков (`sync_snapshots`) для пропуска лишних UI-обновлений и публикации событий в `EventBus` |
| `src/core/pdu.rs` | Полный PDU-кодек (GSM-7, UCS-2, 8-bit, UDH multipart склейка, SMS-SUBMIT UCS-2, USSD DCS 15/72) |
| `src/core/scenarios.rs` | Структуры 7 типов шагов сценариев, `ScenarioRunResult`, `AutoRunGuard` |
| `src/core/scenario_runner.rs` | Исполнитель пошаговых и мультимодемных сценариев с IMSI-кэшем номера, учётом `sender_filter` в SMS-фолбэке баланса, ожиданием ответа `AT+CLCC`/`^CONN:` в голосовом шаге, живым прогрессом (`ProgressCallback`), отменой (`stop_flag`), сверкой баланса и автоэкспортом Excel |
| `src/core/db.rs` | Слой SQLite (`rusqlite` bundled): CRUD для SMS + `sms_tombstones` + `unread_sms_count`, `imsi_number_cache`, звонков, контактов (с `sim_index` и `get_contact`), сценариев, истории операций CSV и системного журнала |
| `src/core/excel.rs` | Генератор `UserData/Excel/scenario_results.xlsx` (`rust_xlsxwriter`), конструктор колонок и пресеты, защита от блокировки Excel |
| `src/core/audio_bridge.rs` | Параметры PCM 8 кГц 16-бит моно (320 байт/20 мс) и ресэмплинг WAV (`hound`) |
| `src/core/voice_service.rs` | Аудиомост `cpal` (`SampleFormat::F32` и `SampleFormat::I16`) + COM-порт голоса, выбор микрофона/динамика (`list_audio_devices`), импорт `.wav` с ресэмплингом (`import_wav_file`), запись с микрофона, воспроизведение с громкостью `0–100%` (`play_wav_on_speaker`) и удаление WAV |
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
| `ui/icons.slint` | Полный набор векторных SVG `Path`-иконок (`FluentIcon` с `icon-color`, включая `"sun"`, `"moon"`, `"calls"`, `"webdav"`) без зависимости от системных шрифтов |
| `ui/widgets.slint` | Переиспользуемые Fluent-компоненты с плавными `animate`-переходами (`FluentCard`, `FluentButton` с `icon-name`, `FluentNavItem` с бейджем непрочитанных, `FluentInput` с `edited(string)` и маскированием пароля `password`, `FluentLogBox` с выделением/`Ctrl+C`, `FluentKpiCard`, `FluentToggle`) |
| `ui/status_bar.slint` | Постоянный нижний статус-бар (ПК и компактный мобильный, векторная иконка WebDAV) |
| `ui/main_window.slint` | Главное адаптивное окно с `Window.icon`, автосворачиванием меню `< 768px` и плавной анимацией, левый Navigation Drawer + кнопки `↗`, живой бейдж модемов |
| `ui/detached_window.slint` | Оболочка открепляемого нативного окна Windows с `Window.icon`, запоминанием геометрии и синхронизацией `AppStore` |
| `ui/popup_window.slint` | Всплывающее окно поверх всех окон (`always-on-top`) с `Window.icon` и векторными SVG-иконками для `+CLIP` и `+CMTI` |
| `ui/workspace_builder.slint` | Динамический 3-колоночный Конструктор рабочего пространства (сетка 1/3–3/3 рядом в строках, порядок, пресеты в `settings.json`) |
| `ui/modules/*.slint` | 12 самодостаточных модулей (`network`, `multimodem`, `sms`, `ussd`, `calls`, `scenarios`, `contacts`, `terminal`, `debug`, `profiler`, `webdav`, `settings`) с `FluentLogBox`, маскированием паролей, `AT^CVOICE?` и двухкликовыми подтверждениями |
