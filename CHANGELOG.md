# CHANGELOG.md — История версий Huawei E173 Studio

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
