# CHANGELOG.md — История версий Huawei E173 Studio

## [2.0.6] — 2026-12-31 (Исправление ложного режима «только чтение» SQLite v6, зависания «Вся история», фолбэка AT^RESET и добавление поиска по настройкам)
### Исправлено и улучшено
- **Автовыгрузка SMS и ложный режим SQLite «только чтение» (`src/core/db_migrations.rs`, `src-tauri/src/commands/sms_ussd.rs`):**
  - Исправлен рассинхрон `CURRENT_DB_VERSION = 5` при наличии миграции `v6` (`ussd_history` / `at_history`): начиная со второго запуска, ядро ошибочно считало базу v6 «более новой версией» (`6 > 5`) и блокировало SQLite и `settings.json` в режим `read_only`, срывая автовыгрузку SMS (`SMS_OFFLOAD_ERR`). `CURRENT_DB_VERSION` поднят до `6`.
  - В команду `sms_clear_sim` (`AT+CMGD=1,4`) добавлена ранняя защита: при `read_only = true` очистка SIM запрещается с записью `WARN: SMS_CLEAR_RO` в Единый журнал, не допуская удаления сообщений с SIM-карты.
- **Устранение зависания экрана «Отладка» и кнопки «Вся история» (`src/core/db.rs`, `src-tauri/src/diagnostics.rs`, `src-tauri/src/activity.rs`, `src-tauri/src/commands/debug_webdav.rs`, `src/App.tsx`, `src/screens/DebugScreen.tsx`, `src/api/activityLogger.ts`):**
  - В `Database` добавлены быстрые запросы `SELECT COUNT(1)` (`count_sms_all`, `count_calls`, `count_contacts`, `count_scenario_runs`); `build_debug_telemetry()` больше не выгружает тысячи записей каждые 1.5 с под `Mutex`.
  - `ActivityMonitor::query()` переписан на однопроходный подсчёт с клонированием только запрошенного среза (страница по умолчанию `200`, максимум `2000`).
  - `activity_record` и `activity_query` переведены в `async fn` + `spawn_blocking`, чтобы не блокировать поток WebView2.
  - На фронтенде `refreshActivity` стабилизирован через `useRef` и счётчик последовательности `activityReqSeqRef` (исключены перекрёстные перезапуски подписок, потеря `items.length` и наложение ответов), кнопка «Вся история» переведена на пагинацию по `+200` и композитный ключ `${l.sessionId}-${l.seq}`.
- **Перезагрузка модема и чистота журнала (`src-tauri/src/commands/modem.rs`, `src-tauri/src/worker.rs`):**
  - `modem_power_action("reset")` теперь распознаёт `COMMAND NOT SUPPORT` в ответе `AT^RESET` и автоматически выполняет резервный сброс `AT+CFUN=1,1`.
  - Фоновый `worker.rs` не дублирует пассивные `PNP`-строки `"Найден: В списке USB/COM хоста"` при смене топологии активного модема.
- **Живой поиск по Настройкам (`src/screens/SettingsScreen.tsx`, `src/components/AutomationSettingsCard.tsx`):**
  - Добавлена адаптивная панель поиска в верхней части экрана «Настройки» с мгновенной фильтрацией параметров и разделов (`1`–`9`) по ключевым словам, счётчиком найденных разделов и кнопкой сброса (без размонтирования асинхронных карточек обновлений и автоматизации).

## [2.0.5] — 2026-12-31 (Исправление ошибки компиляции Rust E0382 в state.rs и предупреждения unused_assignments в sms_ussd_sim.rs)
### Исправлено
- **`src-tauri/src/state.rs`:** устранена ошибка компиляции `error[E0382]: borrow of moved value: db` при инициализации `AppInnerState` — загрузка `ussd_log` из `db.list_ussd_history(100)` вынесена до перемещения `db` (`Arc<Database>`) в структуру состояния.
- **`src/core/serial_session/sms_ussd_sim.rs`:** убрано неиспользуемое присваивание `decoded_this = true` (успешная ветка сразу завершает итерацию через `continue`).

## [2.0.4] — 2026-12-31 (Исправления по логу v2.0.2: строгий фильтр портов Huawei, валидация IMEI/IMSI, защита USSD и таймера звонка, чистота журнала)
### Исправлено и улучшено
- **Строгая фильтрация COM-портов Huawei (`src/platform/windows/serial_pnp.rs`):**
  - В `Fallback 1` убрано слепое добавление всех обычных COM-портов хоста (`COM3–COM6` и др.) — теперь допускаются только USB-устройства с `VID 0x12D1`, не являющиеся `Application`/`Voice` или `Modem (RAS)`.
  - В `Fallback 2` (чтение `HKLM\HARDWARE\DEVICEMAP\SERIALCOMM`) исправлена ошибка дублирующегося условия (`if !is_voice && !is_ras { Some(...) } else { Some(...) }`), добавлен строгий фильтр имён Huawei (`HUAWEI`/`PCUI`/`EW_`/`MDM`) и исключение `Voice`/`RAS` в обеих ветках объединения — порты `COM20` (Voice) и `COM21` (RAS) больше не открываются как основной AT-канал.
- **Защита `IMEI` / `IMSI` от шума URC (`src/core/serial_session/parsers.rs`, `src/core/serial_session/mod.rs`):**
  - `extract_first_value` отфильтровывает строки URC и статусные ответы (`^...`, `+...`, `RING`, `NO CARRIER`, `BUSY`, `COMMAND NOT SUPPORT` и др.).
  - Добавлены строгие функции `is_valid_imei`, `parse_imei_response` (14–16 цифр) и `parse_imsi_response` (10–16 цифр). При отсутствии валидного IMEI (например, если в ответ попали `^BOOT:` или `^RSSI:`) `probe_snapshot` делает одну повторную попытку `AT+CGSN` после `drain_rx()`.
  - `worker.rs` и `commands/modem.rs` пропускают автовыгрузку SMS и `FastPoll` для записей с невалидным `IMEI`/`UNKNOWN_*` или пустым `IMSI` и пишут `DIAG: SMS_OFFLOAD_SKIP` в Единый журнал.
- **Защита от двойного USSD и гонки со сценарием (`src/App.tsx`, `src/screens/UssdScreen.tsx`):**
  - Добавлены `ussdSending` / `ussdSendingRef`: во время выполнения USSD-запроса поле ввода, кнопка «Отправить» и кнопки `▶` в пресетах блокируются, а повторные клики и запуск сценария поверх активного USSD отклоняются с понятным уведомлением и `DIAG`-записью.
- **Сброс залипшего таймера звонка и санация `AT+CHUP` (`src/App.tsx`, `src-tauri/src/commands/calls.rs`):**
  - Длительность разговора переведена на расчёт по реальным часам (`Date.now()` через `callStartedAtRef`) вместо слепого инкремента `setInterval`.
  - Статус звонка автоматически сбрасывается при отключении модема (`asrx://state-sync`) или двух подряд ответах `clcc=idle`.
  - Аномальная длительность (`> 14400 с`, например после сна ПК) обнуляется и на фронтенде, и на бэкенде с записью `DIAG: CALL_DUR_SAN`.
- **Чистота Единого журнала и сценариев без баланса (`src/core/scenario_runner.rs`, `src/App.tsx`, `src-tauri/src/worker.rs`, `src-tauri/src/commands/modem.rs`):**
  - Сценарии без шага проверки баланса теперь завершаются со статусом **`БЕЗ ПРОВЕРКИ`** и записью `INFO: Готово (шаг проверки баланса не задан)` вместо ложного `WARN: Готово (баланс не получен)` (зелёный тост в UI).
  - Фоновый `worker.rs` пишет строки `PNP` только для тех портов, чей статус реально изменился (кроме принудительного скана и смены топологии).
  - Паузы `> 120 000 мс` при сканировании/открытии порта помечаются тегом **`[после сна ПК]`** / **`[после сна/гибернации ПК]`**.

## [2.0.3] — 2026-12-31 (Максимальная история в SQLite v6, кнопки копирования во всплывающих окнах и SMS, колонки даты/времени, ремонт первичной выгрузки SMS из SIM/ME)
### Добавлено и исправлено
- **Максимальное сохранение истории в SQLite (миграция `v6`) (`src/core/db_migrations.rs`, `src/core/db.rs`, `src-tauri/src/state.rs`, `src-tauri/src/commands/sms_ussd.rs`, `src-tauri/src/commands/contacts_at.rs`, `src-tauri/src/lib.rs`, `src/App.tsx`):**
  - Добавлены постоянные таблицы `ussd_history` и `at_history`: все USSD-запросы/ответы и команды/ответы AT-терминала теперь сохраняются в `modem_data.db` постоянно (в UI при старте загружаются последние 100 USSD и 200 AT-строк; добавлены команды очистки `ussd_clear_history` и `at_clear_history`).
  - Лимит выборки `list_sms` увеличен с `200` до `1000` (включая входящие, отправленные, черновики и корзину). История звонков (`call_history`) и прогоны сценариев (`scenario_runs`) по-прежнему хранятся без удаления.
- **Кнопки быстрого копирования в буфер обмена (`src/utils/clipboard.ts`, `src-tauri/src/commands/settings_backup.rs`, `src/components/PopupOverlayApp.tsx`, `src/components/PopupStack.tsx`, `src/screens/SmsScreen.tsx`):**
  - Добавлена нативная IPC-команда `clipboard_copy_text` поверх Win32 `CF_UNICODETEXT` (`platform::copy_to_clipboard`) и фронтенд-обёртка `copyTextReliable` с резервным переходом на `navigator.clipboard` / `execCommand`.
  - В оверлейных и встроенных всплывающих окнах входящих звонков номер телефона стал кликабельным (копирует весь номер), добавлена кнопка **`Копир. 6 цифр: XXXXXX`** (`extractLastSixDigits`).
  - Во всплывающих окнах SMS и в строках таблицы SMS (`SmsScreen.tsx`) добавлены кнопки **`Копир. код: XXXX`** (при распознавании кода `extractOtpCode`) и **`Копир. текст`**.
- **Столбец «Дата / время» (`lastRunAt`) в пресетах USSD и шагах сценариев (`src-tauri/src/dto.rs`, `src-tauri/src/core_bridge/settings.rs`, `src-tauri/src/core_bridge/scenario_meta.rs`, `src-tauri/src/commands/scenarios_excel.rs`, `src/screens/UssdScreen.tsx`, `src/screens/ScenariosScreen.tsx`, `src/components/ScenarioStepToolbar.tsx`, `src/utils/scenarioHelpers.ts`):**
  - В таблице «Сохранённые USSD и пакетный запуск» добавлен столбец `Дата / время` (хранится в `settings.extra["ussdPresetLastRun"]` в формате `YYYY-MM-DD HH:MM:SS`); колонка `Время` в журнале USSD расширена до `142 px`.
  - В таблице «Шаги и задачи» экрана «Сценарии» добавлен переключаемый столбец `Дата / время` (включён по умолчанию, хранится в `ScenarioStepMeta.last_run_at` внутри `settings.extra["scenarioStepMeta"]`).
- **Исправление 4 ошибок первичной выгрузки SMS из SIM/ME при вставке модема (`src/core/serial_session/sms_ussd_sim.rs`, `src-tauri/src/core_bridge/scanner.rs`, `src-tauri/src/commands/modem.rs`, `src-tauri/src/commands/sms_ussd.rs`, `src-tauri/src/worker.rs`):**
  - Усилен `AT+CMGL=4` (`sync_sms_cmgl_detailed`): таймаут 8 с, проверка финального `OK`, отбраковка оборванных ответов и ошибок.
  - Реализован пропуск перемежающихся URC-строк (`^RSSI:`, `^MODE:`, `+CDSI:` и др.) при чтении hex-PDU после `+CMGL:`.
  - Разделены `raw_slots` и `undecoded_slots`: нераспознанные слоты больше никогда не удаляются из памяти SIM/ME.
  - Раздельное отслеживание `sm_ok` / `me_ok` и сверка счётчиков `CPMS`: сессия помечается в `auto_offloaded_sessions` только при `sm_ok && me_ok && error.is_none()`. При частичной ошибке или занятом порте `offload_retry_state` автоматически повторяет выгрузку до 5 раз с паузой 4 с.
- **Диагностика и Единый журнал (`src-tauri/src/diagnostics.rs`, `src-tauri/src/commands/modem.rs`, `src-tauri/src/commands/sms_ussd.rs`, `src-tauri/src/commands/settings_backup.rs`, `src-tauri/src/worker.rs`):**
  - Добавлены диагностические записи `SMS_OFFLOAD_DIAG`, `SMS_SYNC_DIAG`, `SMS_OFFLOAD_PARTIAL`, `DB_USSD_ERR`, `DB_AT_ERR`, `CLIPBOARD_ERR` и логи очистки истории.
  - Паспорт `build_full_session_report` дополнен полями `history_db(ussd=..., at=...)` и `offload_retries=...`.

## [2.0.2] — 2026-12-28 (Исправление чтения low_gpu_memory_mode до Single Instance в src-tauri/src/lib.rs)
### Исправлено
- **Сборка Tauri на Windows (`src-tauri/src/lib.rs`):**
  - Устранена ошибка компиляции `error[E0599]: no method named load_settings found for struct PortableStorage`.
  - Чтение флага `low_gpu_memory_mode` для `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS` переведено на безопасное read-only чтение JSON из `st_pre.settings_path()` без вызова `load_or_migrate_settings()` до захвата Single Instance Mutex (исключён риск побочной записи/миграции настроек вторым процессом).

## [2.0.1] — 2026-12-28 (Исправление обращения к полю own_number в ModemSnapshot для сборки сценариев)
### Исправлено
- **Сборка сценариев в ядре (`src/core/scenario_runner.rs`):**
  - Устранена ошибка компиляции `error[E0609]: no field sim_num on type &ModemSnapshot`: в структуре ядра `ModemSnapshot` (`src/core/events.rs`) поле собственного номера именуется `own_number` (тип `String`), в отличие от DTO-модели интерфейса `ModemItemDto.sim_num`.
  - Стартовая переменная `own_number` в `run_scenario_for_modem_tracked` теперь корректно читает `modem.own_number` с откатом на кэш SQLite по IMSI.

## [2.0.0] — 2026-12-28 (Многопроцессная оптимизация RAM: Working Set Trim для Rust и WebView2 при сворачивании в трей и панель задач, ключи экономии GPU)
### Добавлено и оптимизировано
- **Многопроцессный сброс неиспользуемой памяти (Working Set Trimming) (`src/platform/windows/metrics.rs`, `src-tauri/src/lib.rs`, `src-tauri/src/tray.rs`):**
  - Реализован рекурсивный поиск и сброс рабочего набора страниц памяти через `CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)` и Win32 API `SetProcessWorkingSetSize(h_proc, -1, -1)` не только для основного процесса `HuaweiE173Studio.exe`, но и для всех дочерних процессов WebView2 (`msedgewebview2.exe`: браузерный хост, GPU-процесс, процесс отрисовщика DOM, Network Service, Crashpad).
  - Сброс срабатывает:
    - При тихом сворачивании в системный трей по кнопке закрытия `[X]` или запуске с флагом `--minimized`.
    - При сворачивании окна в панель задач (`_` / `WindowEvent::Resized(is_minimized)`): запускается умный дебаунс 1500 мс (чтобы случайное быстрое сворачивание/разворачивание не вызывало холостого сброса кэша). Если окно восстанавливается быстрее 1.5 с, сброс автоматически отменяется через атомарный счётчик `minimize_trim_seq`.
  - Потребление оперативной памяти всей группой процессов снижается со 110–120 МБ до ~20–30 МБ в фоне.
- **Новые переключатели в Настройках (*Раздел 5. Только Windows*) (`src/core/storage_types.rs`, `src-tauri/src/dto.rs`, `src/types/models.ts`, `src/screens/SettingsScreen.tsx`):**
  - **`trim_memory_on_minimize`** (*Включено по умолчанию*): «Освобождать память при сворачивании (панель задач и трей)» — позволяет включить или отключить автоматический сброс Working Set.
  - **`low_gpu_memory_mode`** (*Выключено по умолчанию*): «Режим экономии GPU / Слабый ПК (без GPU-процесса)» — отключает отдельный GPU-процесс WebView2, экономя ещё ~50 МБ оперативной памяти ценой отрисовки интерфейса силами CPU.
- **Флаги запуска WebView2 Chromium (`src-tauri/src/lib.rs`):**
  - Добавлена автоматическая инициализация переменной среды `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS` до создания окна: `--disable-background-networking --disable-features=Translate,OptimizationHints,MediaRouter --renderer-process-limit=1` (и `--disable-gpu --disable-gpu-compositing` при включённом режиме экономии GPU или CLI-флагах `--low-gpu` / `--low-memory`).
- **Диагностика и Единый журнал (`src-tauri/src/diagnostics.rs`, `src-tauri/src/lib.rs`):**
  - В Единый журнал пишется диагностическое событие `DIAG: MEM_TRIM: сброшен рабочий набор RAM ({count} процессов: Rust + WebView2)` с замером миллисекунд.
  - Паспорт сессии `build_full_session_report` дополнен параметрами памяти: `memory_opts(trim_on_min={}, low_gpu={})`.

### Добавлено и исправлено
- **Надёжный парсер телефонных номеров (`src/core/scenario_parsers.rs`):**
  - Поддержка форматированных номеров с пробелами, дефисами и скобками (`+7 (989) 425-85-92`, `8-989-425-85-92`, `+7 989 425 85 92`, `8989...`, `989...`, `+7989...`), с нормализацией мобильных номеров РФ к стандарту E.164 (`+79XXXXXXXXX`).
  - Строгая фильтрация отсекает даты (`27.12.2026`, `2026-12-28`), время (`14:35:09`), денежные суммы (`1126,02 ₽`), USSD-команды (`*111*0887#`) и длинные IMSI/ICCID.
- **Распознавание USSD-запросов собственного номера и разделение с балансом (`src/core/scenario_parsers.rs`):**
  - Добавлены функции `is_own_number_ussd_code` (`*111*0887#`, `*110*10#`, `*205#`, `*201#`, `*103#`, `*100*0887#` и др.) и `reply_hints_sms_own_number`.
  - Устранена коллизия с балансом: `reply_hints_sms_balance` и `is_balance_ussd_code` теперь строго исключают USSD-запросы собственного номера, исключая ложную постановку заглушек баланса `ОЖИДАЕТ SMS` при запросах номера.
- **Предзаполнение и асинхронное получение номера в сценариях (`src/core/scenario_runner.rs`):**
  - Стартовая переменная `own_number` в `run_scenario_for_modem_tracked` теперь автоматически инициализируется из `modem.sim_num` или кэша IMSI в SQLite (`db.get_cached_own_number`), предотвращая прочерки `"—"` в отчётах и Excel при сценариях без явного шага запроса номера.
  - В шагах `DetectOwnNumber` и `UssdQuery` (при отправке сервисного кода номера) при ответе оператора с отложенной доставкой (*«Запрос отправлен, по факту регистрации Вы получите SMS»*) запускается ожидание и поллинг входящих SMS до 20 с (`poll_phone_number_from_new_sms`). При получении SMS номер извлекается, кэшируется в БД и выводится в статус шага.
  - Финальная синхронизация буфера SMS перед записью результата проверяет SMS на наличие номера, если номер до сих пор не был известен.
- **Ретроспективное дозаполнение номера в SQLite и автовыгрузке (`src/core/db.rs`, `src-tauri/src/core_bridge/scanner.rs`):**
  - Метод `db.set_cached_own_number` теперь автоматически обновляет все предыдущие записи `scenario_runs` для данного IMSI, в которых номер оставался пустым или `"—"`.
  - В автовыгрузке входящих SMS (`offload_sms_from_port`) при поступлении SMS с ключевыми словами оператора о номере телефона номер автоматически сохраняется в кэш и привязывается к прогонам.

## [1.9.8] — 2026-12-27 (3 переключаемые защитные надстройки для шага «Баланс» и анти-SMS логики USSD)
### Добавлено
- **3 опциональные настройки защиты шага «Баланс» (по умолчанию все Выкл — базовая работа без изменений):**
  - **`balance_cusd_reset_before`** (*Настройки → Раздел 3*): перед отправкой USSD-запроса баланса (в сценариях и одиночном `ussd_send`) посылает короткий сброс `AT+CUSD=2` для очистки зависших сессий/меню модема.
  - **`balance_ussd_retry_sec`** (*Настройки → Раздел 3*: `Выкл / 8 с / 12 с`): если оператор ответил переадресацией в SMS (*«Запрос принят, ожидайте SMS»*), проверяет приход SMS в течение заданной паузы и при отсутствии SMS делает 1 контрольный повтор USSD перед передачей в фоновую сверку `ОЖИДАЕТ SMS`.
  - **`balance_post_call_cooldown_sec`** (*Настройки → Раздел 3*: `Выкл / 5 с / 10 с`): при проверке баланса сразу после голосового шага `Звонок+WAV/DTMF` добирает недостающую паузу, чтобы биллинг успел закрыть разговор и отдал свежий баланс в USSD.
- **Прозрачная диагностика и проброс в Мультимодем:**
  - Сработавшие надстройки фиксируются в Едином журнале метками `USSD_RESET`, `USSD_RETRY` и `POST_CALL_COOLDOWN`, отражаются в строке старта сценария и в паспорте `build_full_session_report` (`balance_opts(...)`).
  - Добавлена обёртка `run_batch_and_export_with_opts`, чтобы настройки сценариев применялись и при пакетном запуске в `Мультимодеме`.

## [1.9.7] — 2026-12-27 (Плавный мгновенный старт без морганий, починка `--minimized` в трее, ремонт автозапуска и усиление правил Единого журнала)
### Добавлено и исправлено
- **Усиление регламента Единого журнала и самодиагностики (`AGENTS.md`):**
  - В `Definition of Done по Единому журналу` и п. 3.3 закреплено обязательное требование: при разработке каждой новой функции добавлять проверочные события `INFO`/`DIAG` без напоминаний, а при любой неясной проблеме или неполном отчёте сессии сразу дописывать диагностические метки в Единый журнал и `build_full_session_report`.
- **Лёгкий и плавный запуск без дёрганий (`src-tauri/tauri.conf.json`, `src-tauri/src/lib.rs`, `src-tauri/src/commands/settings_backup.rs`, `src-tauri/src/state.rs`, `src-tauri/src/commands/modem.rs`, `src/main.tsx`, `src/api/tauriBridge.ts`, `src/App.tsx`):**
  - Окно запускается скрытым (`"visible": false` в `tauri.conf.json`), а тема оформления (`localStorage['e173_theme']`) применяется синхронно до первого рендера в `src/main.tsx` (без нарушения строгой оффлайн CSP `'self'`).
  - Отложенный `win.maximize()` убран из `.setup()` и вызывается только после готовности UI в команде `window_mark_ready` (с резервным таймером 3200 мс `BOOT_SHOW_FALLBACK` на случай ошибки JS) — окно больше не моргает белым/тёмным прямоугольником и не перескакивает по экрану.
  - Вместо заглушки с фейковыми модемами (`UNKNOWN_COM4`) и SMS в Tauri при первом кадре используется нейтральный `createNeutralTauriSnapshot()` и компактная оболочка до завершения гидратации `appBootstrap()`.
  - Объединён стартовый подсчёт SMS + хэшей дедупликации в `AppState::new` (1 проход вместо 2), выделен общий `build_bootstrap_snapshot`, а лишний повторный `appBootstrap()` через 1100 мс пропускается, если `asrx://state-sync` уже пришёл; в `build_full_session_report` добавлено поле `ui_ready=...ms`.
- **Автозагрузка Windows и корректный старт `--minimized` в трей (`src-tauri/src/lib.rs`, `src-tauri/src/tray.rs`, `src-tauri/src/dto.rs`, `src-tauri/src/core_bridge/settings.rs`, `src-tauri/src/commands/settings_backup.rs`, `src-tauri/src/diagnostics.rs`, `src/screens/SettingsScreen.tsx`):**
  - При запуске с `--minimized` (из автозагрузки `HKCU\Run` или ярлыка) окно гарантированно не разворачивается преждевременно (`win.hide()` + `trim_process_working_set()` на старте), а сохранённое состояние `maximized` применяется уже при восстановлении из трея (`tray::show_main_window`).
  - В Настройки (`Раздел 7`) вынесены подробная диагностика статуса автозапуска (`autostartDetail`) и кнопка **`🔧 Исправить путь`** (`settings_repair_autostart`) при обнаружении устаревшего пути после переноса `.exe` (`autostartNeedsRepair`).

## [1.9.6] — 2026-12-27 (Отложенная сверка баланса по приходу SMS с дозаполнением Excel, настраиваемый тайм-аут и выравнивание «Сценариев»)
### Добавлено и исправлено
- **Хронологическая сверка баланса и дозаполнение Excel после прихода SMS (`src/core/balance_reconcile.rs`, `src/core/scenario_runner.rs`, `src/core/scenario_parsers.rs`, `src/core/db.rs`, `src/core/db_migrations.rs`, `src/core/excel.rs`):**
  - Исправлен баг ложного статуса `СОВПАЛ` при сбое/отложенной SMS для первого чекпоинта (`BEFORE`): единичное чтение баланса в конце сценария больше не копируется одновременно в `Баланс ДО` и `Баланс ПОСЛЕ` — при нехватке одного из значений прогон честно переводится в **`ОЖИДАЕТ SMS`** или **`НЕТ ДАННЫХ`**.
  - Добавлена миграция SQLite `v5` (`sms_messages.received_epoch_ms` и таблица `scenario_balance_pending` для сохранения незакрытых прогонов между сессиями), а также строгий скоринговый парсер `extract_balance_from_sms` (отсеивает OTP-коды без ключевых слов баланса).
  - В `balance_reconcile.rs` реализован хронологический добор ответных SMS (учёт `SCTS` с допуском `1с`, `received_epoch_ms` и `id > baseline_sms_id`), обновление `scenario_runs` и автоматический пересбор `UserData/Excel/scenario_results.xlsx` в фоне при получении `+CMTI`, регулярной выгрузке SMS или по таймеру воркера (`worker.rs`), с мгновенным пушем `scenarioRuns` на UI через `asrx://state-sync`.
- **Настраиваемый тайм-аут ожидания SMS-баланса (`src/core/storage_types.rs`, `src-tauri/src/dto.rs`, `src-tauri/src/core_bridge/settings.rs`, `src-tauri/src/diagnostics.rs`, `src/screens/SettingsScreen.tsx`):**
  - Добавлена опция **`Ожидание ответной SMS о балансе после сценария (сек)`** (`delayed_balance_sms_wait_sec`, по умолчанию **`120 с` = 2 мин**, диапазон `0–600 с`, быстрые кнопки `Выкл / 1м / 2м / 3м / 5м`). Значение `balance_sms_wait=...s` и `resolved_status()` добавлены в паспорт `build_full_session_report`.
- **Очистка несовместимых полей шагов и полировка UI «Сценариев» (`src/utils/scenarioHelpers.ts`, `src/components/ScenarioQuickPickers.tsx`, `src/screens/ScenariosScreen.tsx`, `src/App.tsx`, `src/index.css`):**
  - Реализованы `normalizeStepFieldsOnTypeChange` (очищает хвосты вроде `SQLite`/`SIM` или `DCS 15` при переключении типа шага) и `formatStepParamsSummary` для чистой колонки `ПАРАМЕТРЫ`.
  - Шапка сценария уплотнена в компактную 2-колоночную сетку (`.sc-meta-grid`), списки `USSD (N)…` и `Контакты (N)…` перенесены внутрь первой строки поля (`.inline-combo`), переключатели `DCS 15 / DCS 72` и `SQLite / SIM` встроены прямо в соответствующие поля редактора.
  - В таблице шагов кнопка `Отмена` выровнена в одну строку рядом с `Выполняется…` (`.step-status-inline`), `Конструктор колонок Excel` получил кнопку **`▴ Свернуть / ▾ Развернуть`** (запоминается локально, по умолчанию развёрнут) и лишился лишней колонки `Ок`, а статус `ОЖИДАЕТ SMS` подсвечивается бирюзовым (`pill-cyan`).

## [1.9.5] — 2026-12-27 (Кнопка «Отмена» во время голосового шага, живой ход одиночного звонка, блокировка несуществующих WAV и умный подбор для «0890»)
### Добавлено и исправлено
- **Остановка одиночного голосового шага и всего сценария (`src/screens/ScenariosScreen.tsx`, `src/App.tsx`, `src/core/voice_call_exec.rs`, `src/core/scenario_runner.rs`):**
  - При запуске шага кнопкой `▶` из таблицы теперь выставляется состояние выполнения (`topBarBusyId`), блокируется параллельный запуск конфликтующих шагов на `COM_MUTEX`, а кнопка действия строки превращается в **`■`** (плюс в шапке появляется **`■ Стоп`**, а в колонке `СТАТУС` рядом с `Выполняется…` — кнопка **`Отмена`**).
  - При удалении выполняемого шага (`×`) автоматически вызывается остановка `onStop()` (`scenario_stop`).
  - В `VoiceCallOutcome` добавлены поля `stopped_by_user` и `wav_errors`: остановка пользователем и ошибки воспроизведения `.wav` теперь честно помечают статус шага как `warn` / ошибку вместо ложного `Выполнено`.
- **Живой прогресс одиночного вызова (`src-tauri/src/commands/calls.rs`, `src/api/tauriBridge.ts`, `src/App.tsx`):**
  - В команду `call_run_voice_preset` добавлен `stepId`: во время одиночного звонка из таблицы на фронтенд потоково приходят события `asrx://scenario-progress` (`ATD...; · набор...`, `разг. MM:SS / MM:SS`, финал с `status = ok | warn | error`), отображаемые в колонках `КОМАНДА / ХОД` и `РЕЗУЛЬТАТ`.
  - Ошибки `ошибка WAV` и `ошибка VAD WAV` в Едином журнале повышены с `INFO` до `WARN`.
- **Проверка отсутствующих `.wav` до звонка и автоподстановка для `0890` (`src/utils/scenarioHelpers.ts`, `src/screens/ScenariosScreen.tsx`):**
  - Добавлен хелпер `findMissingWavFiles`: если в таймлайне `Звонок+WAV/DTMF` указаны файлы, которых нет в `UserData/Sounds/`, запуск шага/сценария блокируется с предупреждением, под строкой параметров выводится `⚠ Нет WAV: ...`, а отсутствующие чипы таймлайна подсвечиваются красным (`(нет файла)`).
  - Быстрые кнопки `Шаблоны 0890` теперь автоматически подставляют реальные записанные файлы из `UserData/Sounds/` вместо шаблонных `da.wav`/`mob.wav`.

## [1.9.4] — 2026-12-27 (Клик по строке с автосохранением, скрытие пустого редактора, личные шаблоны шагов `⊞` и мульти-секундный таймлайн WAV)
### Добавлено и улучшено
- **Выбор строки кликом, скрытие неактивного редактора и автосохранение (`src/screens/ScenariosScreen.tsx`):**
  - Кнопки `Ред.`, `Сохранить шаг` и `Отм.` удалены: клик по любой строке шага открывает/сворачивает её редактор (перетаскивание `⋮⋮` и клики по чекбоксам/кнопкам не сбивают выделение).
  - Когда ни один шаг не выбран, панель редактора скрыта и отображается компактная подсказка с кнопкой `+ Пустой шаг`.
  - Включено автосохранение (задержка 400 мс при вводе с клавиатуры + мгновенная фиксация на `onBlur`, смене типа шага, `Esc`/`Готово`, переключении строк/сценариев, быстром подборе и перед запуском `▶`) с индикатором **`✓ Автосохранено` / `Сохранение…`**.
  - Поля редактора получили постоянные подписи (`SCENARIO_STEP_LABELS`), а неиспользуемые поля (`—`) скрываются.
- **Закрепление отдельного шага в «★ Мои шаблоны» (`src-tauri/src/dto.rs`, `src-tauri/src/core_bridge/settings.rs`, `src-tauri/src/diagnostics.rs`, `src/types/models.ts`, `src/api/snapshot.ts`, `src/components/ScenarioStepToolbar.tsx`, `src/screens/ScenariosScreen.tsx`, `src/App.tsx`):**
  - Рядом с кнопкой `☆`/`★` добавлена кнопка **`⊞`** («Закрепить этот шаг в «★ Мои шаблоны» / убрать»).
  - Личные шаблоны сохраняются в `settings.json` (`customStepTemplates`) и отображаются в самом верху списка `+ Шаблон шага` под группой **`★ Мои шаблоны (N)`**; выбор клонирует шаг в конец сценария и сразу открывает его в редакторе.
  - Переключение личного шаблона фиксируется в Едином журнале (`INFO`/`WARN`), а счётчик `custom_templates=N` отражается в паспорте `build_full_session_report`.
- **Мульти-секундный таймлайн WAV без ограничений (`src/utils/scenarioHelpers.ts`, `src/components/WavRecorderPanel.tsx`, `src/screens/ScenariosScreen.tsx`):**
  - В `WavRecorderPanel` поле секунд принимает список значений через запятую или пробел (например **`20, 25, 30, 45`**) без ограничения количества; нажатие на WAV-файл добавляет и сортирует все заданные секунды хронологически.
  - В шаге `Звонок+WAV/DTMF` добавлена панель чипов **`Таймлайн звонка`** (`[ 20с · mob.wav × ]`, `[ После тишины · da.wav × ]`, `[ ↻ Если нет SMS (35с) × ]`) с удалением в 1 клик и предупреждением + кнопкой быстрого продления лимита звонка, если последняя фраза позже текущей длительности.

## [1.9.3] — 2026-12-27 (Кнопка «+ Пустой шаг», 17 шаблонов, свободная запись WAV и колонки «Команда / ход» + «Статус»)
### Добавлено и улучшено
- **Кнопка `+ Пустой шаг` и каталог из 17 шаблонов (`src/utils/scenarioTemplates.ts`, `src/components/ScenarioStepToolbar.tsx`, `src/screens/ScenariosScreen.tsx`):**
  - В верхний тулбар шагов добавлена заметная кнопка **`+ Пустой шаг`**, которая сразу добавляет пустой шаг в конец списка, открывает его в редакторе и переводит фокус на поле параметров.
  - Вместо двух кнопок шаблонов добавлен компактный выпадающий список `<select>` с тремя группами (*Баланс и проверки*, *Звонки / 0890 / IVR*, *SMS, контакты и сервис*) и 17 готовыми шаблонами.
- **Свободная запись WAV с микрофона ПК без лимита 5 с (`src/core/voice_service/wav_io.rs`, `src/core/voice_service/mod.rs`, `src-tauri/src/commands/calls.rs`, `src/components/WavRecorderPanel.tsx`, `src/screens/ScenariosScreen.tsx`, `src/screens/CallsScreen.tsx`):**
  - Реализованы `VoiceService::start_mic_recording` + `WavRecordSession` (поток `cpal::Stream` изолирован в отдельном worker-потоке с защитным лимитом 300 с) и IPC-команды `call_wav_record_start` / `call_wav_record_stop` с записью `INFO`/`ERR` в Единый журнал.
  - Внутрь шага `Звонок+WAV/DTMF` в `ScenariosScreen` встроен адаптивный `WavRecorderPanel`: запись **`● Записать` / `■ Стоп (MM:SS)`**, импорт `.wav`, обновление, прослушивание, удаление и выбор нескольких фраз с переключателем режима вставки (`по тишине (vad:)` / `по секунде`).
  - В `CallsScreen` кнопка `● Записать 5с` обновлена до свободной записи **`● Записать` / `■ Стоп (MM:SS)`**.
- **Живые колонки `КОМАНДА / ХОД` и `СТАТУС` по каждому шагу (`src/core/scenario_runner.rs`, `src/core/voice_call_exec.rs`, `src-tauri/src/core_bridge/scenario_meta.rs`, `src-tauri/src/commands/scenarios_excel.rs`, `src-tauri/src/dto.rs`, `src/types/models.ts`, `src/App.tsx`, `src/screens/ScenariosScreen.tsx`):**
  - В `scenario_runner.rs` добавлены `ScenarioStepUpdate`, `StepEventCallback`, `format_step_command` и `run_scenario_for_modem_tracked` (сигнатура `run_scenario_for_modem_with_opts` для замороженного Slint сохранена).
  - В таблице шагов добавлены колонки **`КОМАНДА / ХОД`** (отправленная команда, длительность шага и живой таймер разговора `ATD...; · разг. MM:SS / MM:SS`) и **`СТАТУС`** (`Выполнено` / `Не выполнено` / `Внимание` / `Выполняется…` / `Пропущено`). Добавлены стили `.pill-muted, .pill-slate` в `src/index.css`.
  - В `voice_call_exec.rs` добавлен точный источник ответа (`^CONN` vs `AT+CLCC (stat=0)`) и тики длительности разговора раз в ~2 с (в UI — каждые 2 с, в постоянный журнал — с троттлингом раз в 10 с).
  - Потоки выполнения шагов привязаны к `scenarioId` в `App.tsx` и сопоставляются с ID шагов UI через `filter_enabled_steps_with_ids`.
- **Полировка UI по скриншоту `v1.9.2` (`src/screens/ScenariosScreen.tsx`):**
  - Баннер статуса `НЕТ ДАННЫХ` / `не распознан` / `НЕ СОВПАЛ` переведён в янтарный цвет (`var(--amber-bright)`), кнопка `▶ Запустить` прижата к правому краю шапки.

## [1.9.2] — 2026-12-27 (Фикс парсинга `Баланс:35,43р`, лог нераспознанного баланса, подписи кнопок и очистка дублей)
### Исправлено и улучшено
- **Парсинг баланса без пробела после двоеточия (`src/core/scenario_parsers.rs`):**
  - Исправлен фильтр времени `is_time_part` в `extract_balance_value`: двоеточие считается частью времени только при наличии цифры с другой стороны (`14:35`, `09:05:12`), благодаря чему ответы вида `Баланс:35,43р` / `Баланс:8,84р` / `Баланс:-12,50р` больше не отбрасываются как время.
  - Обобщена проверка валюты `р` (принимается `р` перед любым небуквенным символом, включая `\n`).
  - Добавлен модульный тест `parses_label_colon_without_space_and_skips_times`.
- **Диагностика нераспознанного баланса (`src/core/scenario_runner.rs`):**
  - В шаге `DetectOwnNumber` (`Номер по USSD`) при включённом `parse_balance_too` и пустом результате `extract_balance_value` теперь отправляется явный `WARN` в Единый журнал с фрагментом сырого ответа (до 120 символов).
- **Чистые логи UI и очистки SIM (`src/main.tsx`, `src-tauri/src/commands/sms_ussd.rs`):**
  - В глобальном логгере кликов изменён приоритет подписи на `aria-label || innerText || title`, чтобы во вкладках сценариев писалось название сценария вместо подсказки про перетаскивание.
  - В `sms_clear_sim` уровень события `AT+CMGD=1,4 очистка SIM: удалено 0` снижен с `WARN` до `INFO` (`WARN` оставлен только при фактическом удалении `deleted > 0`).
- **Защита от двойного сохранения шагов (`src/screens/ScenariosScreen.tsx`, `src/App.tsx`):**
  - В `usePointerReorder` добавлена отмена предыдущих слушателей перетаскивания перед запуском нового жеста.
  - В `App.tsx` (`onSaveSteps`) добавлен пропуск записи при неизменном наборе шагов.

## [1.9.1] — 2026-12-27 (Регламент Единого журнала, расширенный паспорт диагностики и устранение немых ошибок)
### Добавлено и улучшено
- **Чек-лист наблюдаемости в `AGENTS.md`:**
  - В верхнюю часть `AGENTS.md` добавлен обязательный раздел **«Definition of Done по Единому журналу»** (обновлена стартовая фраза для новых чатов), запрещающий немые `.catch(() => {})` / `catch {}` и требующий отражать новые функции/настройки в Едином журнале и паспорте `build_full_session_report`.
  - В обязательный формат итогового отчёта добавлен 4-й пункт: **`(4) Диагностика / Единый журнал`**.
- **Стеки ошибок интерфейса и отказ от немых `.catch` (`src/components/ErrorBoundary.tsx`, `src/main.tsx`, `src/App.tsx`, `src/components/AboutUpdateCard.tsx`, `src/components/AutomationSettingsCard.tsx`, `src/components/DesktopForwardCard.tsx`):**
  - `ErrorBoundary` теперь передаёт в Единый журнал (`UI_CRASH`) усечённые `componentStack` и `stack`.
  - `window.error` и `unhandledrejection` дополнены координатами `filename:lineno:colno` и коротким `stack`.
  - Все немые `.catch(() => {})` / `catch {}` в `App.tsx` (с троттлингом по смене текста для `callPollState`), `AboutUpdateCard.tsx`, `AutomationSettingsCard.tsx` и `DesktopForwardCard.tsx` переведены на структурированные `WARN` в Едином журнале.
- **Расширенный паспорт отчёта `build_full_session_report` (`src-tauri/src/diagnostics.rs`):**
  - В раздел `SETTINGS` добавлены `vad(rms, wait, mute_mic)` и `top_bar_pins`.
  - Добавлена безопасная сводка `DesktopForward:` (без секретов, телефонов и личного `target` — только `target_set`, `mode`, `content`, `exe`, `title`, `tab`, `auto_send`, `delay`, режим/длина фильтра и `last`).
  - Добавлены разделы **`SOUNDS DIR (UserData/Sounds/)`** (имена и размеры файлов) и **`RECENT SCENARIO RUNS (LAST 8)`** (время, сценарий, модем, `balance_start -> balance_end`, `diff`, статус `СОВПАЛ` / `НЕТ ДАННЫХ` / `НЕ СОВПАЛ`).
- **Детализация логов пересылки SMS (`src-tauri/src/sms_forwarder.rs`):**
  - Добавлен маскированный `safe_target_for_log` (`tg:(set)` / `tg:(empty)` вместо личного `@username`/номера в журнале).
  - Добавлены `DIAG` для пропуска дублей, расширенный контекст (`target`, `content`, `auto_send`, `sms_id`, `{e:#}`) на пропуске/успехе/ошибке, а также `WARN`/`ERR` при неготовности очереди `FORWARD_TX`, отсутствии `sms_id` и ошибках `tx.send`.

## [1.9.0] — 2026-12-27 (Перетаскивание сценариев мышкой, быстрое переименование и подстановка из USSD/Контактов)
### Добавлено
- **Перемещение сценариев перетаскиванием (`src-tauri/src/commands/scenarios_excel.rs`, `src-tauri/src/lib.rs`, `src/api/tauriBridge.ts`, `src/components/ScenarioTabStrip.tsx`):**
  - Добавлена команда `scenario_move(from_index, to_index)` с сохранением порядка в `UserData/settings.json` и сохранением активного сценария по стабильному `id` (закрепления в верхнем баре и метаданные шагов не сбиваются).
  - Вкладки сценариев поддерживают перетаскивание мышкой и пальцем (Pointer Events, 2D-определение позиции для переноса строк на планшете и телефоне) с визуальной подсветкой места вставки.
  - Кнопка `Дублировать` по-прежнему добавляет копию в конец списка.
- **Быстрое переименование (`src/components/ScenarioTabStrip.tsx`, `src/screens/ScenariosScreen.tsx`):**
  - Добавлены кнопка `✎` рядом с `Дублировать` и двойной клик по любой вкладке сценария — сразу переводят фокус и выделяют текст в поле `Название сценария`.
- **Подстановка команд из `USSD` и номеров из `Контактов` (`src/components/ScenarioQuickPickers.tsx`, `src/screens/ScenariosScreen.tsx`, `src/App.tsx`):**
  - В редакторе шага добавлены компактные выпадающие списки `<select>`: для `Номер USSD` / `Произв. USSD` / `Баланс` — выбор из сохранённых USSD-пресетов (подставляет код, `DCS` и название в пустую заметку; для `Баланс` сохраняет/ставит ожидание SMS `20 с`); для `Звонок+WAV/DTMF` / `Отпр. SMS` / `Контакт` — выбор из сохранённых Контактов (подставляет номер, а для `Контакт` также имя и хранилище).

## [1.8.9] — 2026-12-27 (Секунды в SMS, умное ожидание баланса по SMS 20 с, полный лог сценариев и честный статус «НЕТ ДАННЫХ»)
### Добавлено и исправлено
- **Секунды в метке времени SMS (`src/core/pdu.rs`):**
  - В парсинге PDU `SCTS` сохраняются секунды (`&ts_raw[10..12]`): формат `YYYY-MM-DD HH:MM:SS` вместо `YYYY-MM-DD HH:MM`. Миграция БД и пересчёт `pdu_hash` не требуются.
- **Умное ожидание баланса по SMS (`src/core/scenario_runner.rs`, `src/screens/ScenariosScreen.tsx`, `src/components/ScenarioStepToolbar.tsx`, `src/utils/scenarioHelpers.ts`):**
  - В шаблоне `+ Шаблон: Баланс → Звонок → Баланс` для обоих шагов `Баланс` по умолчанию подставляется редактируемое ожидание SMS **`20 с`** (`param2: '20'`).
  - Если ответ на `*100#` не содержит сумму и упоминает SMS/СМС (как у МТС), `CheckBalance` автоматически ждёт новую SMS до `20 с` (либо заданного `wait_sms_timeout_sec`; `0` — отключить ожидание).
  - Реализован `poll_balance_from_new_sms`: перед отправкой USSD фиксируются `baseline_id` и `baseline_hashes` из SQLite `inbox`; опрос идёт каждые `1.5 с` с сохранением новых SMS в БД, проверкой по `baseline_id`/`pdu_hash` (устойчиво к расхождению часов оператора и ПК) и мгновенным выходом при получении баланса с выводом точного времени `SCTS` и секунд ожидания.
- **Честная оценка баланса и фикс `Номер USSD` (`src/core/scenario_runner.rs`, `src-tauri/src/core_bridge/mod.rs`):**
  - Если ни один шаг не получил баланс (`balance_start == None`), итог больше не помечается ложным `СОВПАЛ` при `0.00 ₽ → 0.00 ₽`: выводится статус **`НЕТ ДАННЫХ`** (`Готово (баланс не получен)`).
  - В `DetectOwnNumber` (`Номер USSD`) при `parse_balance_too = true` повторный запрос USSD больше не глушится кэшем IMSI.
- **Полная диагностика сценариев и звонков в Едином журнале (`src/core/scenario_runner.rs`, `src/core/voice_call_exec.rs`, `src-tauri/src/commands/scenarios_excel.rs`, `src-tauri/src/commands/modem.rs`):**
  - Все шаги (`USSD -> ответ`, старт ожидания SMS, `OK`/`ERR` каждого шага, пропуск по порогу, ответ на звонок и секунды дозвона, `mute_mic`, периодический `VAD`, отказ по SMS, `пик RMS`) теперь передаются через `on_progress` / `on_status` в `g.activity.record` с уровнями `INFO` / `DIAG` / `WARN` / `ERR` — всё видно в «Копир. сессию».
- **Синхронизация счётчика SMS (`src-tauri/src/worker.rs`):**
  - После периодической автовыгрузки и `URC +CMTI` обновляются `g.sms_counters.db_total` и `g.sms_counters.tombstones_count`, чтобы в отчёте всегда совпадали `SQLite: SMS=...` и `SMS_COUNTERS: DB=...`.

## [1.8.8] — 2026-12-27 (Автосохранение настроек без кнопок «Сохранить»)
### Изменено
- **Мгновенное и отложенное автосохранение настроек (`src/App.tsx`, `src/screens/SettingsScreen.tsx`, `src/components/AutomationSettingsCard.tsx`, `src/components/DesktopForwardCard.tsx`, `src/components/ScenarioVadBar.tsx`):**
  - Удалены ручные кнопки сохранения настроек (`Сохранить все настройки`, `Применить и сохранить`, `Ок` / `Сохранить` для таймаута попапа и периода бэкапа, `Сохранить правила`, `Сохранить расписание`, `Сохранить` в автопересылке без бота и `Сохранить VAD`).
  - Переключатели, чекбоксы, сегментные кнопки, выпадающие списки и быстрые пресеты сохраняются сразу при изменении; текстовые, числовые поля и ползунки — автоматически через 350–400 мс после ввода (и немедленно по потере фокуса). Уведомления выводятся только при ошибке.
  - В шапках соответствующих карточек добавлена метка `Автосохранение`.
  - Для одноразовых полей секретов сохранены явные кнопки отправки, чтобы не записывать неполный ввод: `Сохранить PIN`, `Применить` / `Перешифровать все` (мастер-пароль) и компактная кнопка `Сохранить токен` (Telegram Bot Token).

## [1.8.7] — 2026-12-27 (Надёжность сценариев: баланс, контроль ответа, VAD-настройки, авто-mute микрофона, фильтр отказов SMS и формат WAV)
### Добавлено и улучшено
- **Баланс и контроль звонков (`src/core/scenario_parsers.rs`, `src/core/scenario_runner.rs`):**
  - `extract_balance_value` теперь пропускает даты (`DD.MM.YY`), время (`HH:MM`) и номера телефонов, отдавая приоритет числам рядом с `₽`/`руб`/`р.` или словами `баланс`/`остаток`/`balance`.
  - Если шаг `Баланс` не смог распарсить сумму, он завершается ошибкой с сырым ответом в журнале, а итог прогона не помечается как `СОВПАЛ` (`Готово (баланс не распознан)`).
  - Непринятые звонки (таймаут ожидания ответа 25 с / отбой / занято) завершают шаг с ошибкой (`ERR`), не запуская аудиомост в гудки.
- **Укреплённый VAD, авто-mute микрофона и фильтр SMS (`src/core/audio_bridge.rs`, `src/core/voice_service/mod.rs`, `src/core/voice_call_exec.rs`):**
  - Добавлены настраиваемые параметры `vad_rms_threshold` (80–5000, по умолчанию `380`), `vad_max_wait_sec` (5–300, по умолчанию `45`) и `mute_mic_in_scenario` (по умолчанию `true`) с безопасным автовосстановлением микрофона ПК (`MicMuteGuard`).
  - В синтаксис таймлайна добавлен необязательный лимит ожидания: `vad:1500:60:файл.wav`.
  - При проверке подтверждающей SMS добавлен фильтр фраз-отказов (`не удал`, `огранич`, `ошибк`, `отказ`, `не выполн`, `недостат`, `недоступ`, `заблок` и др.) с записью `DIAG` в Единый журнал.
  - В Единый журнал пишутся текущий/пиковый RMS во время ожидания VAD (каждые ~5 с) и итог `пик RMS за звонок = ... (порог ...)`.
  - `load_and_resample_wav` поддерживает 8/16/24/32-bit Int и 32-bit Float WAV и возвращает явную ошибку для неподдерживаемых или пустых файлов (вместо тихих 0 байт).
- **Интерфейс «Сценарии и Excel» (`src/components/ScenarioVadBar.tsx`, `src/components/ScenarioStepToolbar.tsx`, `src/screens/ScenariosScreen.tsx`, `src/App.tsx`):**
  - Добавлена компактная панель настроек VAD и микрофона под редактором шага `Звонок+WAV/DTMF` (с сохранением в `UserData/settings.json`).
  - Шаблон `+ Шаблон: Баланс → Звонок → Баланс` обновлён до 5 шагов с обеими паузами (`2 с` и `3 с`); добавлена кнопка `+ Шаблон: 0890 Разблок`.
  - Если в `UserData/Sounds/` нет WAV-файлов, показывается понятная подсказка про `mob.wav` / `da.wav` (PCM 16-bit WAV).

## [1.8.6] — 2026-12-27 (Фикс сборки Rust CI `CI-014`)
### Исправлено
- **Ошибки `E0308` в `src-tauri/src/core_bridge/scenario_meta.rs` (`CI-014`):**
  - Параметры `extra` всех хелперов метаданных шагов изменены с `&serde_json::Map<String, Value>` / `&mut serde_json::Map<String, Value>` на `&HashMap<String, Value>` / `&mut HashMap<String, Value>` в соответствии с `AppSettings::extra`.
- **Ошибка `E0428` в `src-tauri/src/dto.rs` (`CI-014`):**
  - Удалено дублирующееся объявление `fn default_true() -> bool` (оставлено одно существующее).

## [1.8.5] — 2026-12-27 (Фикс сборки Rust CI `CI-013`)
### Исправлено
- **Ошибка компиляции `E0308` в `src-tauri/src/sms_forwarder.rs:196` (`CI-013`):**
  - В `db_from_app` изменён тип возвращаемого значения с `Option<Database>` на `Option<Arc<Database>>` (импортирован `std::sync::Arc`), чтобы соответствовать `g.db.clone()`.
- **Превентивная правка времени жизни в `src-tauri/src/core_bridge/scenario_meta.rs`:**
  - Значение `p_idx.to_string()` вынесено в локальную переменную `fallback_id` перед `unwrap_or`.

## [1.8.4] — 2026-12-27 (Полное объединение «Пресетов задач» в единый раздел «Сценарии и Excel»)
### Добавлено и улучшено
- **Единый движок и шаг `Контакт` (`src/core/scenarios.rs`, `src/core/scenario_parsers.rs`, `src/core/scenario_runner.rs`, `src-tauri/src/core_bridge/mod.rs`):**
  - В `ScenarioStep` добавлен вариант `AddContact { name, number, storage }` (SQLite и опционально запись на SIM через `AT+CPBW`).
  - Добавлен модуль `src-tauri/src/core_bridge/scenario_meta.rs`: сохранение стабильных `id`, флага `enabled` и текстовой заметки `note` для каждого шага в `settings.extra.scenarioStepMeta` без ломки совместимости `settings.json` и замороженных Slint-файлов. При полном запуске сценария выключенные шаги автоматически пропускаются.
  - Одноразовая миграция `migrate_legacy_task_presets` при старте переносит все сохранённые профили `extra.taskPresets` в обычные сценарии (`Пресет: Звонки`, `Пресет: USSD` и др.), сохраняя `delaySec` как шаг паузы, чекбоксы и заметки (аналогичная миграция из `localStorage` добавлена для браузерного предпросмотра).
- **Все возможности таблиц прямо внутри «Сценариев» (`src/screens/ScenariosScreen.tsx`, `src/components/ScenarioStepToolbar.tsx`, `src/utils/scenarioHelpers.ts`):**
  - Добавлены 8-й тип шага **`Контакт`** (кнопки `SQLite` / `SIM`), чекбоксы включения/выключения шагов (и кнопка `✓ Все / Снять все`), колонка `Заметка`, поле поиска, скрытие/показ колонок (`Колонки`), импорт/экспорт **CSV** (включая старый формат пресетов).
  - На каждой строке шага добавлены кнопка одиночного запуска **`▶`** (через общий `executeScenarioStep` в `src/App.tsx` с выводом статуса/результата в строке) и кнопка **`★`** закрепления шага в верхнем баре; в шапке сценария добавлена кнопка **`☆ В бар` / `★ В баре`**.
- **Верхний бар и упрощение навигации (`src/components/AppShell.tsx`, `src/screens/SettingsScreen.tsx`, `src/screens/ConstructorScreen.tsx`, `src/App.tsx`):**
  - В верхнем баре (`⚙ Пресеты`) и в `Настройках` отображаются **и сценарии целиком (`СЦ`), и отдельные шаги (`ШАГ`)**.
  - Удалены дублирующий экран `src/screens/TaskPresetsScreen.tsx` и пункт меню «Пресеты задач»; сохранённые ссылки/мини-окна `tasks` автоматически перенаправляются на «Сценарии и Excel».

## [1.8.3] — 2026-12-27 (Настраиваемый верхний бар быстрых пресетов и сценариев)
### Добавлено
- **Верхний бар быстрых пресетов (`src/components/AppShell.tsx`, `src/index.css`, `src/App.tsx`):**
  - Под верхней шапкой добавлена компактная полоса `.app-quickbar` для запуска частых «Пресетов задач» (`Звонки`, `USSD`, `SMS`, `Контакты`) и «Сценариев» в 1 клик без перехода в другие разделы.
  - По аналогии с нижним статус-баром добавлен поповер настройки `⚙ Пресеты` прямо в верхнем баре с чекбоксами закрепления и индикацией выполняемого элемента.
- **Настройка и хранение в `UserData/settings.json` (`src/core/storage_types.rs`, `src-tauri/src/dto.rs`, `src-tauri/src/core_bridge/settings.rs`, `src/types/models.ts`, `src/api/snapshot.ts`, `src/screens/SettingsScreen.tsx`):**
  - Добавлено поле `top_bar_preset_ids` (`topBarPresetIds` в TS DTO) с автоматической синхронизацией через `settings_save`.
  - В разделе 4 экрана «Настройки» добавлен блок «Быстрые пресеты в верхнем баре» сразу под настройкой кнопок нижнего статус-бара.
  - В `src/App.tsx` логика выполнения пресета задачи вынесена в общий `executeTaskPresetRow` для переиспользования в `TaskPresetsScreen` и верхнем баре; сценарии перед запуском автоматически переключаются на нужный индекс.

## [1.8.2] — 2026-12-27 (Автопересылка SMS без бота: Буфер обмена, Telegram Desktop `tg://` и закреплённые вкладки Firefox WhatsApp/MAX)
### Добавлено
- **Постоянная дедупликация `sms_forward_log` в SQLite (`src/core/db_migrations.rs`, `src/core/db.rs`):**
  - Миграция БД `v3 → v4`: таблица `sms_forward_log (sms_id, channel, target, status, sent_at)` с композитным `PRIMARY KEY (sms_id, channel)`. Старые и уже обработанные SMS не отправляются повторно после перезапуска ПК или ресинка SIM.
- **Форматтер и фильтр отправителей (`src/core/sms_format.rs`):**
  - Шаблон сообщения (по умолчанию `[{modem}] {sender}: {text}`, переменные `{modem}`, `{sender}`, `{text}`, `{time}`), выбор содержимого (**«Весь текст SMS» по умолчанию** или **«Только код (4–8 цифр)»** с откатом на полный текст при отсутствии кода) и белый/чёрный список отправителей.
- **Win32-доставка с проверками безопасности (`src/platform/windows/desktop_forward.rs`, `src/platform/mod.rs`):**
  - Режимы: `clipboard_only`, `telegram_deeplink` (`ShellExecuteW` `tg://resolve?domain=...` / `phone=...`) и `window_match` (поиск окна по `.exe` / заголовку и опциональное переключение закреплённой вкладки Firefox `Ctrl+1..8`).
  - Проверка блокировки экрана (`OpenInputDesktop`), обязательная проверка совпадения активного окна (`GetForegroundWindow()`) перед `Ctrl+V` и `Enter`, вставка строго по virtual key (`VK_CONTROL` + `0x56`) для корректной работы на RU и EN раскладке, резервное копирование и восстановление буфера обмена.
- **Асинхронная FIFO-очередь и IPC (`src-tauri/src/sms_forwarder.rs`, `src-tauri/src/commands/automation.rs`, `src-tauri/src/worker.rs`, `src-tauri/src/lib.rs`, `src-tauri/src/core_bridge/scanner.rs`):**
  - Очередь `tokio::sync::mpsc` с интервалом `1000 мс`, логированием всех событий и ошибок (`SMS_FORWARD_ERR`) с `duration_ms` в Единый журнал. Триггер срабатывает после записи новых SMS в SQLite (и на автовыгрузке, и на `+CMTI`).
  - Добавлены команды `sms_forward_get_config`, `sms_forward_save_config`, `sms_forward_test`; настройки сохраняются в `UserData/settings.json` (`extra.desktopSmsForward`).
- **UI-карточка (`src/components/DesktopForwardCard.tsx`, `src/components/AutomationSettingsCard.tsx`):**
  - Адаптивная секция `8б. Автопересылка без бота (Буфер / Telegram Desktop / Firefox)` на базе `.prop-table` с быстрыми пресетами **`Telegram.exe`**, **`WhatsApp · Firefox`** (вкладка 1), **`MAX · Firefox`** (вкладка 2), `autoSend` (выкл. по умолчанию), задержкой `600 мс`, кнопкой «Тест отправки» и строкой последнего статуса.

## [1.8.1] — 2026-12-27 (Фикс сборки Rust CI `CI-012`)
### Исправлено
- **Ошибка компиляции `E0283` в `src-tauri/src/commands/calls.rs:760` (`CI-012`):**
  - В `call_run_voice_preset` добавлена явная аннотация типа возвращаемого значения замыкания `spawn_blocking` (`-> Result<ApiResult<String>, String>`) и `.into()` заменён на `.to_string()`.

## [1.8.0] — 2026-12-27 (Лимит звонка 1800 с, честный стартовый баланс, прерываемые паузы 600 с / SMS 60 с и шаблон цепочки)
### Добавлено и улучшено
- **Лимит длительности голосового вызова поднят до 1800 с (30 мин):**
  - Обновлены `MAX_VOICE_CALL_SEC` (`src/core/voice_call_exec.rs`), ограничение таймстемпов в `parse_single_branch` (`src/core/scenario_parsers.rs`), `clamp(1, 1800)` в `src-tauri/src/core_bridge/mod.rs`, `src/api/tauriBridge.ts`, `src/App.tsx` и подсказки в `ScenariosScreen.tsx` / `TaskPresetsScreen.tsx`.
- **Честный стартовый баланс и прерываемые задержки (`src/core/scenario_runner.rs`):**
  - Добавлен флаг `balance_start_from_step`: первый явный шаг `CheckBalance` (или `DetectOwnNumber` с `parse_balance_too`) гарантированно перезаписывает кэшированный `modem.balance` в `balance_start`, сохраняя точный расчёт дельты баланса до/после звонка.
  - Введён помощник `sleep_interruptible` (проверка `stop_flag` каждые 500 мс); лимит шага `Pause` увеличен с `30` до `600 с`, ожидание SMS в `CheckBalance` — с `10` до `60 с`.
- **Шаблон цепочки в 1 клик (`src/screens/ScenariosScreen.tsx`):**
  - В заголовке шагов сценария добавлена кнопка `+ Шаблон: Баланс → Пауза → Звонок → Баланс`, добавляющая готовую связку `*100#` → `2 с` → `0890` (`180 с`) → `*100#`.

## [1.7.9] — 2026-12-27 (Мульти-WAV таймлайн, VAD-триггер тишины бота, лимит 120 с, контроль отбоя и автоповтор ветки 2 по SMS)
### Добавлено и улучшено
- **Мульти-таймлайн `сек:файл.wav` и лимит 120 с с контролем отбоя (`src/core/voice_call_exec.rs`, `src/core/scenario_parsers.rs`, `src/core/scenario_runner.rs`, `src-tauri/src/core_bridge/mod.rs`):**
  - В «Сценариях» восстановлен и расширен формат нескольких действий в одном шаге звонка (`12:mob.wav,28:da.wav`, `3:1,12:mob.wav`); лимит разговора поднят с 60 до `120` секунд.
  - Во время разговора добавлен контроль раннего отбоя собеседником (`^CEND:` / `NO CARRIER` каждые 250 мс и резервный опрос `AT+CLCC` раз в ~2 с) с мгновенной остановкой аудиомоста.
- **Детектор паузы/тишины бота (VAD) (`src/core/audio_bridge.rs`, `src/core/voice_service/mod.rs`, `src/core/scenarios.rs`):**
  - В `AudioBridgeState` добавлены lock-free метрики уровня входящего PCM (`rx_rms`, `rx_speech_active`, `last_rx_voice_ms`), позволяющие отправлять следующую WAV-фразу после того, как бот договорил и замолчал (`vad:da.wav`, `vad:mob.wav,vad:da.wav` или `vad:1500:da.wav`). Пока звучит собственная фраза, VAD удерживается выключенным против эха.
- **Автоповтор по ветке 2 при отсутствии подтверждающей SMS (`src/core/voice_call_exec.rs`, `src/core/scenarios.rs`):**
  - Новый маркер `FallbackIfNoSms` (`|| sms:35 | vad:mob.wav,vad:da.wav` или короткий `|| vad:mob.wav,vad:da.wav`) после ветки 1 ожидает новую входящую SMS о снятии блокировки; если SMS не пришла — автоматически запускает ветку 2 с полной записью каждого шага в Единый журнал.
- **Поддержка WAV/VAD/автоповтора в «Пресетах задач» (`src-tauri/src/commands/calls.rs`, `src-tauri/src/lib.rs`, `src/api/tauriBridge.ts`, `src/screens/TaskPresetsScreen.tsx`, `src/screens/ScenariosScreen.tsx`, `src/App.tsx`):**
  - Добавлена backend-команда `call_run_voice_preset` на том же общем исполнителе `execute_voice_call` (вместо старого браузерного `setTimeout(30s)`).
  - В обеих вкладках («Сценарии» и «Пресеты задач → Звонки») добавлены кнопки быстрых шаблонов `0890` (`1 шаг (по тишине)`, `2 шага (по тишине)`, `Авто: ветка 1 → SMS → ветка 2`) и кликабельные чипы записанных WAV-файлов из `UserData/Sounds/`.

## [1.7.8] — 2026-12-27 (Фикс сборки Rust CI `CI-011`)
### Исправлено
- **Ошибка компиляции `E0382` в `src-tauri/src/commands/modem.rs` (`CI-011`):**
  - В `modem_unlock_sim` удалён дублирующий вызов `rescan_flag.store(true, Ordering::SeqCst);` после `spawn_blocking`, куда `Arc` `rescan_flag` уже перемещался и выставлялся в `true` перед `Ok(...)`.

## [1.7.7] — 2026-12-27 (Диск-очередь OUTBOX, ответ на входящий вызов ATA / пропущенные звонки и диалог PIN/PUK)
### Добавлено и улучшено
- **Персистентность очереди `OUTBOX` на диск (`UserData/outbox_queue.json`, `src-tauri/src/automation_outbox.rs`, `src-tauri/src/worker.rs`):**
  - Очередь недоставленных сообщений Telegram и Webhook сохраняется в файл `UserData/outbox_queue.json` атомарно (`.tmp` → переименование) и восстанавливается при перезапуске приложения.
  - Сообщения не теряются при отключении интернета, перезагрузке Windows или аварийном завершении процесса; после очистки очереди файл удаляется с диска.
- **Ответ на входящий голосовой вызов (`ATA`) и автоматический учёт входящих/пропущенных (`src-tauri/src/commands/calls.rs`, `src-tauri/src/worker.rs`, `src-tauri/src/state.rs`, `src/screens/CallsScreen.tsx`, `src/App.tsx`, `src/api/tauriBridge.ts`):**
  - Реализован ответ на вызов командой `ATA` (`call_answer`) с включением голосового аудиоканала (`AT^DDSETEX=2`, `AT+CLVL=5`) и поднятием PCM аудиомоста 8 кГц.
  - Входящие вызовы сохраняются в историю SQLite с типом `Входящий`, а неотвеченные вызовы (при сбросе через UI, отбое абонентом `^CEND:` или таймауте 45 с) автоматически регистрируются в SQLite как `Пропущенный`.
  - В экране «Звонки» добавлен анимированный баннер входящего звонка с кнопками «📞 Ответить (ATA)» и «✕ Отклонить (CHUP)»; ответ на звонок также доступен в один клик из системного всплывающего уведомления (`PopupStack`).
- **Интерактивный диалог разблокировки SIM PIN / PUK (`src-tauri/src/commands/modem.rs`, `src/components/SimPinPukModal.tsx`, `src/screens/ModemScreen.tsx`, `src/api/tauriBridge.ts`):**
  - Реализована разблокировка SIM-карты через `AT+CPIN="<pin>"` или `AT+CPIN="<puk>","<new_pin>"` с трансляцией ошибок `+CME ERROR: 16/17/18` и автоматическим переопросом `AT+CPIN?` и статуса регистрации.
  - Все PIN и PUK коды строго маскируются (`AT+CPIN=***`) в Едином журнале событий и логах.
  - На экране «Модем и сеть» добавлен заметный янтарный баннер при блокировке SIM и кнопки быстрого вызова модального окна `🔑 PIN / PUK`.
  - Модальное окно `SimPinPukModal` выполнено по стандартам мобильной адаптивности Argus Studio и корректно работает на экранах от 360 px.

## [1.7.6] — 2026-12-27 (Режим SMS-шлюза Telegram без участия пользователя и предпросмотр ПК / Планшет / Телефон)
### Добавлено и улучшено
- **Автономный SMS-шлюз Telegram (`src-tauri/src/automation_outbox.rs`, `src-tauri/src/core_bridge/scanner.rs`, `src-tauri/src/commands/automation.rs`, `src-tauri/src/worker.rs`, `src/components/AutomationSettingsCard.tsx`):**
  - Добавлен выбор режима отправки SMS: `Только новые с момента подключения` (по умолчанию) или `Все непрочитанные на SIM / модеме` (`smsForwardMode`), с защитой от дублей в рамках сессии (`forwarded_sms_hashes`).
  - Исправлена отправка пакетных SMS: теперь пересылаются **все** новые/подходящие сообщения последовательно (с интервалом 160 мс), а не только одно последнее; в сообщение Telegram добавляется источник (`[Имя модема · COMx · номер/оператор]`).
  - Фоновый опрос URC (`+CMTI`, `+CLIP`, `+CUSD`) расширен на **все онлайн-модемы** (`poll_online_modems_urcs`), а не только активный модем.
  - Добавлена очередь повтора (`OUTBOX`, автоповтор каждые 15 с с отложенным доотправлением после появления интернета) и опциональный автоматический откат на локальный `SOCKS5h` (`127.0.0.1:10808` / `10809`) с маскировкой токена `token=***`.
  - Добавлена кнопка **`Найти Chat ID`** (`automation_detect_telegram_chat_id` через Telegram `getUpdates`).
- **Переключатель режимов экрана в статус-баре (`src/components/AppShell.tsx`, `src/index.css`):**
  - Добавлены кнопки **`ПК` | `Планшет` | `Телефон`** прямо в нижнем статус-баре для мгновенного тестирования полноэкранного, планшетного (`820 px`) и мобильного (`390 px`) макетов; `@media`-брейкпоинты `<1180px` и `<768px` переведены на `@container appstage`.
- **Усиленная самодиагностика и правило Единого журнала (`AGENTS.md`, `src-tauri/src/com_guard.rs`, `automation_outbox.rs`, `diagnostics.rs`, `worker.rs`, `commands/debug_webdav.rs`):**
  - В `AGENTS.md` (п. 3.3) закреплено обязательное правило фиксировать любую неясность, причину ветки (`reason`), владельца блокировки и тайминги строго в Едином журнале событий с маскировкой секретов.
  - В полный отчёт сессии (`Копир. сессию`) добавлен блок **`LOCKS, WORKER, VOICE & AUTOMATION OUTBOX`** (активные блокировки `com_mutex` / `port_locks`, режим воркера/аудиомоста, настройки автоматизации и статистика очереди `OUTBOX`: `pending/sent/retries/dropped`, последняя ошибка без секретов).
  - Добавлена автоматическая запись в Единый журнал всех ожиданий блокировки `>250 мс` и таймаутов (`COM_GUARD`), а отметка **`F8`** дополнительно фиксирует снимок активных модемов, блокировок портов и размера `OUTBOX`.
### Исправлено
- **Защита занятого порта при сканировании (`COM-002`, `src-tauri/src/com_guard.rs`, `src-tauri/src/core_bridge/scanner.rs`, `mod.rs`, `worker.rs`, `commands/*.rs`):** по анализу реального лога `v1.7.5` (`01:41:41 → 01:42:38`) устранена коллизия между `scenario_run` (державшим `port_locks`) и фоновым сканом `worker.rs`: сканер проверяет `PortLockRegistry` и переносит занятый порт в `busy_ports` (`Занят операцией`) с сохранением модема в `g.modems` вместо сброса в `0 модемов` и 60-секундного сна `NoSim`; все COM-команды унифицированы на порядок `com_mutex → port_locks`.
- **Полная адаптация всех экранов под маленькие экраны (`360–390 px`), планшет (`820 px`) и узкие окна Конструктора (`src/index.css`, `AppShell.tsx`, `App.tsx`, `ConstructorScreen.tsx` и все экраны/карточки):**
  - Введена контейнерная область `workarea` (`.main-content`) и единый механизм `.resp-table` + `data-label` (автоматическая трансформация многоколоночных таблиц в вертикальные карточки при `workarea ≤ 640 px` и `miniwin ≤ 700 px`) для **всех** экранов (`Мультимодем`, `Модем и сеть`, `SMS`, `USSD`, `Звонки и WAV`, `Контакты`, `Сценарии и Excel`, `Пресеты задач`, `Отладка`, `Настройки`, `Обновление/Лицензии`, `Бэкапы`).
  - Исправлен нижний статус-бар на телефоне и планшете: убрано inline-сжатие `.sb-summary` до `MTC-1 (C...`, строка сводки отображается полностью над компактными кнопками и переключателем `ПК | Планшет | Телефон`; компактный header адаптирован до `360 px` без наезда элементов.
  - Тосты и всплывающие карточки (`ToastStack` / `PopupStack`) перенесены внутрь `.app-shell` (`overlays`) с ограничением ширины `100cqw` и поднятием над мобильной нижней панелью, а `ConstructorScreen` переведён с `window.matchMedia` на `ResizeObserver` по реальной ширине рабочего окна.
  - В **`AGENTS.md` (п. 2.6 и п. 3.4)** жёстко зафиксирован единый адаптивный стандарт UI: любая новая фича обязана сразу красиво и без обрезаний работать на ПК, Планшете (`820 px`), Телефоне (`от 360 px`) и в мини-окнах Конструктора, с обязательной проверкой через переключатель `ПК | Планшет | Телефон`.
- **Тихий журнал без RSSI-спама, метка `FastPoll` и дедупликация IPC-логов (`src-tauri/src/worker.rs`, `scanner.rs`, `src/api/activityLogger.ts`, `src/App.tsx`):** колебания уровня сигнала (`35% ↔ 48%`) обновляют UI без повторной записи 8 строк `PNP`/`COM_SCAN` каждые 5–15 с; быстрый опрос помечается как `FastPoll` вместо `Manual`; успешные IPC-операции с бэкенд-логом больше не дублируются фронтендом (`backendLogged: true`).

## [1.7.5] — 2026-12-27 (Фикс сборки Rust CI `CI-010`)
### Исправлено
- **Ошибки компиляции `src-tauri` на Linux и Windows (`CI-010`):**
  - В `src-tauri/src/commands/modem.rs` исправлена передача owned `ProgressCallback` (`Some(progress_cb)` вместо `Some(&progress_cb)`) в `run_batch_and_export` и удалён неиспользуемый импорт `AtomicBool`.
  - В `src-tauri/src/commands/automation.rs` добавлена точка с запятой для `g.activity.record(...)` в ветках `match res` внутри `dispatch_automation_async` (`E0317`).

## [1.7.4] — 2026-12-27 (Фикс автообновления RC и пакет новых функций: per-port locks, OTP, CLCC, Argon2, восстановление бэкапов, Telegram/Webhook, планировщик, экспорт SMS, LAC/Cell ID)
### Исправлено
- **Кнопка автообновления RC в статус-баре (`UPD-001`, `src-tauri/src/updater/mod.rs`, `src-tauri/src/updater/network.rs`, `src-tauri/src/commands/updater.rs`):** найдена и устранена точная причина сбоя — `scripts/get-version.js` формирует теги `v1.7.3.65` и заголовки `(Build 65)`, но `extract_build_number` искал только `+`, `-`, `#` (возвращал `0`), `is_tag_prerelease` не считал 4-сегментный тег пре-релизом, а `is_newer_release` всегда возвращал `false` при `current_build == 0`. Также расширен лимит GitHub API (`per_page=100`) и добавлен подробный `DIAG`/`ERR`-лог в `Отладка` (проверка, бэкап, горячая замена).
### Добавлено
- **Per-port COM-локи и живой прогресс Мультимодема (`src-tauri/src/com_guard.rs`, `state.rs`, `worker.rs`, `commands/calls.rs`, `commands/modem.rs`, `commands/scenarios_excel.rs`, `src/screens/MultimodemScreen.tsx`):** lock-free реестр `PortLockRegistry` (изолированная блокировка по порту `COMx` вместо глобального мьютекса), событие `asrx://multimodem-progress` и живые прогресс-бары на каждом модеме.
- **OTP-копирование в SMS-уведомлениях (`src/utils/otp.ts`, `src/components/PopupOverlayApp.tsx`, `src/components/PopupStack.tsx`):** автоопределение 4–8-значных кодов (`код`, `пароль`, `code`, `OTP`, `PIN`) и кнопка «Копир. код: XXXX» в один клик.
- **Реальный статус и длительность звонка (`AT+CLCC`, `src/core/db.rs`, `src-tauri/src/commands/calls.rs`, `src/App.tsx`):** добавлены `call_poll_state` и `update_latest_call_duration`, опрос линии во время активного звонка (автозавершение при отбое собеседником) и сохранение реальной длительности в SQLite.
- **Миграция `DPAPI → Argon2` и восстановление бэкапов (`src-tauri/src/commands/backups_secrets.rs`, `src/components/BackupsListCard.tsx`, `src/screens/SettingsScreen.tsx`):** перешифровка всех секретов (`PIN`, `WebDAV`, `RAS`, `Telegram-токен`) в переносимый формат Argon2 в 1 клик, список копий в `UserData/Backups/` и восстановление (с защитным pre-restore ZIP и проверкой path traversal).
- **Автопересылка (Telegram Bot / Webhook) и планировщик сценариев (`src-tauri/src/commands/automation.rs`, `src-tauri/src/worker.rs`, `src/components/AutomationSettingsCard.tsx`):** пересылка новых SMS и входящих/пропущенных звонков в фоне (токен шифруется и маскируется в логах `token=***`), кнопка теста, а также ежедневный планировщик запуска выбранного сценария (`ЧЧ:ММ`, раз в сутки).
- **Экспорт SMS (`CSV`/`TXT`) и фильтр по датам (`src/screens/SmsScreen.tsx`):** UTF-8 BOM экспорт для корректного открытия кириллицы в Excel.
- **`LAC / Cell ID` на экране модема (`src/core/events.rs`, `src/core/serial_session/parsers.rs`, `mod.rs`, `src/screens/ModemScreen.tsx`):** опрос `AT+CREG=2` / `AT+CREG?` с отображением и копированием в 1 клик.

## [1.7.3] — 2026-12-27 (Фикс подвисания при изменении размера окна и мини-окон Конструктора)
### Исправлено
- **Подвисание `WM_SIZE` / `WM_MOVE` (`FREEZE-002`, `src-tauri/src/lib.rs`):** убрана блокирующая `st.inner.lock()` на главном UI-потоке Windows и убраны лишние синхронные вызовы `window.inner_size()` / `window.outer_position()` внутри мьютекса. Теперь используются payload-координаты событий `Resized(new_size)` / `Moved(new_pos)` и неблокирующий `st.inner.try_lock()`.
- **Плавный drag/resize в Конструкторе (`src/screens/ConstructorScreen.tsx`, `src/index.css`):** обновления `pointermove` дросселированы через `requestAnimationFrame`; вызов `onChangeState(...)` вынесен из updater-функции `setInteraction(...)`; добавлено `will-change: left, top, width, height;` на `.mini-win.active-interaction`.

## [1.7.2] — 2026-12-27 (Ускорение: быстрый опрос известных COM-портов, debounce журнала и меньше перерендеров UI)
### Улучшено
- **Быстрый фоновый опрос COM (`src-tauri/src/core_bridge/scanner.rs`, `core_bridge/mod.rs`, `worker.rs`):** добавлен `scan_huawei_ports_fast`, который на периодических тиках (`forced == false`) опрашивает только уже известные порты модемов **без** перечисления всех портов Windows через SetupAPI (при потере порта сразу выполняется откат на полный скан; USB Hotplug `WM_DEVICECHANGE` и кнопка «Поиск COM» по-прежнему гоняют полный скан).
- **Разгрузка COM между сканом и URC (`src-tauri/src/worker.rs`):** `poll_active_modem_urcs` теперь пропускается в течение `1.5 с` после скана.
- **Экономия IPC и перерендеров UI (`src/App.tsx`):** подписка `activityLogger` запрашивает `activity_query` только на вкладке **«Отладка»** и с debounce `120 мс`; `refreshActivity` пропускает `setActivityPage` при неизменном снимке; `refreshTelemetry` не перерисовывает корневой `snap`, если `CPU` / `RAM` / `Handles` / `crash.log` не изменились.

## [1.7.1] — 2026-12-27 (Фикс сетки клавиатуры 3×4 в узких окнах, +CMTI COM-блокировки, шума PNP и кнопка «Копир. сессию»)
### Исправлено и добавлено
- **Клавиатура 3×4 в маленьком окне / Конструкторе (`UI-013`, `src/index.css`, `src/screens/CallsScreen.tsx`):** выделен класс `.dialpad-grid` (`repeat(3, minmax(0, 1fr))`), который больше **не** складывается в 12 строк при ширине `<700px` / `<768px`. Также в узких окнах `.seg-group` переведён на аккуратный перенос `flex-wrap: wrap` с компактными отступами `.card-hdr`.
- **Кнопка «Копир. сессию» в нижнем статус-баре (`src/core/storage_types.rs`, `src/types/models.ts`, `src/api/tauriBridge.ts`, `src/components/AppShell.tsx`, `src/App.tsx`):** добавлен переключаемый элемент `copy_session` (по умолчанию включён; управляется через `⚙` в статус-баре и Настройки). Использует общий `handleCopyFullSession()` с отчётом текущей сессии.
- **Критичный фикс автовыгрузки SMS по `+CMTI` (`SMS-001`, `src-tauri/src/worker.rs`):** по реальному логу `v1.6.8` (`00:50:17`) найдено, что `poll_active_modem_urcs` вызывал `offload_sms_from_port(&port, ...)` **до** освобождения URC-хэндла `sess` — Windows возвращала отказ открытия `COM22`. Добавлены `drop(sess)` + пауза `80 мс` перед выгрузкой.
- **Тихий журнал `PNP` / `COM_SCAN` (`src-tauri/src/worker.rs`):** сравнение `diag_changed` переведено на `(port, status)` вместо `(port, status, detail)` — колебание сигнала `35% ↔ 39% ↔ 45%` больше не заспамливает журнал 8 строками каждые 5 секунд.

## [1.7.0] — 2026-12-27 (Лёгкий popup_get_theme, debounce сохранения сценариев/Excel, лимит WAV и память активного сценария)
### Исправлено и улучшено
- **Лёгкая тема для уведомлений (`src-tauri/src/commands/settings_backup.rs`, `lib.rs`, `src/api/tauriBridge.ts`, `src/components/PopupOverlayApp.tsx`):** добавлена команда `popup_get_theme` — окно прозрачного уведомления больше не вызывает тяжёлый `appBootstrap()` (вся БД SQLite + метрики + changelog) ради чтения темы.
- **Debounce сохранения (`src/screens/ScenariosScreen.tsx`):** поля «Название сценария», «Оператор автозапуска» и заголовки колонок Excel сохраняются с задержкой `400 мс` и мгновенным сбросом на `onBlur` / `Ок` вместо перезаписи `settings.json` на каждую букву.
- **Импорт CSV и переключение пресетов (`src/screens/TaskPresetsScreen.tsx`):** исправлен баг с `delaySec = 0` (`Number(cols[3]) || 2` → проверка `Number.isFinite`), добавлена очистка черновых полей ввода при смене вкладки пресета.
- **Лимит WAV перед IPC (`src/App.tsx`):** добавлена проверка `5 МБ` до `Array.from(new Uint8Array(buf))`, чтобы не раздувать JSON-пакеты в Tauri IPC.
- **Память выбранного сценария (`src-tauri/src/commands/scenarios_excel.rs`, `src-tauri/src/state.rs`):** `active_scenario_idx` сохраняется в `settings.extra.activeScenarioIdx` и восстанавливается при старте.

## [1.6.9] — 2026-12-27 (Авторазмер уведомлений без обрезки заголовка, баланс *100# и полировка «Модем и сеть»)
### Исправлено и добавлено
- **Уведомления без обрезки заголовка (`UI-012`, `src-tauri/src/popups.rs`, `commands/settings_backup.rs`, `lib.rs`, `src/components/PopupOverlayApp.tsx`, `src/api/tauriBridge.ts`, `src/index.css`):** увеличен стартовый расчёт высоты карточки (`148px + доп. строки`), добавлена команда `popup_resize` — окно прозрачного оверлея автоматически подгоняется под фактический `scrollHeight` (с `flex-shrink: 0` и прокруткой длинных SMS), а также подхватывается светлая/тёмная тема приложения.
- **Автосинхронизация баланса (`src-tauri/src/commands/sms_ussd.rs`, `src/App.tsx`, `src/screens/ModemScreen.tsx`):** добавлена кнопка **`*100#`** прямо в карточку «Баланс / SIM»; любой ответ с балансом из USSD автоматически обновляет поле `modem.balance`.
- **«Модем и сеть» (`src/screens/ModemScreen.tsx`):**
  - Исправлен перенос `• Отключено` в карточке Windows RAS (теперь в одну строку с LED-точкой).
  - Выровнены все 4 верхние KPI-карточки (`alignItems: 'stretch'`), порты `PC UI / Voice / RAS` оформлены `.pill`-бейджами.
  - Добавлено **копирование `Номер SIM` / `IMEI` / `IMSI` в 1 клик** и кнопка **`Копировать паспорт`**.
  - Добавлено **2-кликовое подтверждение** для опасных действий **`Сброс USB`** и **`AT^U2DIAG`**.
  - Декоративные `Rx 0k / Tx 0k` заменены на честные `Rx — / Tx —` с подсказкой.

## [1.6.8] — 2026-12-27 (Фикс CI-009 E0502, полноценные Сценарии с прогрессом/Стоп и импорт CSV в Пресетах задач)
### Исправлено и добавлено
- **`CI-009` (`src-tauri/src/commands/settings_backup.rs`):** устранён конфликт заимствований `E0502` в `settings_set_master_password` (первый `argon2:` секрет клонируется до вызова `g.activity.record(...)`).
- **Типы шагов сценариев (`SCENARIO-001`, `src-tauri/src/core_bridge/mod.rs`):** выровнены все 7 названий UI ↔ Rust (`Номер USSD`, `Произв. USSD`, `Баланс`, `Отпр. SMS`, `Пауза (с)`, `Звонок+WAV/DTMF`, `DTMF`) с обратной совместимостью по старым алиасам (`USSD`, `SMS`, `Звонок`) и поддержкой `.wav`/DTMF таймлайна.
- **Управление несколькими сценариями (`src-tauri/src/dto.rs`, `state.rs`, `commands/modem.rs`, `commands/scenarios_excel.rs`, `lib.rs`, `src/screens/ScenariosScreen.tsx`, `src/App.tsx`, `src/api/tauriBridge.ts`, `snapshot.ts`):** добавлены `scenarios` и `active_scenario_idx` в снимок; команды `scenario_select`, `scenario_create`, `scenario_duplicate`, `scenario_delete`, `scenario_stop`; мгновенная синхронизация списка сценариев с «Мультимодемом».
- **Живой прогресс и отмена (`scenario_run`, `asrx://scenario-progress`):** добавлены общий `scenario_stop_flag`, кнопка **`■ Стоп`**, прогресс-бар шагов в `ScenariosScreen` и статус-баре, а каждый шаг и его статус теперь логируются в «Единый журнал событий» (`Отладка`).
- **Редактирование шагов на месте (`src/screens/ScenariosScreen.tsx`):** кнопка `Ред.` переводит форму в режим `Сохранить шаг` / `Отм.` вместо создания дубликата; добавлены динамические подсказки параметров для каждого типа шага и пустые состояния таблиц.
- **Пресеты задач (`src/screens/TaskPresetsScreen.tsx`):** добавлены **импорт CSV** (UTF-8/BOM, `;` и `,`, пропуск заголовка), кнопка **`Сброс статусов`** и ровное выравнивание кнопок строки (`row-actions-inline`).

## [1.6.7] — 2026-12-27 (Фикс TypeScript TS2345: сужение типа `sidebarMode` в `App.tsx`)
### Исправлено
- **`src/App.tsx`:** явная аннотация `AppSettingsDto['sidebarMode']` и `AppSettingsDto` в `handleToggleMenu` (убрано расширение `'icons' | 'full'` до `string`, вызывавшее `TS2345` в `tsc --noEmit`).

## [1.6.6] — 2026-12-27 (Симметричная Отладка и перенос Единого журнала событий вверх)
### Улучшено и исправлено
- **Порядок блоков и симметрия (`src/screens/DebugScreen.tsx`):** «Единый журнал событий» поднят наверх сразу под панелью действий; «Паспорт среды, БД и трея» и блок «Монитор ресурсов + Профиль подсистем» размещены в симметричной 2-колоночной сетке (`grid-2`); в верхней карточке кнопки разделены на 2 аккуратных ряда (экспорт/копирование/перезапуск справа + диагностика/метки снизу).
- **Форматирование, пустые состояния и ключи (`src/screens/DebugScreen.tsx`):** убраны «хвосты» чисел с плавающей точкой (`0.7481241%` → `0.7%`, `8.378906 МБ` → `8.4 МБ`, `40.351562 МБ` → `40.4 МБ`); таблица паспорта переведена на `.prop-table.kv` (без пустой середины); добавлено пустое состояние для «Профиль подсистем» и «Трассировка COM-портов»; расширена колонка `РОЛЬ / USB` (`Application (Voice)` в одну строку); исправлен дубль React-ключа при повторяющемся имени порта (`COM20`).

## [1.6.5] — 2026-12-27 (Регулируемый статус-бар, автообновление RC в 1 клик и выравнивание Настроек)
### Добавлено и исправлено
- **Регулируемый нижний статус-бар (`src/core/storage_types.rs`, `src-tauri/src/dto.rs`, `src-tauri/src/core_bridge/settings.rs`, `src/types/models.ts`, `src/api/snapshot.ts`, `src/components/AppShell.tsx`, `src/App.tsx`, `src/index.css`):** добавлено настраиваемое поле `status_bar_buttons` (по умолчанию включены все 3: `↻ Модем`, `↻ Программа`, `↓ Обновить RC`). Кнопки можно включать/выключать как из меню **⚙** прямо в статус-баре, так и в разделе **«Настройки → 4. Интерфейс и мобильный UI»** с сохранением в `UserData/settings.json`.
- **Автообновление тестовой версии (RC) в 1 клик (`src/App.tsx`, `src/components/AboutUpdateCard.tsx`):** кнопка `↓ Обновить RC` автоматически проверяет GitHub Releases с `includePrereleases=true`, отображает прогресс загрузки в статус-баре, сверяет SHA-256, делает бэкап `UserData/`, заменяет `.exe` и перезапускает программу. Также подключена реальная автопроверка при открытии, когда включена опция `allowGithubCheck`.
- **Выравнивание дизайна и аудит «Настроек» (`src/index.css`, `src/screens/SettingsScreen.tsx`, `src/components/AboutUpdateCard.tsx`):** правая колонка `.prop-table td.p-ctrl` расширена до `clamp(320px, 44%, 470px)` — устранена обрезка кнопки `Верх-лево` в «Угол desktop-уведомлений», «Сборка» и «Канал обновлений» выровнены в одну строку, сбалансирована таблица «Звуки оповещений», честно помечено `English (план)` (локализация ещё не добавлена) и уточнена подсказка по уровню логирования ядра.

## [1.6.4] — 2026-12-27 (Табличное выравнивание SMS и Звонков для больших и мобильных экранов)
### Улучшено
- **CSS-система выравнивания (`src/index.css`):** добавлены `.prop-table.kv` / `.prop-table.kv-form` (метки без лишнего переноса, правый край выровнен), `.row-actions-grid` (аккуратная сетка кнопок вместо вертикального столбика), `.row-actions-inline` (одна строка без одиночного переноса `×`), `.slider-grid` (ровная сетка ползунков громкости), `.table-empty-cell` и адаптивный порог `1180px` / мобильный карточный режим (`<768px` и узкие окна Конструктора `<=700px`) для таблиц `.sms-table` и `.calls-hist-table`.
- **Экран SMS (`src/screens/SmsScreen.tsx`):** чекбокс выровнен по верхнему краю (`vertical-align: top`); кнопки действий собраны в ровную 2-строчную сетку (3 кнопки вверху + 1–2 растянутые внизу); форма «Отправить SMS» переведена на ровный `kv-form` с полноширинными кнопками и статусом под ними; панель «Память SIM и диагностика» переведена на `kv` без некрасивых переносов `+CPMS` / `+CMTI / tombstones`.
- **Экран Звонки (`src/screens/CallsScreen.tsx`):** все кнопки в «Журнале звонков» (`Вызов | SMS | +Конт. | ×`) и «Библиотеке WAV» выстроены в одну аккуратную строку; выровнены колонки таблиц; добавлены пустые состояния (`empty-cell`); блок громкости `Дин.` / `Микр.` переведён на ровный `.slider-grid`; `Устройство вывода` растягивается по доступной ширине.

## [1.6.3] — 2026-12-27 (Комплексный аудит и исправление всех заглушек, AT^SYSCFG, WAV/аудио, USSD, Excel и try/catch)
### Исправлено и добавлено
- **Режим сети `AT^SYSCFG` (`src/screens/ModemScreen.tsx`, `src-tauri/src/commands/modem.rs`):** исправлен рассинхрон названий между UI и Rust (`Приоритет 3G`, `Только 3G`, `Только 2G GSM` ранее всегда уходили в Авто `2,2,3FFFFFFF,2,4`), добавлена проверка `ERROR`, вывод реальной команды в карточке вместо захардкоженной строки.
- **Звонки и аудиомост (`src/screens/CallsScreen.tsx`, `src-tauri/src/commands/calls.rs`, `src/api/tauriBridge.ts`, `src-tauri/src/lib.rs`):** убраны все 6 заглушек — подключены реальные IPC-команды `call_set_cvoice_zero` (`AT^CVOICE=0`), `call_list_audio_devices` / `call_set_audio_device`, `call_wav_list`, `call_wav_import` (с ресемплингом в 8 кГц моно через `VoiceService::import_wav_file`), `call_wav_play` (локальное прослушивание с громкостью) и `call_wav_inject` (постановка WAV в линию); в `call_dial` добавлена проверка ответа `ATD` на `ERROR` / `NO CARRIER` / `BUSY` / `NO DIALTONE`.
- **Мастер-пароль (`src/screens/SettingsScreen.tsx`, `src-tauri/src/commands/settings_backup.rs`):** кнопка «Применить» подключена к реальной команде `settings_set_master_password` (проверяет существующие `argon2:` секреты, секрет маскируется в логах).
- **Настройки звуков (`src/screens/SettingsScreen.tsx`):** `<select>` мелодий SMS/звонка динамически заполняется из `wavFiles` (`UserData/Sounds/`), добавлены ползунки громкости `smsVol` / `ringVol` (0–100%).
- **USSD (`src/screens/UssdScreen.tsx`, `src-tauri/src/commands/sms_ussd.rs`, `src/App.tsx`):** пакетный запуск переведён на последовательный `async` с реальной паузой `pauseSec`; добавлена команда `ussd_toggle_preset` (сохранение галочек в `settings.json`); `CUSD=2` отправляет реальный `AT+CUSD=2` и передаётся `ussdMode`; `+ Каталог МТС/МегаФон` добавляет команды последовательно без гонки ID, а удаление реиндексирует `u1..uN`.
- **Excel и Мультимодем (`src/screens/ScenariosScreen.tsx`, `MultimodemScreen.tsx`, `src-tauri/src/commands/scenarios_excel.rs`, `dto.rs`, `state.rs`, `modem.rs`, `src/api/snapshot.ts`):** в `BootstrapSnapshotDto` добавлены `excel_preset_cols` и `scenario_names`; переключение пресета Excel загружает его сохранённые колонки вместо затирания; `excel_save_columns` учитывает удаление пресетов (`- Пресет`); кнопка «Ок» реально сохраняет; список сценариев Мультимодема берётся из настроек.
- **SMS, Контакты, Отладка и глобальная устойчивость (`src/screens/SmsScreen.tsx`, `ContactsScreen.tsx`, `DebugScreen.tsx`, `src/App.tsx`):** убран хардкод портов `COM4`/`COM22` из фильтра SMS; импорт CSV контактов переведён на последовательный `await`; переключение темы и сворачивание сайдбара сохраняются в `settings.json`; тумблер монитора ресурсов управляет живым опросом, а кнопка «Метка скрина» честно подписана; все асинхронные IPC-колбэки в `App.tsx` обёрнуты в `try/catch` (исключён двойной `ERR` / `UNHANDLED_REJECTION`).

## [1.6.2] — 2026-12-27 (Фикс CI-008: E0433 `anyhow` в `scanner.rs` и 2 предупреждения в `lib.rs`)
### Исправлено
- **`CI-008` (`src-tauri/src/core_bridge/scanner.rs`, `src-tauri/src/lib.rs`):** `format_serial_error` переведена на `String` (вызов с `format!("{e:#}")`, без добавления `anyhow` в `src-tauri/Cargo.toml`); убраны предупреждения `unused_imports` (`PathBuf` закрыт `#[cfg(target_os = "windows")]`) и `unused_mut` (`.map(|g| ...)`).

## [1.6.1] — 2026-12-27 (Честная проверка CFUN / AT^RESET / pnputil и точный фильтр UI-кликов)
### Исправлено и улучшено
- **Перезагрузка и USB-сервис (`USB-001`, `src/platform/windows/serial_pnp.rs`, `src-tauri/src/commands/modem.rs`):**
  - **`Сброс USB`:** убраны `Out-Null` и принудительный `exit 0` — теперь фиксируются реальный `$LASTEXITCODE` и текст вывода `pnputil.exe /restart-device` (при ошибке возвращается код и описание, а не ложный успех).
  - **`CFUN 0/1`:** проверяется и логируется фактический ответ модема на `AT+CFUN=0` и `AT+CFUN=1` + автоперескан через `3 с`.
  - **`Перезагрузка`:** проверяется ответ `AT^RESET`, добавлен автоматический откат на `AT+CFUN=1,1` при `ERROR`/пустом ответе + автоперескан через `6 с`.
- **Фиксация кликов `UI` (`src/main.tsx`):** перехватчик пишет **только** переключения вкладок (`Tab`) и нажатия кнопок (`Button`), игнорируя пустое пространство, текст, чекбоксы и произвольные клики.

## [1.6.0] — 2026-12-27 (Диагностика COM {e:#}, автоперескан после USB-сброса, глобальный лог кликов UI и память окна/вкладки)
### Исправлено и добавлено
- **Точная причина ошибок COM-портов (`COM-001`, `src-tauri/src/core_bridge/scanner.rs`):** заменено `format!("{e}")` на цепочку `anyhow` `format!("{e:#}")` с подсказкой для `Access is denied` / `os error 5` (порт занят другой программой, например Mobile Partner).
- **Автоперескан после `usb_reset` и лог смены статуса портов (`src-tauri/src/commands/modem.rs`, `src-tauri/src/worker.rs`):** после `usb_reset` через `3 с` выставляется forced `rescan_flag`; воркер теперь пишет `PNP`-запись при изменении статуса или деталей **любого** порта (не только при смене списка модемов).
- **Убран двойной `ERR` / `UNHANDLED_REJECTION` (`src/App.tsx`):** `onPowerAction` обёрнут в `try/catch` с показом toast-ошибки вместо необработанного отказа Promise.
- **Версия в Profiler (`src/core/profiler.rs`, `src-tauri/src/diagnostics.rs`):** добавлен `build_diagnostic_report_versioned(..., APP_VERSION)` — в отчёте больше не отображается устаревшая `v1.5.0`.
- **Глобальный логгер каждого нажатия кнопки (`UI`, `src/main.tsx`, `src/screens/DebugScreen.tsx`, `src/types/models.ts`):** по умолчанию включён перехват кликов по кнопкам, вкладкам, чекбоксам и переключателям с тегом `UI` и привязкой к текущей вкладке (без чтения `<input type="password">`, с маскировкой секретов).
- **Память окна и последней вкладки (`src/core/storage_types.rs`, `src-tauri/src/lib.rs`, `state.rs`, `core_bridge/settings.rs`, `commands/settings_backup.rs`, `src/App.tsx`, `SettingsScreen.tsx`):** добавлены `WindowGeometry.maximized`, `remember_window_state` (по умолчанию `true`) и `last_active_tab`; при старте восстанавливаются размер, позиция (с проверкой подключённых мониторов), полный экран и открытая вкладка.

## [1.5.9] — 2026-12-27 (Черновики SMS, расширенные Контакты + CSV, фильтры Журнала звонков и каталог USSD МТС/МегаФон)
### Добавлено и улучшено
- **SMS (`src/screens/SmsScreen.tsx`, `src/core/db.rs`, `src-tauri/src/commands/sms_ussd.rs`):** добавлена папка **«Черновики»** (с кнопкой «В черновики» и редактированием черновика), счётчики на всех 4 вкладках (`Входящие`, `Отправленные`, `Черновики`, `Корзина`), кнопки **«Переслать»** и **«Позвонить»**, реальная вставка из буфера обмена на `Вст.`.
- **Контакты (`src/screens/ContactsScreen.tsx`, `src/core/db_migrations.rs` v3, `db.rs`, `commands/contacts_at.rs`):** аддитивная миграция SQLite v3 (`work_phone`, `home_phone`, `email`, `notes`), кнопка **«Ред.»** (`contacts_update`), **импорт/экспорт CSV**, поиск по всем полям и реальная вставка из буфера обмена на `Вст.`.
- **Журнал звонков (`src/screens/CallsScreen.tsx`, `db.rs`, `commands/calls.rs`):** сегментные фильтры со счётчиками (**Все / Принятые / Пропущ. / Исходящ.**), поиск по номеру/контакту/модему, кнопка **«SMS»**, удаление отдельной записи (`call_delete`), очистка журнала с подтверждением (`call_clear_all`), увеличен лимит выборки SQLite `150 → 1000`, убран хардкод `TX: 246720 B · RX: 197120 B`.
- **Каталог USSD МТС/МегаФон (`src/screens/UssdScreen.tsx`, `src/core/storage_types.rs`, `commands/sms_ussd.rs`):** встроены все 31 команда из таблицы оператора (+ `*102#`); безопасные (`*100#`, `*111*0887#`, `*102#`) включены, остальные добавляются **со снятой галочкой** (`checked: false`); добавлены фильтр `Все / Общие / МТС / МегаФон` и кнопка **«+ Каталог МТС/МегаФон»**.

## [1.5.8] — 2026-12-27 (Портативный WebView2, реальные звуки SMS/звонка, уведомления из Rust-воркера и тихий --wait-pid)
### Исправлено и добавлено
- **100% портативность WebView2 (`src-tauri/src/lib.rs`, `updater/apply.rs`):** на Windows задаётся `WEBVIEW2_USER_DATA_FOLDER = UserData/WebView2/` (если папка доступна для записи и переменная не переопределена), чтобы кэш браузера не засорял `%LOCALAPPDATA%`; папка `webview2` исключена из pre-update ZIP-бэкапов; в Настройках добавлено напоминание использовать `Argon2 + мастер-пароль` для переноса секретов на другой ПК.
- **Тихий перезапуск после обновления (`src-tauri/src/lib.rs`):** при запуске с `--wait-pid` добавлена пауза `650 мс` до первой попытки захвата `SingleInstance` Mutex, чтобы старый процесс успел выйти без лишнего `SHOW`.
- **Реальные звуковые уведомления (`src-tauri/src/sound.rs`, `commands/settings_backup.rs`, `SettingsScreen.tsx`):** подключён нативный `winmm::PlaySoundW` (`SND_ASYNC`) для `.wav` из `UserData/Sounds/` с откатом на `MessageBeep`; добавлена команда `test_alert_sound` и подключена к кнопкам `▶ Тест` и тестовым уведомлениям SMS/звонка.
- **Desktop-уведомления и звук прямо из Rust-воркера (`src-tauri/src/popups.rs`, `src-tauri/src/worker.rs`, `src/App.tsx`, `src/api/tauriBridge.ts`):** `trigger_rust_popup` теперь срабатывает из фонового воркера на **все** новые SMS (`scan_and_sms` и `urc_cmti`) и входящие звонки (`+CLIP`) даже если главное окно WebView2 спит в трее; убран дублирующий триггер из JS; в превью дефолт `callPopup` выровнен на `true`.

## [1.5.7] — 2026-12-27 (Клавиатура звонков, защита от зависаний COM, перезапуск, desktop-уведомления и пресеты Конструктора)
### Исправлено и добавлено
- **Экранная клавиатура набора номера (`UI-011`, `src/screens/CallsScreen.tsx`, `src/App.tsx`):** поле «Номер абонента» вынесено на всю ширину над клавиатурой (крупный шрифт, автопрокрутка вправо при вводе клавишами `1–9`/`*`/`0`/`#`), добавлены кнопки `⌫` (Backspace), реальное чтение буфера обмена на `Вст.` и `DIAG`-лог нажатий.
- **Защита от зависаний COM (`FREEZE-001`, `src-tauri/src/com_guard.rs`, `commands/*.rs`, `worker.rs`):** бесконечный `com_mutex.lock()` заменён на `acquire_com_lock` с таймаутом 5–12 с и отслеживанием команды-владельца (`COM_BUSY` в лог и понятная ошибка в UI); аппаратный сброс **`usb_reset` (`pnputil`)** вынесен **из-под** `com_mutex`, чтобы «расклинивать» даже намертво зависший COM-порт.
- **Полный автоматический перезапуск (`src-tauri/src/commands/settings_backup.rs`, `src-tauri/src/tray.rs`, `src-tauri/src/lib.rs`, `SettingsScreen.tsx`, `DebugScreen.tsx`):** команда `app_restart` (с сохранением настроек, `wal_checkpoint(TRUNCATE)` и флагом `--wait-pid`, который повторяет захват `SingleInstance` до освобождения Mutex старым процессом); кнопки добавлены в **Настройки**, **Отладку** и **меню системного трея**.
- **Desktop-уведомления поверх всех окон как в Telegram (`src-tauri/src/popups.rs`, `src/components/PopupOverlayApp.tsx`, `src/components/PopupStack.tsx`, `src/index.css`, `capabilities/default.json`):** прозрачное always-on-top окно-стек (`#popup-overlay`, без рамки, без кнопки на панели задач, привязка к `work_area()` с учётом панели задач Windows и DPI). В **Настройках** добавлены выбор угла (**`Низ-право`** по умолчанию / `Верх-право` / `Низ-лево` / `Верх-лево`) и таймаут автоскрытия SMS (по умолчанию `10 с`, звонки висят до ответа/сброса).
- **Запоминание последнего пресета Конструктора (`src/core/storage_types.rs`, `src-tauri/src/core_bridge/settings.rs`, `src/screens/SettingsScreen.tsx`):** добавлены `remember_last_builder_preset` (по умолчанию `true`) и `last_builder_preset` + переключатель в Настройках.

## [1.5.6] — 2026-12-26 (Полный отчёт сессии в Отладчике, метки F8 и правила AGENTS.md/HANDOFF.yaml)
### Добавлено и улучшено
- **Полное копирование всей сессии из Rust-бэкенда (`DEBUG-001`, `src-tauri/src/diagnostics.rs`, `activity.rs`, `commands/debug_webdav.rs`, `src/screens/DebugScreen.tsx`):** добавлена команда `debug_build_session_report` (общая с `debug_export_unified_bundle`, **без обрезки на 500 строк**, сверху самые новые события). Кнопка **«Копировать всю сессию»** теперь копирует полный санитизированный отчёт: шапку и `uptime`, визуальные отметки `F8`, паспорт среды и БД, безопасные настройки (без секретов/PIN), снимок модемов и `auto_offloaded_sessions`, счётчики SMS, таблицу диагностики COM-портов, CPU/RAM/Handles и профиль подсистем, хвост `crash.log` и все события сессии.
- **Сессия строго до полного закрытия (`src-tauri/src/state.rs`):** сессия сбрасывается только при холодном старте после полного выхода (скрытие/восстановление из трея не сбрасывает отсчёт); при `RunEvent::Exit` пишется итоговая строка `uptime`, событий, `ERR`, `WARN` и меток `F8`.
- **Горячая клавиша и кнопка `F8` (`src/App.tsx`, `src/screens/DebugScreen.tsx`, `src-tauri/src/activity.rs`):** глобально на любой вкладке `F8` фиксирует визуальную отметку (`tag: MARK`, точное время `YYYY-MM-DD HH:MM:SS.mmm`, активную вкладку, модем/порт и метаданные скриншота), которая выводится отдельным разделом в отчёте сессии и фильтруется тегом `MARK`.
- **Регламент (`AGENTS.md`, `HANDOFF.yaml`):** закреплены правила **«+0.01 на любой пуш с правками»** и **«добавлять доп. структурированные логи при неясной работе функции/ошибки»** (с обязательной маскировкой секретов).

## [1.5.5] — 2026-12-26 (Drag-and-drop вместо стрелочек и безопасная автовыгрузка SMS при подключении / +CMTI)
### Исправлено и улучшено
- **Перетаскивание вместо кнопок `↑`/`↓` (`src/screens/ScenariosScreen.tsx`, `src/index.css`):** из таблиц **«Шаги сценария»** и **«Конструктор колонок Excel»** убраны кнопки со стрелочками и колонка «Порядок»; добавлен лёгкий хук `usePointerReorder` на Pointer Events (плавно работает мышью в WebView2 и пальцем на Android) с ручкой `⋮⋮`, перетаскиванием за строку (кроме инпутов/чекбоксов/кнопок), визуальной подсветкой места вставки и автосохранением в `settings.json`.
- **Безопасная автовыгрузка и очистка SMS (`RUNTIME-002`, `src-tauri/src/core_bridge/scanner.rs`, `worker.rs`, `commands/modem.rs`, `commands/sms_ussd.rs`, `state.rs`):**
  - ключ сессии заменён с `imei` на `(imei, imsi)` (`auto_offloaded_sessions`) с автоматической очисткой отсутствующих сессий при отключении модема или смене SIM;
  - модем не помечается как выгруженный при ошибке чтения/БД (повторная попытка при следующем опросе);
  - перед удалением проверяются `read_only` и результат каждой записи `db.insert_sms_if_new(...)` (при сбое SQLite очистка памяти модема полностью отменяется);
  - слепое `AT+CMGD=1,4` заменено на точечное удаление только прочитанных слотов `delete_sms_raw_slots` (с возвратом активной памяти на `ME`);
  - в `worker.rs` пушится `asrx://state-sync` и когда новые SMS — дубли, но слоты очищены (`total_sms_cleared > 0` / `any_offload_done`);
  - переключатель `onToggleAutoOffload` на экране **SMS** (`src/App.tsx`) теперь сохраняется через `tauriBridge.settingsSave(...)`.

## [1.5.4] — 2026-12-26 (Быстрый старт, Трей и Hotplug, Автовыгрузка SMS, Отладка и Пресеты задач)
### Исправлено и улучшено
- **Быстрый запуск без подвисаний (`WIN-002`):** удалены внешние запросы Google Fonts из `index.html` и CSP, убран медленный запуск `powershell.exe` при проверке ярлыка автозапуска (`src/platform/windows/autostart.rs`), а все блокирующие COM/USB/RAS/WebDAV/Excel/Updater команды в `src-tauri/src/commands/` переведены на `async fn` + `tauri::async_runtime::spawn_blocking` под общим `com_mutex`.
- **Чистая сборка Portable и Single Instance (`CI-006`, `src-tauri/src/lib.rs`):** из `scripts/package-windows.ps1` убран дубликат `HuaweiE173Studio-Tauri.exe`; до открытия БД захватывается Windows `SingleInstance` Mutex + loopback IPC `SHOW`, поддержан запуск с ключом `--minimized` и встроена кнопка автозапуска (исправлен рассинхрон строк `'Argon2 + ChaCha20'`, `'Реестр HKCU'`, `'Ярлык Startup'` и добавлено мгновенное сохранение в `SettingsScreen.tsx`).
- **Исправление ошибок компиляции Windows CI (`CI-007`, `src-tauri/Cargo.toml`, `src-tauri/src/worker.rs`):** добавлена зависимость `serialport = "4.6"` для `scanner.rs`, синхронизированы варианты `UrcEvent` (`IncomingSms`, `CallerId`, `UssdResponse { status, text, dcs }`) и устранён конфликт заимствования `E0502` при вызове `g.activity.record(...)`.
- **Системный трей и сворачивание по `[X]` (`src-tauri/src/tray.rs`, `lib.rs`):** по клику на крестик окно тихо скрывается в трей с вызовом `trim_process_working_set()`; иконка трея поддерживает восстановление левым кликом и контекстное меню (`Модем · SMS`, «Открыть Huawei E173 Studio», «Поиск модемов (COM)», «Выход»).
- **Фоновый воркер, USB Hotplug и автовыгрузка SMS (`src-tauri/src/worker.rs`, `core_bridge/scanner.rs`, `commands/sms_ussd.rs`):** добавлен перехватчик `WM_DEVICECHANGE`, быстрый автопоиск при старте (350 мс), 4-уровневый опрос энергосбережения, URC (`+CMTI`, `+CLIP`, `+CUSD`), автовыгрузка SMS (`SM + ME` → SQLite) с обновлением счётчиков и списка сообщений через `SmsSyncResultDto` и push-события `asrx://state-sync` / `asrx://urc-call`.
- **Максимальная «Отладка» (`src-tauri/src/diagnostics.rs`, `src/screens/DebugScreen.tsx`):** добавлены паспорт среды/БД/автозапуска/трея/воркера/Hotplug, детальная таблица диагностики COM-портов (SetupAPI/SERIALCOMM/Manual, `open_ms`, `probe_ms`, `vid_pid`, ошибки), трассировка сырых AT-команд USSD (`DIAG`/`USSD_AT`), живое обновление `1.5с` (`LIVE`), кнопка «Поиск COM сейчас» и отключение фейковых тестовых логов внутри реального Tauri.

### Добавлено
- **Новый раздел «Пресеты задач» (`src/screens/TaskPresetsScreen.tsx`, `commands/settings_backup.rs`):** интерактивная таблица с 4 готовыми пресетами (**Звонки**, **USSD**, **SMS**, **Контакты**) и созданием собственных пресетов, настройкой видимости колонок, живым поиском, добавлением/редактированием строк, импортом/экспортом CSV, пакетным выполнением выбранных строк через реальный модем и сохранением в `UserData/settings.json` (`extra.taskPresets`).

## [1.5.3] — 2026-12-26 (Надёжное самообновление GitHub Releases и регрессии UI)
### Добавлено и исправлено
- **Модульная система самообновления (`src-tauri/src/updater/{mod,network,parser,apply}.rs`, `commands/updater.rs`):**
  - **Устойчивая проверка релизов:** основной канал `api.github.com/repos/{owner}/{repo}/releases?per_page=50`, автоматический резерв `releases.atom` (+ `expanded_assets`) при блокировке/403 и автоматический быстрый откат на локальный `socks5h://127.0.0.1:10808` / `10809` при сетевых ошибках или HTTP 403/429/5xx.
  - **Каналы и точное версионирование:** переключение `Стабильные` / `RC / Тест`, честный SemVer + извлечение номера сборки (`BUILD_NUMBER` из CI и суффиксы тегов `-tauri.N` / `+N`).
  - **Потоковое скачивание и SHA-256:** сверка с `checksums.txt` / `SHA256SUMS-TAURI.txt`, запись во временный `.part` в `UserData/Updates/` с проверкой минимального размера (`> 250 КБ`) и живым прогрессом через событие `asrx://update-progress`.
  - **Горячая замена Windows Portable `.exe`:** предваряющий ZIP-бэкап `UserData/` в `UserData/Backups/` (с исключением `Logs/`, `Updates/`, `Backups/`, `.part`, `.tmp`, `.sync.lock`, `*.log`), `wal_checkpoint(TRUNCATE)`, безопасная распаковка `.zip` с полным пропуском `UserData/`, проверка Windows PE-заголовка (`MZ`, `> 500 КБ`), атомарная замена `App.exe` с мгновенным откатом при ошибке, перезапуск с `--after-update --wait-pid` и стартовая очистка `.old.exe`/`.asrx_old` с хранением не более 1 последнего архива в `UserData/Updates/`.
  - **UI «О программе и обновления» (`src/components/AboutUpdateCard.tsx`):** версия и номер сборки, выбор канала, карточка найденного релиза с примечаниями и размером, полоса прогресса 0–100% в реальном времени, кнопка «Папка обновлений», таблица открытых лицензий и `CHANGELOG.md`.
- **Исправления UI и Конструктора:** устранено вертикальное сжатие карточек в Настройках, расширена колонка текста SMS без обрезки действий, а Конструктор переведён на свободные перетаскиваемые мини-окна с ресайзом, z-order и полноценными экранами всех 11 модулей.
- **Исправление пустого тёмного экрана при старте (`UI-010`):** устранено падение React при `modems: []` после `app_bootstrap` (`EMPTY_MODEM`, `normalizeBootstrapSnapshot`, `resolveActiveModem`), добавлен защитный `ErrorBoundary` с отчётом об ошибке вместо чёрного окна, однократный bootstrap с неблокирующим автопоиском COM-портов (`autoConnect`) и пустые состояния в `MultimodemScreen`/`ModemScreen`/`AppShell`.
- **Исправление сборки Windows CI (`CI-001`, `CI-003`):** `slint-build` и `tray-icon` в корневом `Cargo.toml` изолированы под фичей `ui` (убрана несовместимость `gtk-sys 0.18` с `tauri 2.13.1` и ускорен CI без перекомпиляции Slint), зафиксированы `tauri = "^2.13.1"` / `tauri-build = "^2.8.1"`, добавлены фичи `tokio/net` и `reqwest/json`, а также исправлены `CompressionMethod::Deflated` (`updater/apply.rs`) и заимствование `E0502` в `sms_delete` (`commands/sms_ussd.rs`).
- **Автоматизация сборки и CI/CD в GitHub Actions (`.github/workflows/build.yml`, `ci-check.yml`, `scripts/`):**
  - **Быстрый пайплайн на push:** на каждый push в `main`/`master` собирается только Windows Portable x64 и публикуется тестовый Pre-release (`v{версия}.{номер_сборки}`).
  - **Полная мультиплатформенная матрица:** ручной запуск `workflow_dispatch` (выбор `all`/`windows`/`android`/`linux`/`macos`, сброс кэша `refresh_cache`, флаг `is_prerelease`) и автосборка всех платформ по тегам `v*`.
  - **Быстрый валидатор `CI Check` (<2 мин):** проверка типов `tsc --noEmit`, сборка Vite-бандла, валидация синтаксиса скриптов и статический `cargo check --tests` без тяжёлой линковки на PR и коммитах; добавлен безопасный кэш `node_modules` без `package-lock.json` (`CI-002`), `Swatinem/rust-cache@v2` и системные пакеты Linux `pkg-config`/`libudev-dev`/`libasound2-dev` (`CI-004`).
  - **Сквозная версионность и кэширование:** чтение версии из `src-tauri/tauri.conf.json` (`scripts/get-version.js`), вшивание `BUILD_NUMBER`, недельный ключ кэша сайдкаров (`$(date +'%Y-W%V')`) и строгая проверка бинарников (`scripts/verify-binaries.{sh,ps1}`).
  - **Платформенная упаковка:** плоский Windows Portable `.zip` и единая папка выгрузки `dist-upload/` (`scripts/package-windows.ps1`, `CI-005`), обход Android W^X через `jniLibs/arm64-v8a/lib*.so` и `useLegacyPackaging = true` (`scripts/prepare-android-assets.sh` + `scripts/sign-android-apk.sh`), ad-hoc codesign на macOS, WebKitGTK/`libudev`/`alsa` и `NO_STRIP=true` на Linux, строгая проверка выгрузки артефактов (`if-no-files-found: error`, `CI-004`), единый `checksums.txt` (SHA-256) и Markdown-таблица в `GITHUB_STEP_SUMMARY`.
- **Регламент версионирования (`AGENTS.md`):** закреплён шаг инкремента `+0.01` для каждого нового релиза/обновления синхронно во всех манифестах.


## [1.5.2] — 2026-12-26 (Этап 2: Подключение реального чистого Rust-ядра к Tauri v2)
### Добавлено и переведено
- **Прямое переиспользование headless-ядра (`src-tauri/Cargo.toml`):** подключена зависимость `huawei_e173_studio = { path = "..", default-features = false }` без изменения корневого `Cargo.toml` и замороженной ветки отката **Rust + Slint v1.5.0**.
- **Модульный мост `src-tauri/src/core_bridge/` (`mod.rs`, `scanner.rs`, `settings.rs`):** чистый маппинг между типами `src/core/` и DTO с сохранением разделения `active_port` и `source_port`/`cached_label`, маппингом `ExcelColumnConfig.header <-> title`, шифрованием `SecretStore`, парсингом WAV-метаданных и метриками `Profiler`.
- **Реальный runtime в `src-tauri/src/state.rs` и `lib.rs`:** инициализация `PortableStorage::initialize_with_dir`, `install_panic_hook`, `init_tracing`, `Database::open_checked` (read-only / downgrade guard), `EventBus`, `ModemManager`, `Profiler`, `VoiceService`, ленивый `tokio` runtime (`OnceLock`), `sms_hashes` для tombstones, `attempted_pin_imeis` (1 попытка PIN на IMEI за сессию) и `wal_checkpoint(TRUNCATE)` при `RunEvent::Exit`.
- **Все 7 модулей `src-tauri/src/commands/*.rs` подключены к реальному ядру:** COM/PnP-сканирование, AT/NCK/питание, Windows RAS, `SM`+`ME` выгрузка SMS в SQLite с автоочисткой слотов, многочастная отправка UCS-2, USSD `+CUSD:`, голос `ATD`/`CHUP`/`VTS`/`CVOICE`/WAV, сценарии и `rust_xlsxwriter` Excel, контакты SIM+SQLite, AT-диагностика (15 команд), `WebDavClient` (`.sync.lock`, `VACUUM INTO`, merge), `Settings`/`SecretStore`/`Autostart`/`Backup`/`Updater`.
- **UI и CI:** версия синхронизирована до `1.5.2`; в `src/App.tsx` добавлен баннер `readOnlyWarning`; создан выделенный `.github/workflows/build-tauri.yml` для сборки и проверки Windows x64 Portable (`.github/workflows/build.yml` для Slint сохранён нетронутым).

## [1.5.1] — 2026-12-26 (Этап 1: Перевод на Rust + Tauri v2, Argus Monitor Obsidian и единая наблюдаемость)
### Добавлено и переведено
- **Каркас Tauri v2 (`src-tauri/`):** созданы `Cargo.toml`, `build.rs`, `tauri.conf.json` (Windows Portable, строгая CSP), `tauri.android.conf.json` (Android от 360px), `capabilities/default.json`, `dto.rs`, `activity.rs`, `state.rs`, `lib.rs` и 7 модулей IPC-команд (`commands/*.rs`). Предыдущая ветка **Rust + Slint (`v1.5.0`) полностью заморожена** без удаления и изменений для безопасного отката.
- **Строгое разделение портов в DTO:** во всех контрактах (`ModemDto`, `SmsMessageDto`, `CallHistoryDto`, `ScenarioRunDto`, `ActivityEventDto`) разделены живой `active_port` (например `COM4`, нет SIM) и исторический `source_port` / `cached_label` (например `МТС-1 (COM22)`), благодаря чему история SQLite остаётся доступной без SIM-карты.
- **Единая наблюдаемость («Реальный монитор», `src-tauri/src/activity.rs` + `src/api/activityLogger.ts`):** кольцевой лог `UserData/Logs/activity-ring.jsonl` (до 10 000 записей), двусторонняя санитизация секретов (`sanitize_log_text` в Rust и `sanitizeClientLogText` в TS — маскирование PIN, NCK, `AT+CPIN=`, `AT^CARDLOCK=`, паролей RAS/WebDAV/мастер-пароля, токенов и `Authorization`), режим «Текущая сессия» / «Вся история» (порции по 500 строк), горячая клавиша `F9` (скриншот в `UserData/Logs/screenshots/` с защитой от чёрных кадров WebView2), кнопки «Копировать сессию», «Копировать скриншот» и экспорт единого дампа `.txt`.
- **Дизайн-система Argus Monitor Obsidian и все 12 экранов (`src/`):** реализованы точные цветовые токены Dark/Light/System (`src/styles/tokens.css`), табличная симметрия (`.prop-table`, `.data-table`), адаптив под Windows (`>=1024px`) и Android (`390px` / `360px` без горизонтальной прокрутки), плоское меню из 11 пунктов без дублей + закреплённый «Конструктор», SVG-индикатор сигнала и спарклайны, все 12 экранов и двойной IPC-мост `src/api/tauriBridge.ts`.

## [1.5.0] — 2026-11-28 (Этап 2: SecretStore, автозапуск, WebDAV-конфликты, i18n, системная тема, мобильная шторка и проверка обновлений)
### Добавлено и улучшено
- **Хранилище секретов `SecretStore` (`src/core/secrets.rs`):** пароли RAS и WebDAV в `UserData/settings.json` теперь шифруются через **Windows DPAPI** (`CryptProtectData` / `CryptUnprotectData`) либо в переносимом режиме **мастер-пароль (`Argon2id` + `ChaCha20Poly1305`)** с обратной совместимостью при миграции и перешифрованием/разблокировкой прямо в разделе «Настройки».
- **Автозапуск Windows (`src/platform/windows/autostart.rs`):** добавлены взаимоисключающие режимы (по умолчанию выключен): ветка реестра `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` или ярлык `.lnk` в `shell:startup`, всегда с ключом `--minimized`; при перемещении `.exe` программа определяет устаревший путь и предлагает кнопку **«Починить путь»**.
- **Системная тема Windows (`src/platform/windows/theme.rs`):** чтение системной темы Windows (`AppsUseLightTheme`) и акцентного цвета DWM; в «Настройках» добавлен переключатель **«Как в системе / Светлая / Тёмная»**, а быстрая кнопка темы в шапке обновляет активный режим.
- **Умный WebDAV `SyncProvider` с конфликтами (`src/core/sync_provider.rs`, `src/core/webdav.rs`):** выделен трейт `SyncProvider`, добавлена удалённая блокировка `.sync.lock` (защита от одновременной записи с двух ПК), безопасный снапшот БД через `VACUUM INTO`, полевое слияние `settings.json` по `updated_at` / `device_id` с аддитивным объединением пресетов (сценарии, Конструктор, Excel, USSD) без затирания локальных DPAPI-секретов и геометрии окон, автобэкап перед перезаписью и **3-вариантная карточка разрешения конфликта БД** в UI («Оставить локальную», «Взять облачную», «Сохранить обе»).
- **Локализация и уровень логов (`assets/i18n/ru.json`, `assets/i18n/en.json`):** подготовлены словари RU/EN, в главном меню применён макрос `@tr(...)` и мгновенное переключение **Русский / English**, а в «Настройках» выведен выбор уровня логирования (`ERROR` / `WARN` / `INFO` / `DEBUG`) и уведомление о `crash.log`.
- **Адаптивная мобильная шторка (`< 768px`):** на узких экранах боковое меню переходит в выдвижной overlay-drawer с затемнением фона, жестами свайпа (открытие с левого края / закрытие свайпом влево) и скрытием кнопок открепления `↗`; в `WorkspaceBuilder` на узких экранах модули автоматически перестраиваются в 1 колонку.
- **Ручная проверка обновлений GitHub Releases (`src/core/updater.rs`):** выключена по умолчанию, работает только по кнопке «Проверить обновления», сравнивает semver, никогда не скачивает `.exe` автоматически и позволяет скопировать ссылку на релиз в буфер обмена.
- **Ускорение сборки и однопроходный конвейер CI:** `FluentIcon` вынесен в `FluentIconButton`, кнопка открепления переведена на один inline `Path`, из `DetachedWindow` убран `WorkspaceBuilder`, а сам `WorkspaceBuilder` переведён на вложенную модель `BuilderRowData { cells: [BuilderCellData] }` с **1 шаблоном `BuilderCell`** (9 копий модулей вместо 36, с поддержкой 1/2/3 колонок); добавлена фича `ui` (`default = ["ui"]`), благодаря чему `cargo test --lib --release --no-default-features` прогоняет все 9 тестов ядра без сборки Slint, а `cargo build --release` компилирует UI ровно 1 раз (`opt-level = 1` для локального крейта, `opt-level = 2` для всех зависимостей, `lto = false`, `cache-on-failure: true`).
- **Память SMS на SIM-карте (`SM`) и в модеме (`ME`):** синхронизация «Синхр. SIM+Модем» теперь читает обе памяти (`AT+CPMS="SM"` и `AT+CPMS="ME"`); в карточке «Память SIM и диагностика» добавлены отдельные кнопки **«Загрузить с SIM»** и **«Очистить SIM»** с двухкликовым подтверждением (`AT+CMGD=1,4` с безопасным поштучным откатом `AT+CMGD=<индекс>`).
- **Исправлен вылет «Конструктора» (`UI-007`, `Recursion detected`):** в `WorkspaceBuilder` убрана рекурсивная привязка `root.width < 700px` внутри `ScrollView` — флаг `is-narrow` теперь передаётся напрямую от `MainWindow`; в `build.rs` для Windows увеличен размер стека главного потока до 8 МБ (`/STACK:8388608`).
- **Полная локализация `@tr(...)`, системный акцент Windows DWM и touch-цели 44px:** все 12 модулей (`ui/modules/*.slint`), `WorkspaceBuilder`, `PopupWindow`, `StatusBar` и `widgets.slint` размечены через `@tr(...)` с расширением `assets/i18n/{ru,en}.json`; системный акцентный цвет Windows (`read_system_accent_rgb`) автоматически применяется к `FluentTheme` во всех окнах; на узких/мобильных экранах (`< 768px`) включается `touch-mode` с минимальной высотой кнопок и полей `44px`.
- **Доработка Конструктора (`WorkspaceBuilder`):** возвращено открепление самого Конструктора в отдельное окно `↗`, добавлены удаление сохранённых пресетов, 4 кнопки перемещения модулей (`←`/`→`/`↑`/`↓`) рядом с циклом ширины `↔`, а также автоматическая и ручная перестройка сетки в 1 колонку (`< 768px`).
- **Ресурсы, модульность `<= 500` строк и ноль `.unwrap()` в рабочем коде:** все 17 иконок выгружены отдельными файлами в `assets/icons/*.svg`, добавлен `assets/app.ico` (приоритет в `build.rs`); устранены все 21 рабочий `.unwrap()`/`.expect()` в `src/`; все 8 крупных `.rs`-файлов декомпозированы (`serial_session/`, `voice_service/`, `storage_types.rs`, `scenario_parsers.rs`, `sync_models.rs`, `ussd.rs`, `voice.rs`, `scenarios.rs`, `excel.rs`, `profiler_webdav.rs`, `builder_prefs.rs`), каждый `.rs` и `.slint` файл укладывается в лимит `<= 500` строк.

### Доработки по итогам реального тестирования на Windows
- **История USSD (новые сверху):** каждый новый блок `[ЧЧ:ММ:СС] > запрос / < ответ` добавляется в верхнюю часть ленты (одиночные и пакетные запросы, буфер ограничен 220 строками).
- **Улучшение качества голоса и живой таймер звонка (`src/core/voice_service/mod.rs`, `ui/modules/calls.slint`):** реализованы антиалиасинговая децимация микрофона (`MicDecimator`), дробная линейная интерполяция динамика (`SpeakerInterpolator`) под 44.1/48 кГц, защита от рассинхронизации нечётных байтов PCM, компактный jitter-буфер 150 мс и точный 20 мс pacing; во время вызова и разговора отображается живой таймер (`Вызов / Разговор · MM:SS (N с)`).
- **Иконка в системном трее Windows (`src/platform/windows/tray.rs`):** заменена на чёткую 32×32 RGBA-иконку Fluent Blue «H» (`Icon::from_rgba`) с восстановлением окна по левому и двойному клику и логированием ошибок инициализации.
- **Снижение расхода RAM и Win32 Handles (`src/app_state/scan.rs`, `src/background.rs`, `src/lib.rs`):** периодические тики теперь выполняют лёгкий опрос телеметрии известных COM-портов без повторных тяжёлых SetupAPI `COM_SCAN`, закрытые откреплённые окна `DetachedWindow` освобождают GPU-поверхности через `slint::Timer::single_shot`, а UI-буфер системного журнала ограничен 200 строками.
- **Единый модуль «Отладка и диагностика» (`ui/modules/debug.slint`):** отдельный раздел «Профилировщик» (`ui/modules/profiler.slint`) удалён; мониторинг ресурсов Windows (выключен по умолчанию), анализатор узких мест, сбор сводной диагностики и уведомление о `crash.log` (убранные из «Настройки → О программе») объединены с AT-диагностикой и единым фильтруемым журналом (итого 11 модулей).
- **Честный статус WebDAV (`ui/status_bar.slint`, `ui/modules/webdav.slint`):** при пустых настройках показывается нейтрально-серый `WebDAV: не настроен`, при заполненных — `WebDAV: настроен`, зелёный `WebDAV OK (ЧЧ:ММ)` — только после реальной успешной проверки/синхронизации, жёлтый — при ошибке или конфликте.
- **Адаптивная вёрстка без обрезки на узких окнах (`FluentTheme.compact-layout`):** при ширине рабочей области `< 760px` все 11 модулей, Конструктор и `DetachedWindow` (до `360px`) перестраиваются в вертикальные колонки, `FluentToggle` переносит длинные подписи на несколько строк, а кнопки и KPI-карточки используют безопасное усечение (`overflow: elide`).
- **Прозрачные счётчики SIM в SMS и Контактах + 3 кнопки фильтра контактов:** в «Контактах» отображается `На SIM-карте: X из Y · Локально (SQLite): N · Показаны: ...` (через `AT+CPBS?`) и 3 кнопки фильтра **`Все` / `Только SIM` / `Только SQLite`**; в «SMS» выведен явный счётчик `На SIM-карте: X из Y SMS · В модеме: A из B · В базе (SQLite): N` (через `AT+CPMS`) и кнопка **«Проверить SIM»**.
- **Безопасное снижение RAM без ущерба для плавности и графики (`src/app_state/mod.rs`, `src/core/db_migrations.rs`, `src/platform/windows/metrics.rs`, `src/lib.rs`, `Cargo.toml`):** сохранён аппаратный GPU-рендерер Slint для 60 FPS и чёткой отрисовки всех SVG `Path`-иконок (отказ от `renderer-software`, см. `BUGS.md UI-008`), `tokio` переведён на ленивый запуск (`OnceLock`, 0 фоновых потоков до первого вызова WebDAV/GitHub), кэш SQLite ограничен 2 МБ (`PRAGMA cache_size = -2000; PRAGMA mmap_size = 0;`), а при сворачивании в трей и закрытии откреплённых окон вызывается Win32 `SetProcessWorkingSetSize` для сброса неактивной памяти.
- **3-уровневый перезапуск модема и программный сброс USB (`src/platform/windows/serial_pnp.rs`, `src/wiring_modem/network.rs`, `ui/modules/network.slint`):** в «Модем и сеть» добавлены кнопки с подтверждением и живым статусом: **«Переподкл. сеть (CFUN 0/1)»** (мягкая перерегистрация в сети), **«Перезагрузка модема»** (`AT^RESET` с откатом на `AT+CFUN=1,1` + автопересканирование COM) и **«Сброс USB (Админ)»** (`pnputil /restart-device` по USB-устройству Huawei с запросом UAC только по нажатию, работает даже при зависшем AT-порте).
- **Предупреждение перед безвозвратным удалением SMS из Корзины (`ui/modules/sms.slint`, `src/app_state/sync_models.rs`):** при нажатии «Удалить выбранные» или «Навсегда» в папке «Корзина» отображается заметная плашка подтверждения с указанием числа сообщений / отправителя и кнопками **«Да, удалить навсегда»** и **«Отмена»**.

### Улучшения Конструктора, голоса, навигации и надёжности (декабрь 2026)
- **Свободный Конструктор рабочего пространства (`ui/builder_window.slint`, `ui/workspace_builder.slint`, `src/wiring_tools/builder_prefs.rs`):** на десктопе модули размещаются в свободных перетаскиваемых мини-окнах с шагом сетки `16px`, изменением размера за правый/нижний край и угол, фокусировкой по клику (z-order), сворачиванием (`—`/`□`), закрытием (`×`), компактной панелью инструментов со шторкой **`⚙ Модули`** и кнопкой **`⊞ Авто-сетка`**. На узких экранах (`< 768px`) сохранена 1-колоночная раскладка.
- **Усиление громкости разговора и автозавершение звонка (`src/core/audio_bridge.rs`, `src/core/voice_service/mod.rs`, `src/background.rs`):** в разделе «Звонки» добавлены live-регуляторы программного усиления динамика (`25–300%`, по умолчанию `160%`) и микрофона (`25–250%`, по умолчанию `120%`) с мягким `tanh`-лимитером без клиппинга + `AT+CLVL=5`. Исправлен баг зависшего таймера активного звонка (`VOICE-001`): разговор автоматически завершается после 2 подряд пустых ответов `AT+CLCC` или пропадания модема.
- **Вставка номера из буфера обмена и санитизатор (`src/platform/windows/alerts.rs`, `src/wiring_modem/voice.rs`):** в «Звонках», «SMS» и «Контактах» добавлены кнопки **`Вст.`** (чтение `CF_UNICODETEXT` через Win32 Clipboard) и очистки **`×`**, а функция `sanitize_phone_number` защищает от дублирования префиксов вроде `+7+7`.
- **Прокручиваемые списки и локальная адаптивность модулей (`ui/modules/*.slint`):** история звонков (`310px`), список SMS (`400px`) и контакты (`370px`) ограничены по высоте и прокручиваются внутри карточек; модули в мини-окнах реагируют на собственную ширину `root.width`; в `FluentLogBox` добавлен нижний отступ `14px`.
- **3-режимное меню ПК, мобильная нижняя панель и позиция статус-бара (`ui/main_window.slint`, `ui/modules/settings.slint`):** на ПК кнопка меню циклически переключает **Развёрнуто → Значки → Скрыто** (сохраняется в настройках); при ширине `< 768px` доступна быстрая нижняя панель (`Сеть / SMS / Звонки / USSD / Меню`) и выбор положения статус-бара (**Снизу / Сверху / Скрыт**).
- **Счётчики ошибок в Отладке, ревизия настроек и плановые бэкапы (`src/core/storage.rs`, `src/core/webdav.rs`, `src/core/sync_provider.rs`, `src/core/db.rs`):** в «Отладке» выведен баннер `Ошибок: N · Предупреждений: M` с 1-кликовой фильтрацией; в `AppSettings` (схема v8) добавлен монотонный счётчик `settings_revision` для разрешения конфликтов WebDAV; реализованы плановые полные бэкапы (`UserData/Backups/scheduled_*`, ротация 5 копий, выгрузка на WebDAV `backups/<folder>/`, кнопка «Создать бэкап сейчас»); раздел «Настройки» сгруппирован в 5 логичных карточек.

### Автовыгрузка SMS, учёт пропущенных звонков, многочастные SMS и авто-PIN SIM (декабрь 2026)
- **Автоматическая выгрузка SMS в SQLite и защита от переполнения SIM (`src/app_state/sms_offload.rs`, `src/core/storage_types.rs` v9):** при подключении каждого готового модема и по событию `+CMTI:` все сообщения из `SM` и `ME` автоматически сохраняются в SQLite и удаляются с модема/SIM (`auto_sync_sms_on_attach = true`, `delete_sms_from_modem = true` по умолчанию, с очисткой битых/недекодируемых слотов); при старте выставляется `AT+CPMS="ME","ME","ME"`, а при заполнении SIM `>= 80%` появляется предупреждающий баннер с быстрой кнопкой очистки.
- **Учёт входящих и пропущенных звонков (`src/background.rs`, `src/app_state/popups.rs`):** повторные гудки `+CLIP` фильтруются в пределах 25 с; принятые звонки сохраняются в `call_history` как `Входящий` с точной длительностью, а отклонённые или неотвеченные (`AT+CHUP`, `^CEND:`, пустой `AT+CLCC`, 45 с) — как `Пропущенный` (`00:00`, выделены красным в списке).
- **Многочастные исходящие UCS-2 SMS (`>70` символов) и кнопка «Ответить» (`src/core/pdu.rs`, `src/wiring_modem/sms.rs`):** длинные сообщения автоматически разбиваются на части по 67 UTF-16 единиц с UDH-заголовком (без разрыва суррогатных пар и эмодзи); кнопка «Ответить» на карточке SMS подставляет номер получателя и автоматически переключает активный модем на SIM-источник.
- **Бейджи/фильтры модема и переключатель в шапке (`ui/main_window.slint`, `ui/modules/sms.slint`, `ui/modules/calls.slint`):** в списках SMS и звонков отображается SIM-метка, добавлен переключатель фильтра «Все модемы / Текущий модем» и кликабельное переключение активного модема в верхней панели.
- **Номер SIM (`AT+CNUM`) и безопасный авто-PIN (`src/core/serial_session/mod.rs`, `ui/modules/settings.slint`):** при готовности SIM запрашивается и кэшируется по IMSI собственный номер (`AT+CNUM`); в «Настройках» добавлено шифруемое сохранение PIN SIM с однократной за сессию попыткой `AT+CPIN=` для защиты от блокировки PUK.

## [1.4.0] — 2026-11-28 (Этап 1: Надёжность, Single Instance, миграции, CI и лицензия)
### Добавлено и улучшено
- **Архитектура крейта (`src/lib.rs` + `src/background.rs`):** основная точка входа перенесена в `src/lib.rs` (`pub fn run()`), `src/main.rs` сокращён до тонкой обёртки, фоновый воркер модема вынесен в `src/background.rs`; удалены преждевременные заглушки `src/platform/linux/` и `src/platform/android/`.
- **Single Instance + трей (`run_event_loop_until_quit`):** добавлен именованный Win32 Mutex (с хэшем каталога `UserData`) и локальный IPC `SHOW` до открытия SQLite — второй экземпляр активирует первое окно и завершается без конфликта с БД. Цикл событий переведён на `slint::run_event_loop_until_quit()`, поддерживаются флаги `--data-dir <путь>` и `--minimized`.
- **Портативность, атомарность и защита от даунгрейда:** `settings.json` (схема v7) пишется атомарно (`temp` + `sync_all` + `rename`) с сохранением неизвестных полей (`#[serde(flatten)]`); служебные подпапки (`Excel`, `Sounds`, `Exports`, `Backups`, `Logs`) создаются по требованию; при недоступности папки для записи или более новой схеме данных включается безопасный режим «только чтение» (`mode=ro&immutable=1`) с предупреждением в UI.
- **SQLite (`db_migrations.rs`):** включены `PRAGMA foreign_keys = ON` и `PRAGMA busy_timeout = 5000`, транзакционные миграции по `PRAGMA user_version`, финализация `PRAGMA wal_checkpoint(TRUNCATE)` при выходе и консистентные снапшоты через `VACUUM INTO`.
- **Диагностика сбоев и логирование (`logging.rs`, `errors.rs`):** подключены `thiserror`, `tracing` / `tracing-subscriber` (ротация 3×1 МБ в `UserData/Logs/`), `std::panic::set_hook` с записью backtrace в `UserData/crash.log` и индикация наличия `crash.log` в Профилировщике.
- **Windows-ресурсы и мониторы:** добавлен `assets/app.manifest` (Per-Monitor DPI v2, `longPathAware`, `asInvoker`), проверка подключения мониторов (`MonitorFromPoint`) при восстановлении координат окон, явный стиль `fluent` в `build.rs` и фиксация `slint` / `slint-build = "~1.8"`.
- **Лицензия, документация и CI:** добавлены `rust-toolchain.toml`, `LICENSE` (MIT + Slint Royalty-Free), `README.md`, `BRIEF.md` и атрибуция **«Made with Slint»** в «О программе»; в `.github/workflows/build.yml` добавлены жёсткие `cargo check` и `cargo test` (6 unit-тестов), информационные `fmt`/`clippy`/`audit`, чистый `.zip` только с `.exe`, `SHA256SUMS.txt`, артефакт `Cargo.lock` и авторелиз GitHub по тегу `v*`.

## [1.3.0] — 2026-11-28
### Исправлено (сборка CI и стабильность)
- **Исправлена сборка Slint (`FluentInput.edited`):** в `ui/widgets.slint` добавлен колбэк `callback edited(string);` (проброс из `TextInput::edited`), устранивший ошибку сборки в `ui/modules/contacts.slint:58`, и подключён живой поиск при вводе также в `ui/modules/sms.slint`.
- **Устранены скрытые ошибки компиляции Rust:** исправлен вызов `poll_urc_once()` → `poll_urcs()` в `src/core/scenario_runner.rs` и форматирование лога Профилировщика (`st.format_system_log(&l)` вместо `.join("\n")` по `Vec<SystemLogRecord>`).
- **Защита от цикла привязок в `MainWindow`:** заданы явные размеры корневого `VerticalLayout` и `min-width`/`min-height` для безопасного автосворачивания бокового меню.

### Визуальная часть и UX (Windows 11 Fluent)
- **Выделение и копирование (`Ctrl+C`) из всех логов:** добавлен переиспользуемый компонент `FluentLogBox` (`ScrollView` + `TextInput { read-only: true; single-line: false; wrap: word-wrap; }`) в модулях USSD, AT-терминала, Syslog, Отладки, Профилировщика и в просмотре `CHANGELOG.md`.
- **Маскирование паролей:** `FluentInput` получил режим `password: true` (`InputType.password`) с кнопкой переключения `Пок.`/`Скр.`; применён к паролю RAS («Модем и сеть») и паролю приложения WebDAV.
- **Иконка `.exe` и окон Windows:** сгенерированы `assets/app_icon.png` и `assets/app_icon.ico`; в `build.rs` подключён `winres` для встраивания иконки в Windows-бинарник, а в `MainWindow`, `DetachedWindow` и `PopupWindow` задано `icon: @image-url("../assets/app_icon.png")`.
- **Плавные анимации Fluent и отказ от последних шрифтовых глифов:** добавлены плавные переходы `animate` на сворачивании бокового меню, `FluentToggle`, `FluentButton`, `FluentInput`, `FluentNavItem` и прогресс-баре `FluentKpiCard`; последние символы `☀`/`☾`, `☎` и `☁` заменены на векторные SVG-иконки `FluentIcon` (`"sun"`, `"moon"`, `"calls"`, `"webdav"`).
- **Адаптивность, геометрия окон и подтверждения опасных действий:** автосворачивание левого меню при ширине окна `< 768px`, сохранение/восстановление размеров и координат `MainWindow` и открепляемых окон `DetachedWindow` в `UserData/settings.json` (схема v6), а также двухкликовое подтверждение перед `AT+CFUN=1,1`, удалением контакта с SIM/SQLite и очисткой журналов.

### Технические и архитектурные улучшения
- **4-уровневое энергосбережение опроса:** фоновый цикл опроса реально переключается между `poll_active_sec`, `poll_idle_sec` (после 60 с бездействия UI), `poll_tray_sec` (при сворачивании в трей) и `poll_no_sim_sec` (без SIM) через `ModemManager::compute_poll_interval`.
- **Фильтр отправителя в SMS-фолбэке баланса:** `ScenarioStep::CheckBalance` теперь учитывает поле `sender_filter` (без учёта регистра) при поиске входящего SMS с балансом.
- **Аудиомост `cpal::SampleFormat::I16` и живая проверка `AT^CVOICE?`:** добавлена нативная поддержка 16-битных аудиопотоков микрофона и динамика наряду с `F32` (для старых/USB звуковых карт Windows), а также живое чтение статуса `AT^CVOICE?` с индикатором и кнопкой проверки в модуле «Звонки».
- **Интеграция `EventBus` и `ModemManager` с пропуском лишних перерисовок:** снимки телеметрии проходят диффинг через `ModemManager::sync_snapshots` с публикацией событий `Attached` / `Detached` / `TelemetryUpdated` / `UrcReceived` / `ScenarioProgress` / `WebDavSynced` в `EventBus`; при неизменном снимке перерисовка UI пропускается.
- **Декомпозиция монолитных файлов (регламент `AGENTS.md`):** крупные файлы `src/app_state.rs`, `src/wiring_modem.rs` и `src/wiring_tools.rs` разделены на модульные каталоги `src/app_state/`, `src/wiring_modem/` и `src/wiring_tools/`.

## [1.2.3] — 2026-11-28
### Исправлено и добавлено
- **Исправлена сборка Slint (`ui/icons.slint`):** свойство `color` компонента `FluentIcon` переименовано в `icon-color` во избежание конфликта со встроенным свойством `Rectangle.color` в Slint 1.8.
- **Пресеты колонок Excel:** добавлены встроенные пресеты (`Полный`, `Краткий`, `Только баланс`), а также сохранение, переключение и удаление пользовательских пресетов в `UserData/settings.json`.
- **SMS и Контакты:** добавлена автоподстановка имени контакта из адресной книги SQLite в списке SMS, поиске SMS и всплывающих уведомлениях, а также бейдж с числом непрочитанных сообщений на вкладке «SMS» в боковом меню.
- **Сценарии (IMSI-кэш и ожидание ответа):** добавлено кэширование собственного номера по `IMSI` в SQLite (`imsi_number_cache`) между повторными прогонами на той же SIM; в шаге «Голосовой вызов» таймлайн WAV/DTMF теперь запускается после подтверждения ответа собеседника (`AT+CLCC=0` / `^CONN:`).
- **Профилировщик и «О программе»:** добавлен **пик RAM (`PeakWorkingSetSize`)** в KPI-карточке, отчёте и анализаторе узких мест, встроенный фильтруемый журнал событий прямо на вкладке Профилировщика, дата сборки из `build.rs` и быстрая кнопка **«Собрать диагностику»** в «Настройки → О программе».
- **Резервный поиск COM-портов (`SERIALCOMM`):** добавлено Read-Only чтение ветки реестра Windows `HKLM\HARDWARE\DEVICEMAP\SERIALCOMM` в дополнение к SetupAPI/PnP.

## [1.2.2] — 2026-11-28
### Добавлено и доработано
- **Звонки и библиотека WAV:** добавлен системный диалог Windows для импорта готовых `.wav` с диска в `UserData/Sounds/` с автоматическим ресэмплингом в 8 кГц 16-бит моно (`GetOpenFileNameW`), выбор конкретного микрофона и динамика (`cpal` с сохранением в `settings.json`), а также точное определение момента ответа собеседника по `^CONN:` / `^CEND:` и живому опросу `AT+CLCC` со сбросом таймера длительности разговора и активацией `AT^DDSETEX=2`.
- **Контакты (поиск + удаление с SIM):** добавлен живой поиск по имени и номеру, отображение слота `SIM #N` и удаление контакта напрямую с SIM-карты (`AT+CPBW=<индекс>`) вместе с записью в SQLite.
- **USSD (выборочный пакетный запуск):** добавлены чекбоксы выбора отдельных сохранённых USSD-команд (`✓`) — пакетный запуск выполняет только отмеченные команды.
- **Сценарии и конструктор колонок Excel:** добавлено редактирование любого шага сценария на месте («Ред.» / «Сохранить шаг #N» / «Отмена» для всех 7 типов шагов); в конструкторе колонок Excel добавлены смена порядка (`↑`/`↓`), переименование заголовков на месте и кнопка «Сбросить колонки».
- **Настройки, оповещения и Профилировщик:** выбор собственного `.wav` оповещения SMS и рингтона звонка из `UserData/Sounds/` с регулировкой громкости (`0–100%`) и кнопками проверки, выведены поля интервалов энергосбережения (`Активный`, `Простой`, `В трее`, `Без SIM`), а в Профилировщик добавлены кнопка **«Копировать в буфер»** (UTF-16 Win32 Clipboard) и живой **«Анализатор узких мест»**.

## [1.2.1] — 2026-11-28
### Исправлено и улучшено
- **Исправлены USSD-запросы на реальных модемах Huawei E173 (`*100#` и др.):** ожидание многострочного ответа `+CUSD:` до 15 секунд с игнорированием промежуточного `OK`, автоматический откат на plain-text `AT+CUSD=1,"*100#",15` при отказе упакованного GSM-7, автообновление баланса в карточке модема и сохранение баланса между периодическими опросами.
- **Синхронизация COM-порта (`com_lock`):** фоновый опрос URC и периодическое сканирование теперь используют `try_lock()` и больше не перехватывают порт во время выполнения USSD/SMS/AT-команд.
- **Новый модуль «Отладка» (`DebugModule`):** отдельный раздел в боковом меню (доступен также через открепление `↗` и Конструктор) с живым журналом `TX / RX / URC / INFO / WARN / ERR / DIAG`, фильтрами, кнопкой **«▶ Полная диагностика»** (сводный опрос 15 AT-команд модема) и экспортом дампа в `UserData/Exports/debug_*.txt`.
- **Исправления внешнего вида Windows 11:** все «квадратики» отсутствующих глифов (`□`) заменены на векторные SVG-иконки (`ui/icons.slint`) и символ `×`; поля вывода USSD, AT-терминала, Syslog и Отладки обёрнуты в `ScrollView` с обрезкой `clip: true`; компактные квадратные кнопки `28×28` (`icon-only`), подписи «Пауза (с):» / «Повторы:» и кнопка «Очистить» в USSD, а также живой индикатор «Модемов: N» в верхней панели.
- **История изменений в программе:** в разделе «Настройки → О программе и История изменений» добавлен прокручиваемый просмотр полной истории всех версий (`CHANGELOG.md`).

## [1.2.0] — 2026-11-27
### Добавлено и доработано
- **Единое состояние `AppStore` для откреплённых окон (`↗`) и Конструктора:** все 12 модулей переведены на общий `global AppStore`; любые откреплённые окна (`DetachedWindow`) и ячейки Конструктора мгновенно получают общие данные, колбэки и переключение темы.
- **Реальная 3-колоночная сетка Конструктора (`1/3–3/3`):** включённые модули автоматически упаковываются в горизонтальные строки по 1–3 колонки рядом в соответствии с выбранной шириной (`pack_builder_rows`).
- **Редактор нескольких сценариев (7 типов шагов) и автозапуск по оператору:** создание, дублирование и удаление нескольких сценариев в `UserData/settings.json`, визуальный редактор шагов (`↑`/`↓`/`✕`) с поддержкой всех 7 типов (включая «Голосовой вызов с таймлайном WAV/DTMF», «Пауза», «Произвольный USSD», «DTMF») и одноразовый автозапуск при регистрации SIM (`AutoRunGuard` по `IMEI:IMSI`).
- **Расширенный Мультимодем:** чекбоксы выбора модемов для прогона, переименование меток модемов с сохранением в `settings.json`, выбор сценария, настройка задержки по очереди и живой прогресс-бар (`0..100%`) по каждому модему.
- **Портативный Windows RAS Dial-Up:** автоматическая генерация `UserData/rasphone.pbk` (без записи в `%APPDATA%` и реестр), поля логина/пароля и передача `/PHONEBOOK:` в `rasdial.exe`.
- **SMS (поиск, массовые действия, диагностика):** живой поиск по отправителю и тексту, чекбоксы выделения, «Выбрать все» / «Удалить выбранные», карточка диагностики `AT+CNMI?` / `AT+CPMS?` и разбор входящих отчётов доставки `+CDS:`.
- **Звонки и сеть:** прослушивание WAV на динамике ПК (`cpal`), удаление WAV прямо в UI, перезвон одним кликом (`☎`) из истории звонков и автоматическое чтение `AT^CARDLOCK?` при сканировании модема.

## [1.1.0] — 2026-11-27
### Реализовано (полная рабочая интеграция всех 12 модулей)
- **Живые COM-порты и USB Hotplug:** реальная работа с последовательными портами через `SerialSession` (`ATI`, `AT+CGSN`, `AT+CIMI`, `AT+CGMR`, `AT+CPIN?`, `AT+CSQ`, `AT+COPS?`, `AT^SYSINFO`, `AT^SYSCFG`, `AT^U2DIAG`, `AT^CARDLOCK`, `AT+CFUN=1,1`), адаптивный опрос (5с / 60с без SIM), Win32 `WM_DEVICECHANGE` Hotplug и сканирование URC (`+CLIP`, `+CMTI`).
- **Windows RAS Dial-Up:** реальное подключение и отключение через `rasdial.exe` (`CREATE_NO_WINDOW`) с сохранением APN и номера дозвона в `settings.json`.
- **SMS (PDU + SQLite + PopupWindow):** полноценный декодер GSM-7/UCS-2/8-bit/UDH multipart (`AT+CMGL=4`), отправка UCS-2 с отчётом о доставке `+CDS` (`AT+CMGS`), папки Входящие/Отправленные/Корзина, защита `sms_tombstones`, звук Windows (`MessageBeep`) и всплывающее окно поверх всех окон (`PopupWindow`).
- **Голосовые звонки и аудиомост 8 кГц PCM:** `ATD`/`ATA`/`AT+CHUP`/`AT+VTS`/`AT^CVOICE=0`/`AT^DDSETEX=2`, двусторонний аудиомост 8 кГц 16-бит моно (`cpal` + `hound`, 320 байт/20 мс), запись WAV-фраз с микрофона ПК в `UserData/Sounds/`, воспроизведение в линию, история звонков в SQLite и всплывающее окно при входящем `+CLIP`.
- **Сценарии и Excel:** исполнитель 7 типов шагов и мультимодемного пакетного запуска (параллельно / по очереди), парсинг номера и баланса, сверка (`СОВПАЛ` / `НЕ СОВПАЛ`), конструктор колонок Excel и экспорт `UserData/Excel/scenario_results.xlsx` с защитой от блокировки файла.
- **USSD, Контакты, Терминал, WebDAV, Профилировщик и Конструктор:** сохранённые USSD и пакетный запуск, SIM-контакты (`AT+CPBR`/`AT+CPBW` UCS-2) + SQLite, экспорт истории операций в CSV и системный журнал с фильтрами, асинхронный WebDAV (`tokio`), реальный CPU % Windows (`GetProcessTimes`: Total/User/Kernel/Peak) + отчёт `.txt`, сохранение всех настроек в `UserData/settings.json` и динамический Конструктор рабочего пространства с пресетами.

## [1.0.0] — 2026-11-27
### Добавлено
- Первоначальный каркас Rust + Slint UI в стиле Windows 11 Fluent Design (тёмная/светлая темы), портативное хранилище `UserData/`, системный трей (`tray-icon`), открепляемые окна и CI/CD сборка Windows x64 (`+crt-static`).
