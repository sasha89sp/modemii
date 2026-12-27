# ATLAS.md — Карта файлов и модулей проекта

## Корень репозитория и проектная память
| Файл | Назначение |
| --- | --- |
| `AGENTS.md` | Регламент модульности, портативности, проактивного логирования в Единый журнал, адаптивности UI и сопровождения документации |
| `BRIEF.md` | Паспорт проекта (сводка утверждённых требований и модулей) |
| `README.md` | Руководство пользователя: портативность (WAL), `--data-dir`, `--minimized`, SmartScreen и `SHA256SUMS.txt` |
| `LICENSE` | Лицензия MIT + атрибуция Slint Royalty-Free («Made with Slint») |
| `SPEC.md` | Полная функциональная спецификация 12 модулей |
| `ARCHITECTURE.md` | Трёхслойная архитектура, EventBus, схема SQLite и миграции |
| `ATLAS.md` | Данная карта файлов и ответственности каждого модуля |
| `DECISIONS.md` | Журнал архитектурных решений (ADR-001..ADR-040) |
| `HANDOFF.yaml` | Машиночитаемый статус проекта и точка входа |
| `BUGS.md` | Трекер багов, особенностей Huawei E173 и ограничений Windows/Slint |
| `CHANGELOG.md` | История версий программы (вшивается в UI через `include_str!`) |
| `rust-toolchain.toml` | Фиксация канала Rust (`stable`, `rustfmt`, `clippy`, `x86_64-pc-windows-msvc`) |
| `Cargo.toml` | Конфигурация Rust-крейта (`slint ~1.8` за фичей `ui` с аппаратным GPU-рендерером по умолчанию для плавности 60 FPS и векторных `Path`-иконок, `rusqlite bundled`, `argon2`, `chacha20poly1305`, `tracing`, `thiserror`, `windows-sys`, `winres`; быстрый release-профиль) |
| `build.rs` | Условная сборка Slint UI (`fluent`) и Windows-ресурсов (`assets/app.ico` с откатом на `app_icon.ico`, `app.manifest`, `/STACK:8388608`) при включённой фиче `ui`, плюс `BUILD_DATE` |
| `assets/app.ico` / `assets/app_icon.png` / `assets/app.manifest` | Иконка окон/бинарника (`app.ico`, резерв `app_icon.ico`) и Windows-манифест (Per-Monitor DPI v2, `longPathAware`, `asInvoker`) |
| `assets/icons/*.svg` | 17 отдельных векторных SVG-иконок навигации и действий (синхронизированы с `ui/icons.slint`) |
| `assets/i18n/ru.json` / `assets/i18n/en.json` | Полные словари локализации RU / EN для главного окна, 11 модулей, Конструктора и всплывающих окон |
| `.github/workflows/build.yml` | Мультиплатформенный CI/CD пайплайн (быстрый Windows Portable pre-release на push, полная матрица Windows / Android / Linux / macOS по тегу `v*` или `workflow_dispatch`, недельный кэш сайдкаров, автопубликация в GitHub Releases и Step Summary) |
| `.github/workflows/ci-check.yml` | Быстрый валидатор кода (<2 мин: `tsc --noEmit`, `npm run build`, `cargo check`, проверка shell-синтаксиса) |
| `scripts/` | Набор кроссплатформенных сборочных скриптов (`get-version.js`, `verify-binaries.sh`/`.ps1`, `package-windows.ps1`, `prepare-android-assets.sh`, `sign-android-apk.sh`, `generate-checksums.sh`) |

## Слой приложения и связки UI ↔ Core (`src/`)
| Файл | Назначение |
| --- | --- |
| `src/main.rs` | Тонкая обёртка (`windows_subsystem = "windows"`), вызывает `huawei_e173_studio::run()` |
| `src/lib.rs` | Главная точка входа `pub fn run()`: CLI-флаги (`--data-dir`, `--minimized`), `install_panic_hook`, `SingleInstance` до открытия БД, `init_tracing`, проверка мониторов, `slint::run_event_loop_until_quit()`, живой 1с таймер длительности звонка, автоочистка `DetachedWindow` + сброс Working Set при сворачивании в трей, трей, `wal_checkpoint(TRUNCATE)` |
| `src/background.rs` | Фоновый поток: 4-уровневый опрос телеметрии, URC (`+CLIP` с дедупликацией 25с / `+CMTI` с мгновенной выгрузкой SMS / `+CDS` / `+CUSD` / `^CONN:` / `^CEND:`), авто-учёт входящих и пропущенных звонков, авто-выгрузка SMS и одноразовый авто-PIN при подключении модема, автозапуск сценариев и расписание бэкапов |
| `src/app_state/mod.rs` | `AppRuntime`: единый реестр окон (`MainWindow` + `DetachedWindow`), ленивый 1-поточный Tokio (`spawn_async`), `EventBus`, `ModemManager`, `com_lock`, состояние выгруженных SMS/авто-PIN/фильтров модемов и входящих/пропущенных звонков |
| `src/app_state/scan.rs` | Обнаружение USB-модемов (`rescan_hardware_modems`), лёгкий опрос (`try_poll_known_modems_telemetry`), кэш `own_number` по IMSI и очистка сессионных ключей при отключении/смене SIM |
| `src/app_state/sms_offload.rs` | Автовыгрузка и очистка SMS (`SM`+`ME`) по всем готовым модемам с сохранением в SQLite, предупреждением >=80% заполнения SIM, безопасной 1-разовой разблокировкой SIM PIN и финализацией входящих/пропущенных звонков |
| `src/app_state/sync.rs` | Вещание настроек (вкл. `auto_sync_sms_on_attach`, `auto_unlock_sim_pin`, `sim_pin`, `active_own_number`), телеметрии, логов, честного статуса WebDAV и мини-окон Конструктора в `AppStore` |
| `src/app_state/sync_models.rs` | Обновление табличных моделей `AppStore` (`SmsRowData` и `CallRowData` с `modem_imei`/`modem_label`, фильтрация по активному модему, баннер `sms_sim_warning` >=80%, контакты, сценарии, отладка) |
| `src/app_state/popups.rs` | Всплывающие окна `PopupWindow` (`+CLIP` с логированием «Входящий»/«Пропущенный» и `AT+CLVL=5`, `+CMTI`), системный акцент `FluentTheme`, раскладка мини-окон и триггер бэкапов |
| `src/wiring_modem/mod.rs` | Композитор привязок модемных модулей (`network`, `sms`, `ussd`, `voice`) |
| `src/wiring_modem/network.rs` | Обработчики сети, переключения активного модема (`cycle_active_modem`, обновление SMS/звонков), фильтра звонков по модему и Мультимодема |
| `src/wiring_modem/sms.rs` | Обработчики SMS (единая выгрузка по всем модемам, фильтр по активному модему, «Ответить» в 1 клик с автовыбором SIM-модема, многочастная отправка UCS-2, папки/корзина, очистка SIM) |
| `src/wiring_modem/ussd.rs` | Обработчики USSD (выборочный пакетный запуск, ожидание `+CUSD:`, новые ответы сверху, автобаланс, сохранение пресетов) |
| `src/wiring_modem/voice.rs` | Обработчики голосовых звонков (`AT^CVOICE?`/`=0`, живой таймер, санитизация номера, вставка из буфера обмена, live-усиление звука, учёт направления `Исходящий`/`Входящий`, WAV) |
| `src/wiring_tools/mod.rs` | Композитор привязок инструментальных модулей (`scenarios`, `excel`, `contacts_debug`, `profiler_webdav`, `builder_prefs`, `settings_sync`) |
| `src/wiring_tools/scenarios.rs` | Обработчики редактора сценариев (7 типов шагов, редактирование на месте, автозапуск, публикация прогресса в `EventBus`) |
| `src/wiring_tools/excel.rs` | Обработчики конструктора колонок Excel (порядок, переименование, сброс, пресеты) |
| `src/wiring_tools/contacts_debug.rs` | Обработчики Контактов (живой поиск, 3 фильтра `Все`/`Только SIM`/`Только SQLite`, счётчик SIM `AT+CPBS?`, синхронизация и удаление с SIM `AT+CPBW=<индекс>`), AT-терминала/CSV/Syslog и модуля Отладки (полная AT-диагностика + экспорт дампа) |
| `src/wiring_tools/profiler_webdav.rs` | Обработчики диагностического блока модуля «Отладка и диагностика» (опциональный мониторинг ресурсов Windows, пик RAM, сводная диагностика, буфер обмена, анализатор узких мест) и базовой синхронизации WebDAV (`sync_bundle_safe`) |
| `src/wiring_tools/builder_prefs.rs` | Обработчики Настроек (интервалы энергосбережения, WAV-рингтоны, тест попапов) и свободного Конструктора мини-окон (пресеты с удалением, перетаскивание с шагом 16px, ресайз, фокус z-order, сворачивание, закрытие, авто-сетка 2×N) |
| `src/wiring_tools/settings_sync.rs` | Обработчики Этапа 2+: тема (`system`/`light`/`dark`), 3-режимное боковое меню, мобильные нижняя панель и статус-бар, расписание локальных/WebDAV-бэкапов и ручной «Создать бэкап сейчас», язык RU/EN, уровень логов, `SecretStore`, автозапуск, проверка релизов и конфликты БД WebDAV |

## Слой Core (`src/core/` — чистый Rust)
| Файл | Назначение |
| --- | --- |
| `src/core/mod.rs` | Экспорт подмодулей ядра |
| `src/core/errors.rs` | Структурированные ошибки `AppError` на `thiserror` + `user_message()` для UI |
| `src/core/logging.rs` | Ротируемый файловый логгер `tracing` (`UserData/Logs/`, 3×1 МБ), `install_panic_hook` (`crash.log`) и `crash_log_notice()` |
| `src/core/events.rs` | Шина событий `EventBus` и типы событий (`ModemEvent`, `UrcEvent`, `ModemSnapshot` с `cardlock` и `cvoice_status`) |
| `src/core/storage.rs` / `storage_types.rs` / `storage_tests.rs` | Портативное хранилище `UserData/`, схема v9 (`auto_sync_sms_on_attach`, `delete_sms_from_modem = true` по умолчанию с миграцией `< 9`, `auto_unlock_sim_pin`, `sim_pin_obf`, `#[serde(flatten)]`), атомарная запись, ротация бэкапов |
| `src/core/at_parser.rs` | Парсер AT-ответов, URC-диспетчер (`+CMTI`, `+CDS`, `+CLIP`, `^CONN`, `^CEND`, `+CUSD`, `^RSSI`), приоритетная очередь |
| `src/core/serial_session/` (`mod.rs`, `sms_ussd_sim.rs`, `parsers.rs`) | Живая COM-сессия `SerialSession`: зондирование (`AT+CPMS="ME","ME","ME"`, `AT+CNUM`, статус `SIM PIN`), выгрузка SMS с учётом сырых слотов, многочастная отправка UCS-2, `unlock_sim_pin`, USSD `+CUSD:`, `AT+CLCC`, SIM-контакты |
| `src/core/modem_manager.rs` | `ModemManager`, `ModemInstance`, 4-уровневое энергосбережение (`compute_poll_interval`) и диффинг снимков (`sync_snapshots`) для пропуска лишних UI-обновлений и публикации событий в `EventBus` |
| `src/core/pdu.rs` | Полный PDU-кодек (GSM-7, UCS-2, 8-bit, UDH multipart склейка, многочастный SMS-SUBMIT UCS-2 `>70` симв. с суррогатными парами, USSD DCS 15/72) |
| `src/core/scenarios.rs` | Структуры 7 типов шагов сценариев (`CallTimelineAction` с `PlayWavAfterSilence` и `FallbackIfNoSms`), `ScenarioRunResult`, `AutoRunGuard` |
| `src/core/scenario_runner.rs` / `scenario_parsers.rs` / `balance_reconcile.rs` / `voice_call_exec.rs` | Исполнитель сценариев с IMSI-кэшем, `sender_filter`, скоринговым парсером баланса (вкл. `extract_balance_from_sms`), хронологическим чекпоинтом `BEFORE`/`AFTER` (без ложного `СОВПАЛ`), модулем отложенной сверки `balance_reconcile.rs` для `ОЖИДАЕТ SMS`, прерываемым сном, отменой (`stop_flag`, `stopped_by_user`), учётом `wav_errors`, голосовым исполнителем `voice_call_exec.rs` (`VoiceCallOptions` + `delayed_balance_sms_wait_sec`) и автоэкспортом Excel |
| `src/core/db.rs` / `db_migrations.rs` | Слой SQLite (`rusqlite` bundled, схема v5 с `sms_messages.received_epoch_ms` и таблицей `scenario_balance_pending`, без `.unwrap()`/`expect()` в рабочем коде): `WAL`, `foreign_keys=ON`, `busy_timeout`, транзакционные миграции `PRAGMA user_version`, read-only `mode=ro&immutable=1`, `wal_checkpoint(TRUNCATE)`, `VACUUM INTO`, CRUD SMS/звонков/контактов/сценариев/логов |
| `src/core/excel.rs` | Генератор `UserData/Excel/scenario_results.xlsx` (`rust_xlsxwriter`), конструктор колонок и пресеты, защита от блокировки Excel |
| `src/core/audio_bridge.rs` | Параметры PCM 8 кГц 16-бит моно (320 байт/20 мс), атомарные `speaker_gain_pct`/`mic_gain_pct`/`vad_rms_threshold`, lock-free VAD (`rx_rms`, `rx_peak_rms`, `rx_speech_active`, `last_rx_voice_ms`), мягкий лимитер `apply_soft_gain` и валидируемый ресэмплинг WAV (`hound`, 8/16/24/32-bit Int и 32-bit Float) |
| `src/core/voice_service/` (`mod.rs`, `wav_io.rs`) | Аудиомост `cpal` (`F32` и `I16`) + COM-порт голоса: антиалиасинговая децимация микрофона (`MicDecimator`), интерполяция динамика (`SpeakerInterpolator`), усиление `apply_soft_gain`, jitter-буфер 150 мс, 20 мс pacing, FIFO `tx_wav_queue` + VAD RMS-обновление и управление WAV (`wav_io.rs`) |
| `src/core/secrets.rs` | Шифрование секретов `SecretStore`: Windows DPAPI (`CryptProtectData`/`CryptUnprotectData`) и кроссплатформенный `Argon2id` + `ChaCha20Poly1305` (с unit-тестом) |
| `src/core/sync_provider.rs` | Трейт `SyncProvider`, `DbConflictChoice`, `file_sha256` и конфликт-безопасное слияние `merge_settings_with_conflicts` (сравнение по `settings_revision` / `updated_at` / `device_id`, с unit-тестом) |
| `src/core/webdav.rs` | Асинхронный WebDAV-клиент (`SyncProvider`): MKCOL, вложенные каталоги `backups/<folder>/`, загрузка резервных копий `upload_backup_folder`, блокировка `.sync.lock`, снапшот БД `VACUUM INTO`, полевое слияние настроек и разрешение конфликта БД |
| `src/core/updater.rs` | Ручная проверка релизов GitHub API (`check_github_release`, semver-сравнение с unit-тестом; выключена по умолчанию, без автозагрузки `.exe`) |
| `src/core/profiler.rs` | Выключаемый профилировщик подсистем, анализатор узких мест (с учётом пика RAM), формирование отчёта с `BUILD_DATE` и экспорт `.txt` |

## Слой Platform (`src/platform/`)
| Файл | Назначение |
| --- | --- |
| `src/platform/mod.rs` | Кроссплатформенные трейты (`PathsProvider`, `TrayService`, `SingleInstance`, `ProcessMetricsProvider`, `Autostart`, `SystemTheme`, `PlatformBackend`), `ProcessMetrics`, `ensure_window_on_visible_monitor()` |
| `src/platform/windows/mod.rs` | Сборка Windows-реализации `WindowsPlatform` |
| `src/platform/windows/single_instance.rs` | Именованный Win32 Mutex (с хэшем `UserData`) + локальный loopback IPC `SHOW` для защиты от двойного запуска |
| `src/platform/windows/monitors.rs` | Проверка видимости окна на активных мониторах (`MonitorFromPoint` / `GetSystemMetrics`) с возвратом на основной экран |
| `src/platform/windows/serial_pnp.rs` | Поиск COM-портов с группировкой Huawei VID `0x12D1` (`PC UI`, `Application`, `Modem`), Read-Only чтение `HKLM\HARDWARE\DEVICEMAP\SERIALCOMM` и программный сброс USB-устройства Huawei (`restart_huawei_usb_device` через `pnputil /restart-device` с UAC по запросу) |
| `src/platform/windows/hotplug.rs` | Невидимое Win32-окно `WM_DEVICECHANGE` (`DBT_DEVICEARRIVAL` / `DBT_DEVICEREMOVECOMPLETE` / `DBT_DEVNODES_CHANGED`) |
| `src/platform/windows/ras.rs` | Автогенерация портативного `UserData/rasphone.pbk` и подключение/отключение Windows RAS Dial-Up через `rasdial.exe /PHONEBOOK:` с логином/паролем (`CREATE_NO_WINDOW`) |
| `src/platform/windows/tray.rs` | Системный трей Windows (`tray-icon`): чёткая 32×32 RGBA-иконка Fluent Blue «H» (`Icon::from_rgba`), восстановление по левому клику/двойному клику, меню «Показать» / «Выход» |
| `src/platform/windows/alerts.rs` | Win32 FFI утилиты: звуковое уведомление (`MessageBeep`), копирование и чтение текста из буфера обмена (`CF_UNICODETEXT`) и системный диалог выбора `.wav` (`comdlg32::GetOpenFileNameW`) |
| `src/platform/windows/desktop_forward.rs` | Win32-доставка SMS без бота: буфер обмена с резервной копией, `ShellExecuteW` `tg://`, `EnumWindows` + `AttachThreadInput`, `Ctrl+1..8` для закреплённых вкладок Firefox, обязательная проверка активного окна и `SendInput` (`VK_CONTROL` + `0x56`) |
| `src/platform/windows/autostart.rs` | Автозапуск Windows (взаимоисключающие `HKCU\Run` или ярлык `.lnk` в `shell:startup` с `--minimized` + диагностика перемещения `.exe`) |
| `src/platform/windows/theme.rs` | Чтение системной темы Windows (`AppsUseLightTheme`) и акцентного цвета DWM |
| `src/platform/windows/metrics.rs` | Метрики процесса Windows (`GetProcessTimes`, Working Set, PeakWorkingSetSize, Private Bytes, Handles, GDI/USER) и `trim_process_working_set()` (`SetProcessWorkingSetSize`) для сброса RAM в трее |

## Слой Slint UI (`ui/`)
| Файл | Назначение |
| --- | --- |
| `ui/app_store.slint` | Глобальное хранилище `global AppStore` и общие структуры данных/колбэки (`builder-windows-model`, `sidebar-mode`, `mobile-bottom-bar`, `mobile-status-bar-pos`, `call-speaker-gain-pct`, `debug-error-count`, `scheduled-backup-*` и др. — Single Source of Truth для всех окон) |
| `ui/theme.slint` | Палитра Windows 11 Fluent Design (светлая/тёмная темы, динамический системный акцент Windows DWM, `touch-mode` 44px для `< 768px` и адаптивный `compact-layout` для узких областей просмотра `< 760px`) |
| `ui/icons.slint` | Полный набор векторных SVG `Path`-иконок (`FluentIcon` с `icon-color`, дублированы как `assets/icons/*.svg`) без зависимости от системных шрифтов |
| `ui/widgets.slint` | Переиспользуемые Fluent-компоненты с плавными `animate`-переходами, переносом текста в `FluentToggle`, эллипсисом (`overflow: elide`), `padding-bottom: 14px` в `FluentLogBox` и `touch-mode` 44px |
| `ui/status_bar.slint` | Постоянный статус-бар с `@tr(...)` и честным цветовым статусом `webdav-state` (`unconfigured` / `configured` / `ok` / `error`), размещаемый на мобильном экране сверху/снизу либо скрываемый |
| `ui/main_window.slint` | Главное адаптивное окно: 3-режимное десктопное меню (`expanded`/`icons`/`hidden`), мобильная overlay-шторка со свайпами + быстрая нижняя панель `< 768px` и настраиваемый мобильный статус-бар |
| `ui/detached_window.slint` | Оболочка открепляемого нативного окна Windows для всех 11 модулей + `WorkspaceBuilder` с `Window.icon`, `min-width: 360px`, запоминанием геометрии и синхронизацией `AppStore`/`FluentTheme` |
| `ui/popup_window.slint` | Всплывающее окно поверх всех окон (`always-on-top`) с `@tr(...)`, `Window.icon`, системным акцентом и векторными SVG-иконками для `+CLIP` и `+CMTI` |
| `ui/builder_window.slint` | Компоненты `BuilderCell` и свободное перетаскиваемое мини-окно `BuilderMiniWindow` (перемещение мышью с шагом 16px, ресайз за правый/нижний край и угол, сворачивание, закрытие, фокус z-order, внутренняя прокрутка) |
| `ui/workspace_builder.slint` | Свободный Конструктор рабочего пространства: компактная 1-строчная панель управления, выдвижная шторка `⚙ Модули` без фантомных отступов, кнопка `⊞ Авто-сетка`, полотно мини-окон на ПК и 1-колоночный стек на `< 768px` |
| `ui/modules/*.slint` | 11 самодостаточных адаптивных модулей с `@tr(...)`, поддержкой `compact-override` от мини-окон/открепления и `FluentTheme.compact-layout`, ограниченной прокруткой списков (звонки/SMS/контакты), кнопками вставки номера, громкостью разговора и сгруппированными Настройками; каждый файл `<= 500` строк |

## Слой Tauri v2 Backend (`src-tauri/` — v1.9.7)
| Файл | Назначение |
| --- | --- |
| `src-tauri/Cargo.toml` / `build.rs` | Манифест Tauri v2 крейта (`1.9.7`), зависимости (`tauri ^2.13.1` с desktop `tray-icon`, `reqwest` c `socks`, `sha2`, `hex`, `zip`), проброс `BUILD_NUMBER` из CI и `huawei_e173_studio` (`default-features = false`) |
| `src-tauri/tauri.conf.json` / `tauri.android.conf.json` | Конфигурации Windows Portable (`visible: false` до `window_mark_ready`) и Android (`1.9.7`, строгая оффлайн CSP `'self'` без внешних шрифтов, `withGlobalTauri: true`) |
| `src-tauri/capabilities/default.json` | Разрешения окна Tauri v2 |
| `src-tauri/src/main.rs` / `lib.rs` | Тонкая обёртка, Windows `SingleInstance` Mutex + `SHOW` до открытия БД, тихий `--minimized` (без premature maximize, `win.hide()` + `trim_process_working_set()`), резервный 3200мс таймер показа окна (`BOOT_SHOW_FALLBACK`), инициализация трея и воркера, тихое сворачивание по `[X]`, стартовый `cleanup_after_update`, `#[tauri::command]` (вкл. `window_mark_ready`, `settings_repair_autostart`) и `wal_checkpoint(TRUNCATE)` при выходе |
| `src-tauri/src/dto.rs` | Serde DTO (`APP_VERSION = "1.9.7"`), `AppSettingsDto` (вкл. `autostart_needs_repair` / `autostart_detail`), `SmsSyncResultDto`, `DebugTelemetryDto`, `StateSyncEventDto`, `taskPresets`, разделение `active_port` / `source_port` |
| `src-tauri/src/tray.rs` | Нативный системный трей Tauri v2 (иконка + живое меню `Модем · SMS`, восстановление `show_main_window` с применением `maximized`, `Поиск модемов (COM)`, `Перезапустить программу`, `Выход`; заглушка на Android/iOS) |
| `src-tauri/src/com_guard.rs` | Сторожевая обёртка над `com_mutex` + lock-free per-port реестр `PortLockRegistry` (`acquire`/`try_acquire` на каждый порт `COMx` с таймаутом и отслеживанием владельца) |
| `src-tauri/src/automation_outbox.rs` | Модульный SMS-шлюз (Telegram / Webhook): режимы `new_only` / `all_unread`, последовательная пакетная отправка с тегом модема, очередь автоповтора `OUTBOX` (15с), откат на локальный `SOCKS5h` (`10808`/`10809`) и автопоиск `Chat ID` (`getUpdates`) |
| `src-tauri/src/sms_forwarder.rs` | Асинхронная FIFO-очередь (`tokio::sync::mpsc`, пауза 1000 мс) для автопересылки SMS без бота через `desktop_forward.rs` с дедупликацией `sms_forward_log` (SQLite v4) и логированием в Единый журнал |
| `src-tauri/src/popups.rs` | Прозрачное desktop-окно уведомлений поверх всех окон (`#popup-overlay`, стопка как в Telegram, позиционирование по `work_area()` в 4 углах экрана, прямой триггер `trigger_rust_popup` из воркера со звуком и автоскрытием SMS) |
| `src-tauri/src/sound.rs` | Нативное воспроизведение звуковых уведомлений SMS и звонка (Windows `winmm::PlaySoundW` для `.wav` из `UserData/Sounds/` с откатом на `MessageBeep`) |
| `src-tauri/src/worker.rs` | Фоновый воркер: `WM_DEVICECHANGE` USB Hotplug, быстрый стартовый поиск (350 мс), 4-уровневый опрос энергосбережения, URC (`+CMTI`, `+CLIP`, `+CUSD`) на всех онлайн-модемах, автовыгрузка SMS (`SM + ME` → SQLite), отложенная сверка баланса, автопересылка + повторы `OUTBOX` и события `asrx://state-sync` / `asrx://urc-call` |
| `src-tauri/src/diagnostics.rs` | Паспорт среды (`UserData/`, `read_only`, CLI, автозапуск, `ui_ready`, трей, воркер, hotplug, счётчики SQLite, время скана, `custom_templates`) и сбор телеметрии для `debug_get_telemetry` |
| `src-tauri/src/updater/` (`mod.rs`, `network.rs`, `parser.rs`, `apply.rs`) | Модульное самообновление GitHub Releases: REST API + Atom + SOCKS5h (`10808`/`10809`), SemVer + `BUILD_NUMBER`, потоковый SHA-256 + `asrx://update-progress`, ZIP-бэкап `UserData/`, проверка `MZ`, горячая замена `.exe` с откатом и стартовая очистка |
| `src-tauri/src/core_bridge/` (`mod.rs`, `scanner.rs`, `scenario_meta.rs`, `settings.rs`) | Мост типов `src/core/` ↔ Tauri DTO, метаданные шагов сценария (`id`/`enabled`/`note` в `settings.extra`), фильтрация выключенных шагов, одноразовая миграция `taskPresets → Scenario`, PnP/COM-сканирование с диагностикой портов (`ScanOutput`) и автовыгрузкой SMS, авто-PIN, маппинг настроек (вкл. `autostart_needs_repair` / `autostart_detail`, `customStepTemplates`)/Конструктора/WebDAV/WAV/Profiler |
| `src-tauri/src/activity.rs` | Единая наблюдаемость: `activity-ring.jsonl` (10k), `sanitize_log_text`, постраничная история (500/батч), F9 скриншоты и экспорт `.txt` |
| `src-tauri/src/state.rs` | Реальный runtime (`PortableStorage`, `Database`, `EventBus`, `ModemManager`, `Profiler`, `VoiceService`, `com_mutex`, `rescan_flag`, `minimized_to_tray`, `main_window_shown`, `boot_ui_ms`, общий `build_bootstrap_snapshot`, 1-проходная инициализация SMS-хэшей, диагностика старта и автозапуска) |
| `src-tauri/src/commands/*.rs` | 10 модулей неблокирующих `async fn` + `spawn_blocking` IPC-команд (`modem` с `build_bootstrap_snapshot`, `sms_ussd`, `calls` [вкл. `call_run_voice_preset` с живым прогрессом `asrx://scenario-progress` по `stepId` и `WARN`-аудитом WAV], `scenarios_excel`, `contacts_at`, `debug_webdav`, `settings_backup` [вкл. `settings_repair_autostart` и `window_mark_ready`], `backups_secrets`, `automation`, `updater`) |
| `.github/workflows/build.yml` / `ci-check.yml` / `build-tauri.yml` | Кроссплатформенный CI/CD и быстрая валидация (плоский `HuaweiE173Studio.exe` в `scripts/package-windows.ps1`) |

## Слой React + TypeScript Frontend (`src/` — Argus Monitor Obsidian, v1.9.7)
| Файл | Назначение |
| --- | --- |
| `src/styles/tokens.css` / `src/index.css` | Цветовые токены Dark/Light/System, `.btn-amber`, `.prop-table`, `.data-table`, мини-окна Конструктора (`@container miniwin`), адаптив `@container appstage` (`<1180px` / `<768px` / `390px` / `360px`) и рамка предпросмотра ПК/Планшет/Телефон |
| `src/types/models.ts` | TypeScript DTO (`APP_VERSION_FALLBACK = '1.9.7'`, `autostartNeedsRepair`, `autostartDetail`, `delayedBalanceSmsWaitSec`, `ScenarioStepDto` с `enabled`/`note`, `CustomStepTemplateDto`, `ScenarioProgressEventDto`, настройки VAD, `ViewportMode`, `DebugTelemetryDto`, `StateSyncEventDto` с `scenarioRuns`, `QuickBarPresetItem`, `DesktopForwardConfigDto`, `AppUpdateCheckResult`) |
| `src/utils/sanitize.ts` / `src/utils/otp.ts` / `src/utils/scenarioHelpers.ts` / `src/utils/scenarioTemplates.ts` | Клиентский санитизатор секретов, OTP-экстрактор, утилиты сценариев (8 типов шагов вкл. `Контакт`, `normalizeStepFieldsOnTypeChange`, `formatStepParamsSummary`, мульти-секундный таймлайн, `findMissingWavFiles`, CSV импорт/экспорт, `StepRunState`, `formatTalkDuration`) и каталог из 17 сгруппированных шаблонов шагов |
| `src/api/activityLogger.ts` | Единый клиентский логгер действий (без фейкового сида внутри Tauri) и экспорт `.txt` |
| `src/api/snapshot.ts` | Нормализация `BootstrapSnapshotDto` (`normalizeBootstrapSnapshot`, `autostartNeedsRepair`, `autostartDetail`, `delayedBalanceSmsWaitSec`, `topBarPresetIds`, `customStepTemplates`, VAD-параметры) и безопасный `resolveActiveModem` |
| `src/api/tauriBridge.ts` | Двойной типизированный IPC-мост (`invoke`, `createNeutralTauriSnapshot` без фейковых данных, `settingsRepairAutostart`, `windowMarkReady`, `call_wav_record_start`/`call_wav_record_stop`, `callRunVoicePreset` с `stepId`, события `asrx://state-sync`, `asrx://urc-call`, `asrx://update-progress` + браузерный предпросмотр) |
| `src/main.tsx` | Точка входа фронтенда с синхронным применением кэшированной темы `localStorage['e173_theme']` до монтирования React |
| `src/components/AppShell.tsx` / `ErrorBoundary.tsx` / `Icons.tsx` / `SvgGauges.tsx` / `ToastStack.tsx` / `PopupStack.tsx` / `PopupOverlayApp.tsx` / `SimPinPukModal.tsx` / `AboutUpdateCard.tsx` / `AutomationSettingsCard.tsx` / `DesktopForwardCard.tsx` / `BackupsListCard.tsx` / `ScenarioStepToolbar.tsx` / `ScenarioTabStrip.tsx` / `ScenarioQuickPickers.tsx` / `ScenarioVadBar.tsx` / `WavRecorderPanel.tsx` | Оболочка, верхний бар `.app-quickbar`, 11 плоских пунктов меню + Конструктор, `ScenarioTabStrip`, компактные inline `<select>` в `ScenarioQuickPickers`, `ScenarioStepToolbar`, `WavRecorderPanel`, `ScenarioVadBar` и общие компоненты |
| `src/screens/*.tsx` | 12 экранов (`Modem`, `Multimodem`, `Sms`, `Ussd`, `Calls`, `Scenarios` [2-колоночная шапка, клик по строке с автосохранением, inline-подстановка USSD/Контактов и переключатели DCS/SQLite\|SIM, однострочная кнопка `Отмена` в статусе, сворачиваемый Конструктор Excel без колонки `Ок`, цветные бейджи `ОЖИДАЕТ SMS`/`СОВПАЛ`], `Contacts`, `AtTerminal`, `Debug`, `WebDav`, `Settings` [настройка `delayedBalanceSmsWaitSec`, статус автозапуска и кнопка `🔧 Исправить путь`], `Constructor`) |
| `src/App.tsx` | Корневой контроллер состояния с нейтральным стартовым состоянием до гидратации `appBootstrap`, вызовом `windowMarkReady` по `rAF×2`, кэшем темы в `localStorage`, пропуском дублирующего catch-up после `state-sync`, живой подпиской на `asrx://state-sync` и `asrx://urc-call`, живым 1.5с опросом Отладки, единым исполнителем шагов сценариев, ремонтом автозапуска и `renderModuleScreen` для вкладок и мини-окон |

