# ATLAS.md — Карта файлов и модулей проекта

## Корень репозитория и проектная память
| Файл | Назначение |
| --- | --- |
| `AGENTS.md` | Регламент модульности, портативности, стартовая фраза и сопровождение документации |
| `BRIEF.md` | Паспорт проекта (сводка утверждённых требований и модулей) |
| `README.md` | Руководство пользователя: портативность (WAL), `--data-dir`, `--minimized`, SmartScreen и `SHA256SUMS.txt` |
| `LICENSE` | Лицензия MIT + атрибуция Slint Royalty-Free («Made with Slint») |
| `SPEC.md` | Полная функциональная спецификация 12 модулей |
| `ARCHITECTURE.md` | Трёхслойная архитектура, EventBus, схема SQLite и миграции |
| `ATLAS.md` | Данная карта файлов и ответственности каждого модуля |
| `DECISIONS.md` | Журнал архитектурных решений (ADR-001..ADR-014) |
| `HANDOFF.yaml` | Машиночитаемый статус проекта и точка входа |
| `BUGS.md` | Трекер багов, особенностей Huawei E173 и ограничений Windows/Slint |
| `CHANGELOG.md` | История версий программы (вшивается в UI через `include_str!`) |
| `rust-toolchain.toml` | Фиксация канала Rust (`stable`, `rustfmt`, `clippy`, `x86_64-pc-windows-msvc`) |
| `Cargo.toml` | Конфигурация Rust-крейта (`slint ~1.8` за фичей `ui` по умолчанию, `rusqlite bundled`, `argon2`, `chacha20poly1305`, `tracing`, `thiserror`, `windows-sys`, `winres`; быстрый release-профиль: `opt-level = 1` для локального крейта + `package."*".opt-level = 2` для всех зависимостей, `lto = false`, `codegen-units = 16`, `strip = true`) |
| `build.rs` | Условная сборка Slint UI (`fluent`) и Windows-ресурсов (`app_icon.ico`, `app.manifest`, `/STACK:8388608`) при включённой фиче `ui`, плюс `BUILD_DATE` |
| `assets/app_icon.png` / `assets/app_icon.ico` / `assets/app.manifest` | Иконка окон/бинарника и Windows-манифест (Per-Monitor DPI v2, `longPathAware`, `asInvoker`) |
| `assets/i18n/ru.json` / `assets/i18n/en.json` | Словари локализации RU / EN для интерфейса |
| `.github/workflows/build.yml` | CI/CD Windows x64 (`CARGO_INCREMENTAL=0`, `+crt-static`, `cache-on-failure: true`): `build-and-test` сначала прогоняет 9 unit-тестов ядра без Slint (`cargo test --lib --release --no-default-features`), затем 1 раз собирает Slint UI (`cargo build --release`), выкладывает `.exe`, `.zip`, `SHA256SUMS.txt`, `Cargo.lock` и GitHub Release на `v*`; `lint-and-audit` — на PR/ручной запуск |

## Слой приложения и связки UI ↔ Core (`src/`)
| Файл | Назначение |
| --- | --- |
| `src/main.rs` | Тонкая обёртка (`windows_subsystem = "windows"`), вызывает `huawei_e173_studio::run()` |
| `src/lib.rs` | Главная точка входа `pub fn run()`: CLI-флаги (`--data-dir`, `--minimized`), `install_panic_hook`, `SingleInstance` до открытия БД, `init_tracing`, проверка мониторов, `slint::run_event_loop_until_quit()`, трей, `wal_checkpoint(TRUNCATE)` |
| `src/background.rs` | Фоновый поток: 4-уровневый опрос COM/телеметрии, URC (`+CLIP`/`+CMTI`/`+CDS`/`+CUSD`/`^CONN:`/`^CEND:`), `AT+CLCC`, автозапуск сценариев по оператору |
| `src/app_state/mod.rs` | `AppRuntime`: единый реестр окон (`MainWindow` + `DetachedWindow`), `EventBus`, `ModemManager`, `com_lock`, отслеживание активности/трея (`PowerState`), сканирование модемов с диффингом, аудиоустройства и WAV-оповещения |
| `src/app_state/sync.rs` | Вещание состояния `AppStore` во все открытые окна, `storage-warning-banner`, `crash-log-notice`, `active-cvoice-status`, встроенный `CHANGELOG.md`, 3-колоночный Конструктор, `format_system_log` |
| `src/app_state/popups.rs` | Всплывающие окна `PopupWindow` (`+CLIP` входящий звонок с подстановкой контакта и `+CMTI` новое SMS) |
| `src/wiring_modem/mod.rs` | Композитор привязок модемных модулей (`network`, `sms`, `ussd_voice`) |
| `src/wiring_modem/network.rs` | Обработчики сети (`AT^SYSCFG`, `AT^U2DIAG`, `AT+CFUN=1,1`, портативный RAS `.pbk`) и Мультимодема |
| `src/wiring_modem/sms.rs` | Обработчики SMS (живой поиск, папки, массовое удаление, отправка UCS-2, синхронизация обеих памятей SIM `SM` + модем `ME`, отдельная загрузка с SIM и очистка памяти SIM `AT+CMGD`, диагностика `AT+CNMI?`/`AT+CPMS?` и `+CDS:`) |
| `src/wiring_modem/ussd_voice.rs` | Обработчики USSD (выборочный пакетный запуск, ожидание `+CUSD:`, автобаланс) и звонков (`AT^CVOICE?`, `AT^CVOICE=0`, импорт `.wav`, выбор микрофона/динамика, `AT+CLCC`, перезвон, прослушивание/удаление WAV) |
| `src/wiring_tools/mod.rs` | Композитор привязок инструментальных модулей (`scenarios_excel`, `contacts_debug`, `system_builder`, `settings_sync`) |
| `src/wiring_tools/scenarios_excel.rs` | Обработчики редактора сценариев (7 типов шагов, редактирование на месте, автозапуск, публикация прогресса в `EventBus`) и конструктора колонок Excel (порядок, переименование, сброс, пресеты) |
| `src/wiring_tools/contacts_debug.rs` | Обработчики Контактов (живой поиск, синхронизация SIM, удаление с SIM `AT+CPBW=<индекс>`), AT-терминала/CSV/Syslog и модуля Отладки (полная AT-диагностика + экспорт дампа) |
| `src/wiring_tools/system_builder.rs` | Обработчики Профилировщика (пик RAM, буфер обмена, анализатор узких мест, фильтруемый журнал), WebDAV (`sync_bundle_safe`), Настроек (интервалы, WAV-рингтоны) и Конструктора |
| `src/wiring_tools/settings_sync.rs` | Обработчики Этапа 2: режим темы (`system`/`light`/`dark`), язык RU/EN, уровень логов, `SecretStore` (DPAPI / мастер-пароль Argon2), автозапуск Windows + починка пути, ручная проверка GitHub Releases и 3-вариантное разрешение конфликта БД WebDAV |

## Слой Core (`src/core/` — чистый Rust)
| Файл | Назначение |
| --- | --- |
| `src/core/mod.rs` | Экспорт подмодулей ядра |
| `src/core/errors.rs` | Структурированные ошибки `AppError` на `thiserror` + `user_message()` для UI |
| `src/core/logging.rs` | Ротируемый файловый логгер `tracing` (`UserData/Logs/`, 3×1 МБ), `install_panic_hook` (`crash.log`) и `crash_log_notice()` |
| `src/core/events.rs` | Шина событий `EventBus` и типы событий (`ModemEvent`, `UrcEvent`, `ModemSnapshot` с `cardlock` и `cvoice_status`) |
| `src/core/storage.rs` / `storage_tests.rs` | Портативное хранилище `UserData/`, `--data-dir`/`--minimized`, ленивые каталоги, режим «только чтение» и защита от даунгрейда, атомарная запись `settings.json` (v7, сохранение неизвестных полей `#[serde(flatten)]`), ротация бэкапов (3 копии) и unit-тесты |
| `src/core/at_parser.rs` | Парсер AT-ответов, URC-диспетчер (`+CMTI`, `+CDS`, `+CLIP`, `^CONN`, `^CEND`, `+CUSD`, `^RSSI`), приоритетная очередь |
| `src/core/serial_session.rs` | Живая COM-сессия `SerialSession`: зондирование телеметрии + `AT^CARDLOCK?` + `AT^CVOICE?`, `AT+CNMI?`/`AT+CPMS?`, полная AT-диагностика, `AT+CMGL=4` по `SM`/`ME`, очистка хранилища SMS (`AT+CMGD=1,4` с поштучным откатом), `AT+CMGS` UCS-2, многострочный USSD `+CUSD:`, `AT+CLCC`, SIM `AT+CPBR`/`AT+CPBW` |
| `src/core/modem_manager.rs` | `ModemManager`, `ModemInstance`, 4-уровневое энергосбережение (`compute_poll_interval`) и диффинг снимков (`sync_snapshots`) для пропуска лишних UI-обновлений и публикации событий в `EventBus` |
| `src/core/pdu.rs` | Полный PDU-кодек (GSM-7, UCS-2, 8-bit, UDH multipart склейка, SMS-SUBMIT UCS-2, USSD DCS 15/72) |
| `src/core/scenarios.rs` | Структуры 7 типов шагов сценариев, `ScenarioRunResult`, `AutoRunGuard` |
| `src/core/scenario_runner.rs` | Исполнитель пошаговых и мультимодемных сценариев с IMSI-кэшем номера, учётом `sender_filter` в SMS-фолбэке баланса, ожиданием ответа `AT+CLCC`/`^CONN:` в голосовом шаге, живым прогрессом (`ProgressCallback`), отменой (`stop_flag`), сверкой баланса и автоэкспортом Excel |
| `src/core/db.rs` / `db_migrations.rs` | Слой SQLite (`rusqlite` bundled): `WAL`, `foreign_keys=ON`, `busy_timeout`, транзакционные миграции `PRAGMA user_version`, read-only `mode=ro&immutable=1`, `wal_checkpoint(TRUNCATE)`, `VACUUM INTO` снапшоты, CRUD SMS/звонков/контактов/сценариев/логов и unit-тесты |
| `src/core/excel.rs` | Генератор `UserData/Excel/scenario_results.xlsx` (`rust_xlsxwriter`), конструктор колонок и пресеты, защита от блокировки Excel |
| `src/core/audio_bridge.rs` | Параметры PCM 8 кГц 16-бит моно (320 байт/20 мс) и ресэмплинг WAV (`hound`) |
| `src/core/voice_service.rs` | Аудиомост `cpal` (`SampleFormat::F32` и `SampleFormat::I16`) + COM-порт голоса, выбор микрофона/динамика (`list_audio_devices`), импорт `.wav` с ресэмплингом (`import_wav_file`), запись с микрофона, воспроизведение с громкостью `0–100%` (`play_wav_on_speaker`) и удаление WAV |
| `src/core/secrets.rs` | Шифрование секретов `SecretStore`: Windows DPAPI (`CryptProtectData`/`CryptUnprotectData`) и кроссплатформенный `Argon2id` + `ChaCha20Poly1305` (с unit-тестом) |
| `src/core/sync_provider.rs` | Трейт `SyncProvider`, `DbConflictChoice`, `file_sha256` и конфликт-безопасное слияние `merge_settings_with_conflicts` (с unit-тестом) |
| `src/core/webdav.rs` | Асинхронный WebDAV-клиент (`SyncProvider`): MKCOL, тест, удалённая блокировка `.sync.lock`, снапшот БД `VACUUM INTO`, полевое слияние настроек и 3-вариантное разрешение конфликта БД |
| `src/core/updater.rs` | Ручная проверка релизов GitHub API (`check_github_release`, semver-сравнение с unit-тестом; выключена по умолчанию, без автозагрузки `.exe`) |
| `src/core/profiler.rs` | Выключаемый профилировщик подсистем, анализатор узких мест (с учётом пика RAM), формирование отчёта с `BUILD_DATE` и экспорт `.txt` |

## Слой Platform (`src/platform/`)
| Файл | Назначение |
| --- | --- |
| `src/platform/mod.rs` | Кроссплатформенные трейты (`PathsProvider`, `TrayService`, `SingleInstance`, `ProcessMetricsProvider`, `Autostart`, `SystemTheme`, `PlatformBackend`), `ProcessMetrics`, `ensure_window_on_visible_monitor()` |
| `src/platform/windows/mod.rs` | Сборка Windows-реализации `WindowsPlatform` |
| `src/platform/windows/single_instance.rs` | Именованный Win32 Mutex (с хэшем `UserData`) + локальный loopback IPC `SHOW` для защиты от двойного запуска |
| `src/platform/windows/monitors.rs` | Проверка видимости окна на активных мониторах (`MonitorFromPoint` / `GetSystemMetrics`) с возвратом на основной экран |
| `src/platform/windows/serial_pnp.rs` | Поиск COM-портов с группировкой Huawei VID `0x12D1` (`PC UI`, `Application`, `Modem`), общие COM-порты и Read-Only резервное чтение реестра `HKLM\HARDWARE\DEVICEMAP\SERIALCOMM` |
| `src/platform/windows/hotplug.rs` | Невидимое Win32-окно `WM_DEVICECHANGE` (`DBT_DEVICEARRIVAL` / `DBT_DEVICEREMOVECOMPLETE` / `DBT_DEVNODES_CHANGED`) |
| `src/platform/windows/ras.rs` | Автогенерация портативного `UserData/rasphone.pbk` и подключение/отключение Windows RAS Dial-Up через `rasdial.exe /PHONEBOOK:` с логином/паролем (`CREATE_NO_WINDOW`) |
| `src/platform/windows/tray.rs` | Системный трей Windows (`tray-icon`), пункты «Показать» / «Выход» |
| `src/platform/windows/alerts.rs` | Win32 FFI утилиты: звуковое уведомление (`MessageBeep`), копирование текста в буфер обмена (`CF_UNICODETEXT`) и системный диалог выбора `.wav` (`comdlg32::GetOpenFileNameW`) |
| `src/platform/windows/autostart.rs` | Автозапуск Windows (взаимоисключающие `HKCU\Run` или ярлык `.lnk` в `shell:startup` с `--minimized` + диагностика перемещения `.exe`) |
| `src/platform/windows/theme.rs` | Чтение системной темы Windows (`AppsUseLightTheme`) и акцентного цвета DWM |
| `src/platform/windows/metrics.rs` | Метрики процесса Windows: `GetProcessTimes` (CPU Total/User/Kernel/Peak), Working Set, PeakWorkingSetSize, Private Bytes, Handles, GDI/USER |

## Слой Slint UI (`ui/`)
| Файл | Назначение |
| --- | --- |
| `ui/app_store.slint` | Глобальное хранилище `global AppStore` и общие структуры данных/колбэки (Single Source of Truth для `MainWindow`, `DetachedWindow` и `WorkspaceBuilder`) |
| `ui/theme.slint` | Палитра Windows 11 Fluent Design (светлая/тёмная темы) |
| `ui/icons.slint` | Полный набор векторных SVG `Path`-иконок (`FluentIcon` с `icon-color`, включая `"sun"`, `"moon"`, `"calls"`, `"webdav"`) без зависимости от системных шрифтов |
| `ui/widgets.slint` | Переиспользуемые Fluent-компоненты с плавными `animate`-переходами (`FluentCard`, `FluentButton` без тяжелого `FluentIcon`, отдельный `FluentIconButton` для кнопок с SVG-иконками, `FluentNavItem` с бейджем и inline `Path` открепления, `FluentInput` с `edited(string)` и `password`, `FluentLogBox` с `Ctrl+C`, `FluentKpiCard`, `FluentToggle`) |
| `ui/status_bar.slint` | Постоянный нижний статус-бар (ПК и компактный мобильный, векторная иконка WebDAV) |
| `ui/main_window.slint` | Главное адаптивное окно с `Window.icon`, `@tr(...)` RU/EN, десктопным меню (`↗`) и мобильной overlay-шторкой `< 768px` (затемнение + свайп-жесты, скрытые `↗`) |
| `ui/detached_window.slint` | Оболочка открепляемого нативного окна Windows для 12 модулей (без дублирования `WorkspaceBuilder`) с `Window.icon`, запоминанием геометрии и синхронизацией `AppStore` |
| `ui/popup_window.slint` | Всплывающее окно поверх всех окон (`always-on-top`) с `Window.icon` и векторными SVG-иконками для `+CLIP` и `+CMTI` |
| `ui/workspace_builder.slint` | Динамический 1/2/3-колоночный Конструктор рабочего пространства (`for cell in row.cells: BuilderCell` — всего 1 шаблон `BuilderCell` = 9 копий модулей вместо 36) |
| `ui/modules/*.slint` | 12 самодостаточных модулей (`network`, `multimodem`, `sms`, `ussd`, `calls`, `scenarios`, `contacts`, `terminal`, `debug`, `profiler`, `webdav` с 3-вариантной карточкой конфликта БД, `settings` с темой/языком/логами/SecretStore/автозапуском/обновлениями) |
