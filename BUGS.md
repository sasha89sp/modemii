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

