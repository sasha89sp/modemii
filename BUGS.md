# BUGS.md — Известные особенности прошивок Huawei E173 и трекер багов

## Аппаратные особенности Huawei E173 (учтены в архитектуре)

### HW-001: Приоритет COM-интерфейсов Huawei E173
- **Проблема:** Один физический модем Huawei E173 создаёт до 3 виртуальных COM-портов (`HUAWEI Mobile Connect - 3G Modem`, `3G PC UI Interface`, `3G Application Interface`). Отправка AT-команд в `3G Modem` блокируется при активном RAS Dial-Up.
- **Решение:** В `src/platform/windows/serial_pnp.rs` порты группируются по USB `ParentIdPrefix`, после чего:
  - `PC UI Interface` назначается основным AT/URC каналом;
  - `3G Application Interface` резервируется под голосовой PCM-поток (8 кГц 16-бит моно);
  - `3G Modem` используется для Windows RAS Dial-Up.

### HW-002: Кодировки USSD (DCS 15 vs DCS 72) и ошибка `no network service`
- **Проблема:** На прошивках 11.126.x отправка USSD в текстовом виде может возвращать мусор или ошибку при несоответствии DCS. Кроме того, в режиме `PS only` USSD возвращает `+CME ERROR: 30 (no network service)`.
- **Решение:** Реализовано GSM 7-bit Packed PDU кодирование (DCS 15) с автоматическим фолбэком на UCS-2 (DCS 72), а в UI добавлены быстрые кнопки переключения `AT^SYSCFG` в режим `CS+PS`.

### HW-003: Активация голосового аудиомоста (`AT^CVOICE` и `AT^DDSETEX=2`)
- **Проблема:** Голосовой канал на E173 может быть отключён в NVRAM (`^CVOICE: 1`), а PCM-фреймы (320 байт / 20 мс) не начинают поступать до отправки `AT^DDSETEX=2` после события `^CONN:`.
- **Решение:** Добавлена проверка `AT^CVOICE?` + кнопка активации `AT^CVOICE=0`, а `AudioBridge` автоматически посылает `AT^DDSETEX=2` на URC `^CONN:`.

### HW-004: Блокировка файла `scenario_results.xlsx` процессом Microsoft Excel
- **Проблема:** Если пользователь держит `UserData/Excel/scenario_results.xlsx` открытым в Excel во время завершения сценария, Windows возвращает `SHARING_VIOLATION` (os error 32).
- **Решение:** В `src/core/excel.rs` при ошибке записи создаётся резервная копия `scenario_results_<timestamp>.xlsx` в той же папке с уведомлением пользователя о точном пути.

### HW-005: Повторная загрузка удалённых SMS с SIM-карты
- **Проблема:** Если пользователь удалил SMS навсегда в приложении, но копия осталась в памяти модема/SIM, очередная синхронизация может импортировать её повторно.
- **Решение:** Таблица `sms_tombstones` хранит SHA-256 хэш PDU всех окончательно удалённых сообщений и отфильтровывает их при `AT+CMGL=4`.

### UI-001: Односторонние границы в Slint (`Rectangle`)
- **Проблема:** В Slint элемент `Rectangle` поддерживает только общую рамку `border-width` и не поддерживает CSS-свойства `border-top-width` / `border-right-width`.
- **Решение (исправлено):** Разделители в `ui/status_bar.slint` и `ui/main_window.slint` реализованы отдельными 1px элементами `Rectangle` с `background: FluentTheme.border`.

### UI-002: Цикл привязки `compact-mobile` в `StatusBar`
- **Проблема:** Привязка `compact-mobile: root.width < 768px` вызывала цикл расчёта ширины `StatusBar -> Text.text -> VerticalLayout -> root.width`.
- **Решение (исправлено):** Для внутреннего `VerticalLayout` в `ui/status_bar.slint` заданы явные `x: 0px; y: 0px; width: 100%; height: 100%;` и `clip: true`.

### WIN-001: Импорт `GetGuiResources` в `windows-sys` 0.59
- **Проблема:** В `windows-sys` 0.59 функция `GetGuiResources` отсутствует в `Win32::UI::WindowsAndMessaging`.
- **Решение (исправлено):** В `src/platform/windows/metrics.rs` объявлен прямой `#[link(name = "user32")] extern "system"` вызов `GetGuiResources` с константами `GR_GDIOBJECTS = 0` и `GR_USEROBJECTS = 1`.

### HW-006: Промежуточный `OK` при USSD и конкуренция за COM-порт (исправлено в v1.2.1)
- **Проблема:** На реальном Huawei E173 (`COM22`, МТС) на команду `AT+CUSD=1,"AA180C3602",15` модем немедленно отвечает `OK`, а фактический ответ сети `+CUSD: ...` приходит спустя 1–4 секунды. Кроме того, фоновый опрос URC (каждые 750 мс) открывал COM-порт параллельно и перехватывал байты.
- **Решение (исправлено):** В `SerialSession::read_ussd_response` промежуточный `OK` игнорируется и чтение продолжается до полного многострочного `+CUSD:` (до 15с) с откатом на plain-text `AT+CUSD=1,"*100#",15`; добавлен общий мьютекс `com_lock` в `AppRuntime` (`try_lock()` в фоновом цикле URC/сканирования).

### UI-003: Отсутствующие Unicode-глифы (`□`) в шрифте Segoe UI на Windows (исправлено в v1.2.1 / v1.3.0)
- **Проблема:** Символы `☰`, `◈`, `✉`, `▤`, `⚙`, `✕`, `↻`, `🔊`, а также `☀`, `☾`, `☎`, `☁` могли отображаться некорректно или выбиваться из стиля Windows 11.
- **Решение (исправлено):** Все иконки переведены на векторный SVG-компонент `FluentIcon` (`ui/icons.slint`), а символы закрытия/удаления заменены на `×` (U+00D7).

### UI-004: Конфликт свойства `color` в `FluentIcon` (исправлено в v1.2.3)
- **Проблема:** В Slint 1.8 наследование `FluentIcon inherits Rectangle` запрещает объявлять свойство `in property <color> color` (`Cannot override property 'color'`).
- **Решение (исправлено):** Свойство переименовано в `icon-color` во всех файлах `ui/`.

### UI-005: Отсутствующий колбэк `edited` у `FluentInput` (исправлено в v1.3.0)
- **Проблема:** `ui/modules/contacts.slint:58` вызывал `edited(q) => { AppStore.search-contacts(q); }`, но компонент `FluentInput` в `ui/widgets.slint` не экспортировал `callback edited(string);`.
- **Решение (исправлено):** В `FluentInput` добавлен `callback edited(string);` с пробросом из `TextInput::edited => { root.edited(self.text); }`, а также режим `password: bool` (`InputType.password`).

### BUG-001: Вызовы `poll_urc_once()` и `list_system_log().join()` (исправлено в v1.3.0)
- **Проблема:** При аудите выявлены две скрытые ошибки компиляции: несуществующий метод `s.poll_urc_once()` в `src/core/scenario_runner.rs` (фактический метод — `s.poll_urcs()`) и попытка вызвать `.join("\n")` на `Vec<SystemLogRecord>` в обработчике фильтра лога Профилировщика.
- **Решение (исправлено):** Вызов в `scenario_runner.rs` переведён на `s.poll_urcs()`, а форматирование системного журнала унифицировано через `AppRuntime::format_system_log(&self, level)` в `src/app_state/sync.rs`.

### OS-001: Предупреждения Windows SmartScreen и антивирусов для неподписанного `.exe`
- **Проблема:** Портативный бинарник `HuaweiE173Studio.exe` собирается в GitHub Actions без коммерческого сертификата EV Code Signing, поэтому Windows SmartScreen или сторонние антивирусы могут выдавать предупреждение «Защита системы Windows».
- **Решение:** В CI генерируется `SHA256SUMS.txt` для проверки целостности файла; инструкция по сверке хэша (`Get-FileHash`) добавлена в `README.md`.

### UI-006: Отсутствие нативного эффекта Windows 11 Mica / Acrylic в Slint
- **Проблема:** Slint (бэкенд `winit` + рендерер `femtovg` / `software`) не предоставляет нативный кроссплатформенный API для композитных материалов Windows 11 Mica/Acrylic.
- **Решение:** Визуальный стиль Windows 11 Fluent воспроизведён через палитру `ui/theme.slint`, 8px скругления, контрастные поверхности карточек и явный стиль `fluent` в `build.rs`.

### UI-007: Вылет `Recursion detected` при открытии «Конструктора» (исправлено в v1.5.0)
- **Проблема:** По данным `UserData/crash.log` (`i-slint-core-1.8.0/properties.rs:523:9 — Recursion detected`), в `ui/workspace_builder.slint` привязка `private property <bool> is-narrow: root.width < 700px` управляла условными ветками `if !root.is-narrow` / `if root.is-narrow` внутри `ScrollView`, вызывая рекурсивный расчёт `root.width ↔ layout_info` и аварийное завершение процесса внутри `CallWindowProcW`.
- **Решение (исправлено):** В `WorkspaceBuilder` свойство переведено на входное `in property <bool> is-narrow: false` и передаётся сверху от `MainWindow` (`WorkspaceBuilder { is-narrow: root.is-narrow; }`), где ширина задаётся самим окном Windows без цикла. Дополнительно в `build.rs` увеличен стек главного потока Windows до 8 МБ (`/STACK:8388608`).

### UI-008: Пропадание векторных `Path`-иконок и подлагивание UI при `renderer-software` в Slint 1.8 (исправлено в v1.5.0)
- **Проблема:** Попытка снизить RAM переключением `slint` на программный рендерер `renderer-software` привела к двум дефектам на Windows: (1) однопоточная CPU-растеризация полноразмерного окна с анимациями/прокруткой вызывала заметные подтормаживания интерфейса; (2) программный рендерер Slint 1.8 пропускал отрисовку всех векторных `Path`-элементов (`FluentIcon` в меню и кнопка открепления `↗` отображались пустыми квадратами).
- **Решение (исправлено):** Возвращён аппаратный GPU-рендерер Slint по умолчанию (`slint = { version = "~1.8", optional = true }` → `backend-winit` + `femtovg`), обеспечивающий плавный 60 FPS интерфейс и чёткую отрисовку всех SVG `Path`-иконок. При этом сохранены безопасные оптимизации RAM без влияния на UI: ленивый `tokio` (`OnceLock`), ограничение кэша SQLite (`2 МБ`, `mmap=0`), лёгкий опрос известных COM-портов и Win32 `SetProcessWorkingSetSize` при сворачивании в трей / закрытии `DetachedWindow`.

### VOICE-001: Зависание таймера активного звонка после отбоя со стороны собеседника (исправлено в v1.5.0)
- **Проблема:** Если собеседник сбрасывал вызов раньше прихода или парсинга `^CEND:`, либо модем в этот момент отключался/возвращал пустой ответ `AT+CLCC`, `call_active_state` и PCM-аудиомост продолжали работать, а счётчик длительности разговора продолжал тикать.
- **Решение (исправлено):** В `src/background.rs` выделена единая функция `finalize_ended_call` и добавлен счётчик подряд идущих пустых ответов `AT+CLCC` (`empty_clcc_streak`): после 2 подряд пустых `AT+CLCC` (при звонке длительностью `>= 4` с или уже зафиксированном соединении), а также при пропадании модема/SIM (`>= 5` с активного вызова) аудиомост, запись и таймер автоматически завершаются, а длительность пишется в SQLite.

### UI-009: Разъехавшийся Конструктор с фантомным интервалом `spacing`, неадаптивными ячейками и безразмерными списками (исправлено в v1.5.0)
- **Проблема:** В `ui/workspace_builder.slint` условные элементы `if ...` внутри `HorizontalLayout` с `spacing > 0` создавали пустые отступы, кнопки управления переполняли строку, модули в узких ячейках ориентировались только на ширину главного окна (`FluentTheme.compact-layout`), а списки истории звонков, SMS и контактов без ограничения высоты утягивали скролл далеко вниз.
- **Решение (исправлено):** Конструктор переведён на свободные перетаскиваемые/ресайзные мини-окна (`ui/builder_window.slint`), у контейнеров со скрываемыми дочерними элементами выставлен `spacing: 0px` с отступами внутри условного блока, модули получили локальную проверку `root.width`, а списки звонков (`310px`), SMS (`400px`) и контактов (`370px`) обёрнуты в ограниченные `ScrollView`.

### HW-007: Переполнение 5-слотовой памяти SIM-карты и блокировка приёма новых SMS (исправлено в v1.5.0)
- **Проблема:** Часть SIM-карт выделяет под SMS всего 5 слотов (`SM`). При заполнении `SM` (в том числе недекодируемыми/фрагментированными слотами) оператор перестаёт доставлять новые SMS до очистки памяти.
- **Решение (исправлено):** При инициализации модема выставляется `AT+CPMS="ME","ME","ME"` (маршрутизация новых SMS в память модема), при подключении SIM и по `+CMTI:` автоматически выполняется выгрузка в SQLite со всех готовых модемов и очистка декодированных + сырых слотов (`delete_sms_from_modem = true` по умолчанию, миграция v9), а при заполнении SIM `>= 80%` отображается предупреждающий баннер.

### VOICE-002: Повторные `+CLIP` при одном звонке и потеря входящих/пропущенных в истории (исправлено в v1.5.0)
- **Проблема:** Во время одного входящего звонка модем присылает `+CLIP` на каждом гудке, а в SQLite записывались только исходящие вызовы.
- **Решение (исправлено):** В `src/background.rs` добавлена 25-секундная дедупликация `+CLIP`; при ответе вызов фиксируется как `Входящий` с длительностью, а при сбросе или таймауте (`AT+CHUP`, `^CEND:`, пустой `AT+CLCC`, 45 с) записывается в `call_history` как `Пропущенный` (`00:00`).

### CI-001: Ошибка компиляции `tauri v2.11.6` (`UnexpectedMenuKind`) при сборке Windows Tauri v2 (исправлено в v1.5.3)
- **Проблема:** На CI (`windows-latest`, `.github/workflows/build-tauri.yml`) сборка `src-tauri` падала с 9 ошибками `error[E0599]: no variant, associated function, or constant named UnexpectedMenuKind found for enum error::Error` в `tauri-2.11.6/src/menu/plugin.rs`. Корневая причина: корневой `Cargo.toml` (`huawei_e173_studio`) безусловно зависел от `tray-icon = "0.19"`, который тянул `muda 0.15` → `gtk ^0.18` → `gtk-sys ^0.18` (`links = "gtk-3"`), что конфликтовало в `Cargo.lock` с `tauri >= 2.13` (`muda ^0.22` → `gtk ^0.19` → `gtk-sys ^0.19`). В итоге Cargo откатывался на `tauri 2.11.6` (с неограниченным `tauri-macros = "^2.6.3"`), подтягивая несовместимый `tauri-macros 2.8.1`. Дополнительно в `src-tauri/Cargo.toml` для `updater/network.rs` не хватало фич `tokio/net` и `reqwest/json`.
- **Решение (исправлено):** В корневом `Cargo.toml`, `build.rs` и `src/platform/windows/mod.rs` зависимости `tray-icon` и `slint-build` переведены в опциональные под фичу `ui` (`default-features = false` при сборке `src-tauri`); в `src-tauri/Cargo.toml` зафиксированы `tauri = "^2.13.1"`, `tauri-build = "^2.8.1"`, добавлены `tokio/net` и `reqwest/json`; в `.github/workflows/build-tauri.yml` обновлён `shared-key` кэша (`win-tauri-v2-213`).

### CI-002: Ошибка `actions/setup-node@v4` (`Dependencies lock file is not found` при `cache: 'npm'`) (исправлено в v1.5.3)
- **Проблема:** В репозитории используется `bun.lock` без `package-lock.json` / `yarn.lock`, из-за чего `cache: 'npm'` в `actions/setup-node@v4` (в `.github/workflows/ci-check.yml`) прерывал сборку ошибкой `Dependencies lock file is not found`.
- **Решение (исправлено):** Опция `cache: 'npm'` удалена из `setup-node@v4`; во все джобы `.github/workflows/ci-check.yml` и `.github/workflows/build.yml` добавлено явное кэширование `node_modules` через `actions/cache@v4` по ключу `runner.os + runner.arch + hashFiles('package.json', 'bun.lock')`, а в `ci-check.yml` добавлен `Swatinem/rust-cache@v2` и `cargo check --tests` (без тяжёлой линковки). Также в `build.yml` исправлена обработка булева входа `is_prerelease == false` и ad-hoc переупаковка подписанного `.app` в macOS `.dmg`.

### CI-003: Ошибки компиляции Rust `CompressionMethod::Deflate` (E0599) и заимствование в `sms_delete` (E0502) (исправлено в v1.5.3)
- **Проблема:** При первом успешном прогоне `tauri 2.13.1` на Windows CI компилятор `rustc` выявил 2 ошибки в `huawei_e173_studio_tauri`: (1) в `src-tauri/src/updater/apply.rs:54` указан вариант `CompressionMethod::Deflate` вместо `CompressionMethod::Deflated` (`zip 2.x`); (2) в `src-tauri/src/commands/sms_ussd.rs:292` внутри `&mut g.activity.record(...)` читалось поле `g.sms_counters.tombstones_count` (`error[E0502]`).
- **Решение (исправлено):** Вариант заменён на `CompressionMethod::Deflated`, счётчик `tombstones` вынесен в локальную переменную до мутабельного заимствования `g.activity`; проверено отсутствие аналогичных конфликтов во всём `src-tauri/src/`.

### CI-004: Ошибки Linux `cargo check` (`libudev-sys`, `alsa-sys`) и отсутствие `downloaded-artifacts/` в `publish` (исправлено в v1.5.3)
- **Проблема:** (1) На Ubuntu в `ci-check.yml` и `build-linux` отсутствовали `pkg-config`, `libudev-dev` (`serialport`) и `libasound2-dev` (`cpal`); (2) в `build.yml` джоба `publish` падала с `find: 'downloaded-artifacts/': No such file or directory`, если платформенный шаг завершался без загруженных артефактов (по умолчанию `if-no-files-found: warn`).
- **Решение (исправлено):** В `ci-check.yml` и `build-linux` добавлены `pkg-config`, `libudev-dev`, `libasound2-dev`, `libxdo-dev` и `NO_STRIP=true` для AppImage; во всех `upload-artifact@v4` включено `if-no-files-found: error`; в `publish` добавлены `mkdir -p downloaded-artifacts release-staging`, `pattern: artifacts-*`, `merge-multiple: true` и проверка непустого `release-staging/`.

### CI-005: Ошибка `upload-artifact@v4` на Windows (`No files were found with the provided path`) (исправлено в v1.5.3)
- **Проблема:** При передаче многострочного списка путей с разными корнями в `actions/upload-artifact@v4` (`Multiple search paths detected`) в `build-windows` шаг падал с `No files were found`.
- **Решение (исправлено):** В `scripts/package-windows.ps1` и `scripts/verify-binaries.ps1` пути привязаны к `(Get-Location).Path`, добавлен резервный поиск `.exe`, жёсткие исключения `throw` при отсутствии/повреждении файла и формирование единой плоской папки `dist-upload/`; в `build.yml` загрузка переведена на одиночные каталоги (`dist-upload/`, `dist-linux/`, `dist-macos/`).

### UI-010: Тёмный пустой экран после запуска Windows `.exe` при 0 модемов (исправлено в v1.5.3)
- **Проблема:** При старте Tauri-приложения `AppState::new()` (`src-tauri/src/state.rs`) инициализирует пустой список `modems: []` до явного вызова `modem_scan_ports`. После `app_bootstrap` в `src/App.tsx` выражение `snap.modems.find(...) ?? snap.modems[0]` возвращало `undefined`, обращение к `activeModem.activePort` в `useCallback`/`AppShell` выбрасывало `TypeError: Cannot read properties of undefined`, и без React `ErrorBoundary` всё дерево `#root` размонтировалось до голого фона `--bg-app` (`#080c11`). Дополнительно `useEffect` начальной загрузки зависел от `refreshActivity` и перезапускал `app_bootstrap` при смене фильтров журнала в Отладке.
- **Решение (исправлено):** Добавлены канонический фолбэк `EMPTY_MODEM` (`src/types/models.ts`), нормализатор `normalizeBootstrapSnapshot` и `resolveActiveModem` (`src/api/snapshot.ts`), глобальный предохранитель `ErrorBoundary` (`src/components/ErrorBoundary.tsx` + `window.onerror`/`unhandledrejection` в `src/main.tsx`), однократный `bootstrappedRef` + отложенный автопоиск `modem_scan_ports` при старте (если `autoConnect`), синхронизация `activeModemId` при сканировании, а также пустое состояние и защита переименования в `MultimodemScreen.tsx`, `ModemScreen.tsx`, `AppShell.tsx` и `ConstructorScreen.tsx`.

### WIN-002: Тормоза при старте, блокировка UI-потока и таймауты шрифтов/PowerShell (исправлено в v1.5.4)
- **Проблема:** (1) `index.html` и CSP загружали внешние Google Fonts (таймауты без интернета или в изоляции); (2) `read_shortcut_target()` в `src/platform/windows/autostart.rs` при каждом bootstrap/диагностике запускал скрытый `powershell.exe` для чтения `.lnk`; (3) синхронные `#[tauri::command]` выполняли блокирующий COM/USB/WebDAV I/O на главном потоке Tauri, замораживая интерфейс.
- **Решение (исправлено):** Удалены внешние шрифты, чтение `.lnk` переведено на чистый Rust-поиск UTF-16LE/ASCII в памяти (<1 мс), а все блокирующие IPC-команды переведены на `async fn` + `tauri::async_runtime::spawn_blocking` с общим `com_mutex`.

### CI-006: Два одинаковых `.exe` в архиве Windows Portable (`HuaweiE173Studio.exe` и `HuaweiE173Studio-Tauri.exe`) (исправлено в v1.5.4)
- **Проблема:** `scripts/package-windows.ps1` копировал основной бинарник дважды — под каноническим именем и как `HuaweiE173Studio-Tauri.exe`.
- **Решение (исправлено):** Дублирующая копия и лишняя строка в контрольной сумме удалены; в портативном `.zip` оставлен один исполняемый файл `HuaweiE173Studio.exe`.

### RUNTIME-001: Отсутствие фонового автопоиска, автовыгрузки SMS, трея, сворачивания по `[X]` и рассинхрон Настроек в Tauri v2 (исправлено в v1.5.4)
- **Проблема:** После переноса UI на Tauri v2 фоновые сервисы (горячее подключение USB `WM_DEVICECHANGE`, автовыгрузка SMS, опрос URC `+CMTI:`/`+CLIP:`, системный трей, скрытие по `[X]`, `SingleInstance`) оставались только в замороженном Slint-слое; кроме того, `SettingsScreen.tsx` отправлял несовпадающие строковые значения для `Argon2 + ChaCha20` / `Реестр HKCU` / `Ярлык Startup`, а `activityLogger.seedInitial()` добавлял фиктивные логи поверх реальных.
- **Решение (исправлено):** В `src-tauri/src/` реализованы `tray.rs`, `worker.rs`, `diagnostics.rs`, Windows `SingleInstance` и `--minimized` в `lib.rs`, `asrx://state-sync` + `SmsSyncResultDto` в `App.tsx`, выровнены строковые значения и мгновенное сохранение в `SettingsScreen.tsx`, отключён фейковый сид внутри Tauri.

### CI-007: Ошибки компиляции `huawei_e173_studio_tauri` v1.5.4 (`serialport`, `UrcEvent`, заимствование `g.modems`) (исправлено в v1.5.4)
- **Проблема:** При сборке Windows CI (`tauri v2.13.1`) компилятор `rustc` выдал 10 ошибок: (1) `E0433` в `src-tauri/src/core_bridge/scanner.rs` — прямой вызов `serialport::available_ports()` и `SerialPortType` без зависимости `serialport` в `src-tauri/Cargo.toml`; (2) `E0599`/`E0164` в `src-tauri/src/worker.rs` — устаревшие имена вариантов `UrcEvent::NewSms`, `UrcEvent::IncomingCall` и кортежный паттерн `UrcEvent::UssdResponse(text)` вместо фактических вариантов `IncomingSms`, `CallerId` и `UssdResponse { status, text, dcs }` из `src/core/events.rs`; (3) `E0502` в `src-tauri/src/worker.rs:321-328` — чтение `g.modems` внутри мутабельного вызова `g.activity.record(...)`.
- **Решение (исправлено):** Добавлен `serialport = "4.6"` в `src-tauri/Cargo.toml` (синхронно с корневым `Cargo.toml`), в `src-tauri/src/worker.rs` обновлены паттерны `UrcEvent` и вынесены `modem_count` / `scan_level` до вызова `g.activity.record(...)`. Аудит `src-tauri/src/` подтвердил отсутствие других отсутствующих внешних крейтов и аналогичных конфликтов `E0502`.

### RUNTIME-002: Риск потери SMS при сбое SQLite и пропуск автовыгрузки при повторном подключении/смене SIM (исправлено в v1.5.5)
- **Проблема:** (1) `offload_sms_from_port` (`scanner.rs`) и `sms_sync_all` (`commands/sms_ussd.rs`) игнорировали ошибки `db.insert_sms_if_new(...)` и режим `read_only`, после чего вызывали массовое `AT+CMGD=1,4` (риск удаления несохранённых и свежих SMS, пришедших между чтением и очисткой); (2) `auto_offloaded_imeis` хранил только `imei` без `imsi`, не очищался при отключении модема и помечал модем как «выгруженный» даже при ошибке; (3) переключатель `onToggleAutoOffload` в `src/App.tsx` обновлял только React state без вызова `settingsSave`.
- **Решение (исправлено):** Введён `auto_offloaded_sessions: HashSet<(String, String)>` (`(imei, imsi)`) с `retain(...)` по активным сессиям и вставкой только при `error.is_none()`; добавлена проверка `read_only` и каждого результата `insert_sms_if_new`; очистка переведена на `delete_sms_raw_slots` (удаление строго прочитанных слотов с возвратом на `ME`); `onToggleAutoOffload` сохраняется через `tauriBridge.settingsSave(...)`.

### DEBUG-001: Кнопка «Копировать сессию» теряла логи Rust-бэкенда, а экспорт `.txt` обрезался на 500 строках (исправлено в v1.5.6)
- **Проблема:** В `src/screens/DebugScreen.tsx` кнопка «Копировать сессию» вызывала только локальный `activityLogger.formatTextBundle(...)` (клики UI без `COM_SCAN`, `PNP`, `Hotplug`, `SMS_AutoOffload`, `URC`, `Diagnostics`, паспорта среды, модемов, настроек и `crash.log`); `export_unified_bundle` в `src-tauri/src/activity.rs` вызывал `query(..., DEFAULT_PAGE_LIMIT = 500)` и отрезал ранние события длинных сессий.
- **Решение (исправлено):** В `src-tauri/src/diagnostics.rs` добавлен единый генератор `build_full_session_report` (сбор всех разделов диагностики и всех событий текущей сессии через `all_events_for_report`, сверху самые новые, без обрезки на 500 строк); добавлены IPC-команды `debug_build_session_report` и `debug_mark_f8` (глобальная горячая клавиша `F8` с точным временем до мс и привязкой к активной вкладке/модему); в `checkpoint_on_exit()` добавлена итоговая строка сессии.

### UI-011: Набор номера экранными клавишами в «Звонках» был визуально не виден (исправлено в v1.5.7)
- **Проблема:** В `src/index.css` класс `.prop-table.compact td.p-ctrl` имел фиксированную ширину `220px`, из-за чего поле `<input>` в одной строке с кнопками `Вст.`, `×` и `Позвонить` сжималось до ~40px (видно только `+786`), а нажатия клавиш дописывали цифры в конец строки за правой границей поля. Кроме того, кнопка `Вст.` жёстко вставляла тестовый номер вместо буфера обмена и не было кнопки `⌫`.
- **Решение (исправлено):** В `src/screens/CallsScreen.tsx` поле номера вынесено на всю ширину над клавиатурой с автопрокруткой вправо, добавлена `⌫`, `Вст.` читает `navigator.clipboard.readText()`, добавлен `DIAG`-лог нажатий клавиатуры.

### FREEZE-001: Вечная блокировка `com_mutex.lock()` при зависании COM-драйвера Windows и блокировка `usb_reset` (исправлено в v1.5.7)
- **Проблема:** Все COM-команды (включая аппаратный `usb_reset` через `pnputil`) брали общий `com_mutex.lock()` без таймаута; при зависании чтения/записи в драйвере Windows `usbser.sys` программа переставала выполнять любые команды и даже сброс USB, помогал только полный перезапуск.
- **Решение (исправлено):** Создан `src-tauri/src/com_guard.rs` (`acquire_com_lock` с таймаутом 5–12 с и отслеживанием команды-владельца); `usb_reset` вынесен из-под `com_mutex`; добавлен полный автоматический перезапуск `app_restart` с ожиданием освобождения `SingleInstance` (`--wait-pid`).

### PORT-001 / ALERT-001: Профиль WebView2 в `%LOCALAPPDATA%`, незапуск после обновления и отсутствие звуков уведомлений (исправлено в v1.5.8)
- **Проблема:** (1) Tauri v2 WebView2 писал кэш в `%LOCALAPPDATA%\com.huaweie173.studio\EBWebView\` вместо `UserData/`; (2) до `v1.5.7` флаг `--wait-pid` после обновления игнорировался, из-за чего новый процесс упирался в `SingleInstance` старого и закрывался; (3) `sms_sound_enabled` / `call_ringtone_enabled` сохранялись, но нигде не воспроизводились; (4) уведомления SMS зависели от JS-слушателя и только `urc_cmti`.
- **Решение (исправлено):** В `src-tauri/src/lib.rs` задаётся `WEBVIEW2_USER_DATA_FOLDER = UserData/WebView2/` (исключено из ZIP-бэкапов в `updater/apply.rs`) и пауза `650 мс` при `--wait-pid`; создан `src-tauri/src/sound.rs` (`PlaySoundW` + `MessageBeep`, `test_alert_sound`); показ desktop-уведомлений и звук перенесены в `popups::trigger_rust_popup`, вызываемый из `worker.rs` на `scan_and_sms`, `urc_cmti` и `+CLIP`.

### COM-001: Скрытая OS-причина ошибки открытия `COM22`, `UNHANDLED_REJECTION` и `v1.5.0` в отчёте Profiler (исправлено в v1.6.0)
- **Проблема:** По реальному отчёту `v1.5.8`: (1) `format!("{e}")` в `scanner.rs` скрывал корневую Windows-ошибку `anyhow` при открытии `COM22` (`Access is denied` / `os error 5` и т.п.); (2) после `usb_reset` не запускался forced `rescan_flag`, а `worker.rs` пропускал `PNP`-логи при неизменном списке модемов; (3) `onPowerAction` без `try/catch` дублировал ошибку как `UNHANDLED_REJECTION`; (4) `Profiler` печатал `v1.5.0` из корневого `Cargo.toml`.
- **Решение (исправлено):** Добавлен `format_serial_error` (`{e:#}` + подсказка для `os error 5`), автоперескан через `3 с` после `usb_reset`, сравнение `diag_changed` в `worker.rs`, `try/catch` на `onPowerAction`, `build_diagnostic_report_versioned(..., APP_VERSION)` и глобальный логгер кликов `UI` в `src/main.tsx`.

### USB-001: Ложный успех `pnputil` в «Сброс USB» и игнорирование ответов `CFUN` / `AT^RESET` (исправлено в v1.6.1)
- **Проблема:** В `src/platform/windows/serial_pnp.rs` `restart_huawei_usb_device` делал `pnputil.exe /restart-device $id | Out-Null` и всегда возвращал `exit 0`; в `src-tauri/src/commands/modem.rs` команды `AT+CFUN=0/1` и `AT^RESET` игнорировали `ERROR`/пустой ответ, не имели отката на `AT+CFUN=1,1` и не запускали автопересканирование.
- **Решение (исправлено):** Сохраняются и возвращаются реальный `$LASTEXITCODE` и текст вывода `pnputil`; `cfun` и `reset` проверяют ответы модема, добавлен откат `AT^RESET → AT+CFUN=1,1` и отложенный `rescan_flag` (`3 с` / `6 с`).

### CI-008: `E0433` (`anyhow` не в `src-tauri/Cargo.toml`) и 2 предупреждения в `src-tauri/src/lib.rs` (исправлено в v1.6.2)
- **Проблема:** `format_serial_error(err: &anyhow::Error)` в `src-tauri/src/core_bridge/scanner.rs` напрямую ссылалась на `anyhow`, отсутствующий в зависимостях `src-tauri/Cargo.toml`; в `src-tauri/src/lib.rs` на Linux выдавались `unused_imports` (`PathBuf`) и `unused_mut` (`|mut g|`).
- **Решение (исправлено):** `format_serial_error` принимает `String` (вызовы передают `format!("{e:#}")`); `use std::path::PathBuf;` закрыт `#[cfg(target_os = "windows")]`; лишний `mut` удалён.






### AUDIT-001: Рассинхрон `AT^SYSCFG`, заглушки WAV/аудио/мастер-пароля и гонки USSD/CSV (исправлено в v1.6.3)
- **Проблема:** Полный статический аудит UI↔Rust выявил: (1) строки режимов сети в `ModemScreen.tsx` (`Приоритет 3G`, `Только 3G`, `Только 2G GSM`) не совпадали с `modem.rs` (`Только 2G (GSM)`, `Только 3G (WCDMA)`) — все нажатия отправляли `AT^SYSCFG=2,2,3FFFFFFF,2,4`; (2) 6 кнопок в `CallsScreen.tsx` (`AT^CVOICE=0`, `Обн.`, `Импорт .wav`, `Обновить`, `Прослушать`, `▶ В линию`) и `Применить` мастер-пароля были toast-заглушками; (3) `onRunBatch` USSD игнорировал `pauseSec`, чекбоксы не сохранялись, `CUSD=2` сводился к `DCS 15`, каталог МТС/МегаФон и CSV-импорт шли параллельно; (4) `excel_save_columns` игнорировал `_presets`, а переключение пресета перезаписывало его текущими колонками; (5) `call_dial` игнорировал `ERROR`/`NO CARRIER` ответа `ATD`; (6) десятки колбэков в `App.tsx` не имели `try/catch`.
- **Решение (исправлено в v1.6.3):** Выровнены команды `AT^SYSCFG`, добавлены 9 реальных IPC-команд (`call_set_cvoice_zero`, `call_list_audio_devices`, `call_set_audio_device`, `call_wav_list`, `call_wav_import`, `call_wav_play`, `call_wav_inject`, `ussd_toggle_preset`, `settings_set_master_password`), добавлены `excel_preset_cols` и `scenario_names` в `BootstrapSnapshotDto`, все колбэки `App.tsx` обёрнуты в `try/catch`.

### CI-009: Конфликт заимствования `E0502` в `settings_set_master_password` (исправлено в v1.6.8)
- **Проблема:** `for candidate in [g.settings.sim_pin_obf.as_str(), ...]` удерживал неизменяемую ссылку на `g` во время вызова `g.activity.record(...)` (`&mut self`) внутри тела цикла.
- **Решение (исправлено в v1.6.8):** Первый `argon2:` секрет извлекается в owned `Option<String>` до валидации и записи в `g.activity`.

### SCENARIO-001: Тихая подмена 3 типов шагов на `DTMF`, отсутствие CRUD/прогресса/Стоп (исправлено в v1.6.8)
- **Проблема:** `dto_to_scenario_steps` ожидал `'USSD'`/`'SMS'`/`'Звонок'`, а UI слал `'Произв. USSD'`/`'Отпр. SMS'`/`'Звонок+WAV/DTMF'` — всё падало в `SendDtmf`. Также отсутствовали переключатель/CRUD нескольких сценариев, редактирование шага на месте, `ProgressCallback` и `stop_flag`.
- **Решение (исправлено в v1.6.8):** Маппинг выровнен со всеми 7 названиями UI (с алиасами для старых данных), добавлены `scenario_select`/`create`/`duplicate`/`delete`/`stop`, `scenario_stop_flag`, событие `asrx://scenario-progress` и логирование каждого шага в `Отладка`.

### UI-012: Обрезка заголовка desktop-уведомления SMS в прозрачном окне `popups` (исправлено в v1.6.9)
- **Проблема:** Фиксированная формула высоты `len * 132 + 16` в `popups.rs` не учитывала реальную высоту многострочного тела SMS и кнопки «Открыть SMS»; из-за `flex-direction: column-reverse` верх карточки с заголовком выталкивался выше `y=0` и обрезался.
- **Решение (исправлено в v1.6.9):** Увеличен стартовый расчёт высоты (`148 + extra_lines * 18`), добавлена команда `popup_resize` (окно подгоняется под фактический `scrollHeight` после рендера в `PopupOverlayApp.tsx`), заданы `flex-shrink: 0` и `max-height: 92px; overflow-y: auto` для тела SMS, а также подтягивается тема оформления.

### UI-013: Схлопывание телефонной клавиатуры 3×4 в 1 колонку в узком окне (исправлено в v1.7.1)
- **Проблема:** Клавиатура `CallsScreen.tsx` использовала `.argus-grid.grid-3`, а в `@container miniwin (max-width: 700px)` и `@media (max-width: 767px)` правило `.grid-3` сбрасывало сетку в `1` колонку (`12` гигантских кнопок одна под другой).
- **Решение (исправлено в v1.7.1):** Введён отдельный класс `.dialpad-grid` (`repeat(3, minmax(0, 1fr))`), сохраняющий 3×4 на любой ширине.

### SMS-001: Ошибка `Не удалось открыть COM-порт COM22` при URC `+CMTI` (исправлено в v1.7.1)
- **Проблема:** В живом логе `v1.6.8` (`00:50:17`) `poll_active_modem_urcs` вызывал `offload_sms_from_port(&port, ...)` пока `SerialSession` (`sess`) ещё удерживал эксклюзивный хэндл `COM22`.
- **Решение (исправлено в v1.7.1):** Добавлены `drop(sess)` и пауза `80 мс` перед вызовом `offload_sms_from_port`. Попутно `diag_changed` в `worker.rs` переведён на `(port, status)`, чтобы колебания сигнала `%` не засоряли журнал каждые 5 секунд.

### FREEZE-002: Подвисание при изменении размера окна (исправлено в v1.7.3)
- **Проблема:** Обработчик `WindowEvent::Resized | Moved` в `src-tauri/src/lib.rs` брал блокирующий `st.inner.lock()` прямо на UI-потоке Windows и вызывал `window.inner_size()` / `window.outer_position()` внутри мьютекса. Когда фоновый воркер удерживал `st.inner` на 50–200 мс во время `WM_SIZE`, окно замирало. Дополнительно в `ConstructorScreen.tsx` `onMove` обновлял React state на каждый сырой пиксель без `requestAnimationFrame`, а `onUp` вызывал `onChangeState` внутри updater-функции `setInteraction`.
- **Решение (исправлено в v1.7.3):** События `Resized(new_size)` и `Moved(new_pos)` разделены, Win32-запросы убраны из-под мьютекса, `lock()` заменён на неблокирующий `try_lock()`. В `ConstructorScreen.tsx` добавлены `requestAnimationFrame` throttling, вынос `onChangeState` из updater-а и `will-change` в CSS.

### UPD-001: Кнопка «↓ Обновить RC» в статус-баре не видела новые тестовые сборки (исправлено в v1.7.4)
- **Проблема:** `scripts/get-version.js` публикует CI-теги формата `v1.7.3.65` с заголовком `Huawei E173 Studio v1.7.3 (Build 65)`. Парсер `extract_build_number` в `src-tauri/src/updater/mod.rs` искал только `+`, `-`, `#` и возвращал `0`, `parse_semver` отбрасывал 4-й сегмент, `is_tag_prerelease` не распознавал 4-сегментный тег при откате на Atom Feed, а `is_newer_release` требовал `current_build > 0` и всегда возвращал `false` для одного SemVer. Также GitHub API запрашивался с `per_page=50`.
- **Решение (исправлено в v1.7.4):** Добавлен разбор 4-сегментного тега `vX.Y.Z.N` и `(Build N)`, распознавание 4-сегментных тегов как RC, `is_newer_release` сравнивает `latest_build > current_build` при `latest_build > 0`, лимит увеличен до `per_page=100`, а в `commands/updater.rs` добавлено `DIAG`/`ERR`-логирование всех этапов (проверка, бэкап, замена `.exe`).

### CI-010: Ошибки компиляции Rust `E0308` (`Some(&progress_cb)`) и `E0317` (`if let` без `;` в `automation.rs`) (исправлено в v1.7.5)
- **Проблема:** После добавления живого прогресса Мультимодема и автопересылки `v1.7.4` на CI (`Linux` и `Windows`) компилятор `rustc` выдал 2 ошибки и 1 предупреждение: (1) в `src-tauri/src/commands/modem.rs:905` в `run_batch_and_export(...)` передан `Some(&progress_cb)` вместо owned `Some(progress_cb)` (`ProgressCallback = Arc<...>`), плюс неиспользуемый импорт `AtomicBool`; (2) в `src-tauri/src/commands/automation.rs:331` внутри `if let Ok(mut g) = inner.lock()` отсутствовала `;` после `match res { ... }`, из-за чего ветка пыталась вернуть `ActivityEventDto` без ветки `else`.
- **Решение (исправлено в v1.7.5):** В `modem.rs` удалён лишний импорт `AtomicBool` и заменён аргумент на `Some(progress_cb)`; в `automation.rs` ветки `match res` обёрнуты в блоки с `;`.

### COM-002: Сброс модема при занятости COM22 во время сценария, лог-спам RSSI и дубли событий (исправлено в v1.7.6)
- **Проблема:** По реальному отчёту сессии `v1.7.5`: (1) `scenario_run` удерживал только `port_locks` на `COM22`, а фоновый `worker::run_scan_and_sync` (`01:41:41`) брал `com_mutex` без проверки `port_locks` и пытался открыть `COM22`, получал `Требуемый ресурс занят`, обнулял `g.modems`, сбрасывал `auto_offloaded_sessions` и уходил в 60-секундный сон `NoSim`, из-за чего звонок в `01:42:38` падал с `ERR Нет активного COM-порта для вызова`; (2) `worker.rs` сравнивал волатильный `signal_pct` (`35%↔48%`) в `modems_changed`, заспамливая журнал 8 строками `PNP`/`COM_SCAN` каждые 5–15 с; (3) fast-poll `KNOWN_{imei}` маркировался как `Manual` вместо `FastPoll`; (4) успешные IPC-команды дублировались и в `activityLogger.track`, и в Rust `g.activity.record`.
- **Решение (исправлено в v1.7.6):** `scan_huawei_ports_with_locks` / `scan_huawei_ports_fast_with_locks` проверяют `PortLockRegistry` (занятый порт помечается `Занят операцией` в `busy_ports`, модем сохраняется в `g.modems` без ухода в `NoSim`), все COM-команды унифицированы на порядок `com_mutex -> port_locks`, `worker.rs` отделил `ui_modems_changed` от `topology_changed`, добавлена метка `FastPoll`, а в `activityLogger.track` добавлен флаг `backendLogged`.

### CI-011: Ошибка компиляции Rust `E0382` в `modem_unlock_sim` (`rescan_flag` после move) (исправлено в v1.7.8)
- **Проблема:** В `src-tauri/src/commands/modem.rs:731` после `spawn_blocking(move || ...)` повторно вызывался `rescan_flag.store(true, Ordering::SeqCst)`, хотя `Arc` `rescan_flag` уже был перемещён внутрь замыкания и выставлен в `true` на строке 725.
- **Решение (исправлено в v1.7.8):** Удалён дублирующий вызов `rescan_flag.store(true, Ordering::SeqCst)` на строке 731.

### SCEN-001: Кэшированный `modem.balance` блокировал обновление `balance_start` в сценарии (исправлено в v1.8.0)
- **Проблема:** В `src/core/scenario_runner.rs` переменная `balance_start` заранее заполнялась из кэша `modem.balance`, а первый явный шаг `CheckBalance` (и `DetectOwnNumber` с `parse_balance_too`) писал в `balance_start` только при `balance_start.is_none()`. Из-за этого разница баланса до/после звонка могла считаться относительно устаревшего значения. Кроме того, пауза была ограничена `30 с`, ожидание SMS с балансом — `10 с`, и оба сна не прерывались по `stop_flag`.
- **Решение (исправлено в v1.8.0):** Добавлен флаг `balance_start_from_step` (первый явный замер всегда перезаписывает кэшированный `balance_start`), введён прерываемый сон `sleep_interruptible` (шаг 500 мс), лимит `Pause` поднят до `600 с`, ожидания SMS в `CheckBalance` — до `60 с`, длительности звонка — до `1800 с` (30 мин).

### CI-012: Ошибка компиляции Rust `E0283` в `call_run_voice_preset` (`.into()` без явного типа ошибки) (исправлено в v1.8.1)
- **Проблема:** В `src-tauri/src/commands/calls.rs:760` внутри `spawn_blocking(move || { ... })` возвращался `Err("Нет активного COM-порта для голосового вызова".into())`, при этом тип ошибки замыкания не был задан явно, и `rustc` не мог выбрать целевой тип `From<&str>` из-за конфликта реализаций в `bytes`/`reqwest`.
- **Решение (исправлено в v1.8.1):** Указан явный тип возвращаемого значения замыкания `-> Result<ApiResult<String>, String>` и `.into()` заменён на `.to_string()`.

### CI-013: Ошибка компиляции Rust `E0308` в `sms_forwarder.rs` (`Option<Database>` вместо `Option<Arc<Database>>`) (исправлено в v1.8.5)
- **Проблема:** На Windows CI при сборке `v1.8.3` функция `db_from_app` (`src-tauri/src/sms_forwarder.rs:196`) возвращала `Some(g.db.clone())` при объявленном типе `Option<Database>`, хотя `g.db` имеет тип `Arc<Database>`.
- **Решение (исправлено в v1.8.5):** Импортирован `std::sync::Arc`, возвращаемый тип `db_from_app` изменён на `Option<Arc<Database>>`. Заодно в `src-tauri/src/core_bridge/scenario_meta.rs` вынесен `fallback_id` для исключения временного заимствования `&p_idx.to_string()`.

### CI-014: Ошибки компиляции Rust `E0308` (`HashMap` vs `serde_json::Map` в `scenario_meta.rs`) и `E0428` (дубликат `default_true` в `dto.rs`) (исправлено в v1.8.6)
- **Проблема:** (1) Поле `AppSettings::extra` имеет тип `HashMap<String, serde_json::Value>`, а функции `src-tauri/src/core_bridge/scenario_meta.rs` принимали `&serde_json::Map<String, Value>` / `&mut serde_json::Map<String, Value>`, что вызвало 9 ошибок `E0308` в `scenarios_excel.rs`, `modem.rs` и `state.rs`; (2) в `src-tauri/src/dto.rs` функция `fn default_true()` была объявлена дважды (строки 155 и 529, `E0428`).
- **Решение (исправлено в v1.8.6):** В `scenario_meta.rs` все параметры `extra` переведены на `&HashMap<String, Value>` / `&mut HashMap<String, Value>` (внутренний объект `scenarioStepMeta` остался `serde_json::Map`), из `dto.rs` удалён дубликат `fn default_true()`.

### COM-003: Фантомные модемы `COM3–COM6` и открытие `COM20` (Voice) / `COM21` (RAS) как AT-канала (исправлено в v2.0.4)
- **Проблема:** По логу `v2.0.2` при отключении модема или выходе ПК из сна `Fallback 1` (`src/platform/windows/serial_pnp.rs`) отдавал все обычные COM-порты системы как `pc_ui_port`, а `Fallback 2` (строка 142) возвращал `Some(port_name.clone())` в обеих ветках `if !is_voice && !is_ras`, из-за чего `COM21` (RAS) выполнял автовыгрузку SMS, а `COM20` (Voice) и `COM3` давали ошибки и таймауты.
- **Решение (исправлено в v2.0.4):** `Fallback 1` ограничен USB-портами `VID 0x12D1` (без Voice/RAS); в `Fallback 2` исправлен баг ветвления, добавлена строгая проверка имён Huawei и исключение Voice/RAS в обоих циклах.

### URC-001: Подмена `IMEI` строками `^BOOT:` / `^RSSI:` при ответе на `AT+CGSN` (исправлено в v2.0.4)
- **Проблема:** `extract_first_value` (`src/core/serial_session/parsers.rs`) пропускал только пустые строки, `OK`, `ERROR` и `AT...`, поэтому внеочередной URC Huawei (`^BOOT:52405459,...`, `^RSSI:15`) сохранялся как `IMEI`/`modem_id`.
- **Решение (исправлено в v2.0.4):** Добавлена фильтрация URC/статусных строк, строгие парсеры `parse_imei_response`/`parse_imsi_response` с валидатором `is_valid_imei`, однократный повтор `AT+CGSN` после `drain_rx()` и пропуск невалидных IMEI/IMSI в `FastPoll` и автовыгрузке SMS (`DIAG: SMS_OFFLOAD_SKIP`).

### VOICE-003 / USSD-001: Залипшая длительность `AT+CHUP` (`38251с`/`50372с`) и гонка двойного USSD со сценарием (исправлено в v2.0.4)
- **Проблема:** (1) `callSec` инкрементировался через `setInterval` пока `callActive === true`, даже после сна ПК или потери модема; (2) повторные клики «Отправить» в USSD и запуск сценария поверх `ussd_send` вызывали таймауты `COM_MUTEX` и ошибки `ERROR` / `нет ответа за 25с`.
- **Решение (исправлено в v2.0.4):** Длительность считается по `Date.now()`, статус звонка сбрасывается при отключении модема и `clcc=idle ×2`, а длительность `> 14400 с` санируется на фронте и в `calls.rs` (`DIAG: CALL_DUR_SAN`). Добавлен `ussdSendingRef` для блокировки повторного USSD и запуска сценария во время активного запроса.

### CI-015: Ошибка компиляции Rust `E0382` в `src-tauri/src/state.rs` (`db` после move) и предупреждение `decoded_this` (исправлено в v2.0.5)
- **Проблема:** В `AppState::new()` (`src-tauri/src/state.rs:280`) поле `ussd_log` обращалось к `db.list_ussd_history(100)` после перемещения `db: Arc<Database>` в `AppInnerState` на строке 246; в `src/core/serial_session/sms_ussd_sim.rs:107` переменная `decoded_this` не читалась после присваивания `true` из-за последующего `continue`.
- **Решение (исправлено в v2.0.5):** Загрузка `ussd_log` вынесена до создания `AppInnerState`, а лишний флаг `decoded_this` удалён.

### DB-001: Ложный переход SQLite в режим «только чтение» из-за `CURRENT_DB_VERSION = 5` при миграции `v6` (исправлено в v2.0.6)
- **Проблема:** В `v2.0.3` была добавлена миграция `user_version < 6` (`ussd_history`, `at_history`), но константа `CURRENT_DB_VERSION` в `src/core/db_migrations.rs` осталась `5`. На первом запуске БД обновлялась до `v6`, а на каждом следующем запуске `open_and_migrate_connection` фиксировал `6 > 5` и переводил приложение в `read_only = true`, блокируя автовыгрузку SMS (`SMS_OFFLOAD_ERR`) и сохранение настроек. Кроме того, `sms_clear_sim` не проверял `read_only` перед `AT+CMGD=1,4`.
- **Решение (исправлено в v2.0.6):** `CURRENT_DB_VERSION` повышен до `6`; в `sms_clear_sim` добавлена блокировка очистки SIM при `read_only = true` с записью `WARN: SMS_CLEAR_RO` в Единый журнал.

### PERF-001: Зависание UI в «Отладке» при переключении на «Вся история» и тяжёлой телеметрии SQLite (исправлено в v2.0.6)
- **Проблема:** При нажатии «Вся история» `activity_query` был синхронной Tauri-командой на потоке WebView2, `ActivityMonitor::query()` клонировал до 10 000 записей, `build_debug_telemetry()` каждые 1.5 с загружал полные списки SMS/звонков/контактов/прогонов вместо `COUNT`, а `refreshActivity` пересоздавался при смене `logScope`/`logLimit`, запуская перекрывающиеся запросы и теряя обновления длины массива.
- **Решение (исправлено в v2.0.6):** Добавлены SQL-счётчики `count_*`, однопроходный `ActivityMonitor::query()` со страницей `200`, `async fn` + `spawn_blocking` для `activity_query`/`activity_record`, стабильный `refreshActivity` с `activityReqSeqRef` в `App.tsx` и композитный React-ключ `${l.sessionId}-${l.seq}` в `DebugScreen.tsx`.

### HW-008: Игнорирование `AT+CFUN=1,1` при ответе `AT^RESET -> COMMAND NOT SUPPORT` и повторный спам `PNP` (исправлено в v2.0.6)
- **Проблема:** Прошивка E173 отвечает на `AT^RESET` строкой `COMMAND NOT SUPPORT` без слова `ERROR`, из-за чего `modem_power_action("reset")` не доходил до резервного `AT+CFUN=1,1`; фоновый `worker.rs` повторно печатал пассивные строки `PNP` (`Найден: В списке USB/COM хоста`) при смене состояния активного модема.
- **Решение (исправлено в v2.0.6):** Добавлена проверка `contains("NOT SUPPORT")` для фолбэка `AT+CFUN=1,1` и подавлены повторные пассивные `PNP`-логи при изменении топологии.

### SMS-005: Ложное распознавание сервисного номера `0890` как OTP-кода и устаревший `CPMS` в отчёте после автовыгрузки (исправлено в v2.0.7)
- **Проблема:** Бесключевой фолбэк `extractOtpCode()` предлагал кнопку `Копир. код: 0890` для SMS с текстом `позвоните нам: 0890`; в `scanner.rs` после очистки SIM/ME (`cleared_count > 0`) поле `cpms` оставалось со значением до удаления и попадало в `build_full_session_report` как `+CPMS: "ME",7,23`.
- **Решение (исправлено в v2.0.7):** В `src/utils/otp.ts` отфильтрованы короткие номера с ведущим `0`, годы `20xx` и числа после звонковых подсказок; в `src-tauri/src/core_bridge/scanner.rs` добавлен повторный `query_sms_diagnostics()` после успешного удаления SMS.

### UI-004: Сжатие широких таблиц, обрезка иконок в статус-баре и несимметричные кнопки SMS на уменьшенном окне ПК (`768–1080 px`) (исправлено в v2.0.7)
- **Проблема:** При ширине окна ~950–1050 px 11-колоночная таблица шагов сценария и 6–8-колоночные таблицы Отладки не перестраивались в карточки (порог был `640 px`), длинная строка WAV без пробелов с `overflowWrap: anywhere` рвала русские слова по буквам, `.sb-btn` обрезала левый край `▶`, строка поиска SMS урезала плейсхолдер, а кнопки «Прочитано» (`1/3`) и «В корзину» (`2/3`) были разной ширины.
- **Решение (исправлено в v2.0.7):** Введены автокомпактный сайдбар (`54 px` на `768–1080 px`), `.resp-table-wide` с порогом `920 px`, ранний карточный режим SMS (`780 px`), `summarizeCallTimeline`, ровная 2-колоночная сетка `.row-actions-grid`, `inline-flex` для `.sb-btn` и скрытие вторичных чипов `CPU`/`RAM` ниже `1040 px`.

