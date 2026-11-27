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
| `Cargo.toml` | Конфигурация Rust-крейта и зависимостей (`slint`, `rusqlite`, `rust_xlsxwriter`, и др.) |
| `build.rs` | Скрипт компиляции Slint UI (`slint-build`) |
| `.github/workflows/build.yml` | CI/CD сборка портативного Windows x64 `.exe` (`+crt-static`) и Linux check |

## Слой Core (`src/core/` — чистый Rust)
| Файл | Назначение |
| --- | --- |
| `src/main.rs` | Точка входа, инициализация `UserData/`, миграции, `ModemManager`, запуск Slint UI |
| `src/core/mod.rs` | Экспорт подмодулей ядра |
| `src/core/events.rs` | Шина событий `EventBus` и типы событий (`ModemEvent`, `UrcEvent`) |
| `src/core/storage.rs` | Портативное хранилище `UserData/`, ротация бэкапов (3 копии), загрузка/миграция `settings.json` |
| `src/core/at_parser.rs` | Парсер AT-ответов, URC-диспетчер (`+CMTI`, `+CLIP`, `^CONN`, `+CUSD`, `^RSSI`), приоритетная очередь |
| `src/core/modem_manager.rs` | `ModemManager`, `ModemInstance`, мультимодем, энергосбережение и пропуск лишних UI-обновлений |
| `src/core/pdu.rs` | PDU-кодек (GSM-7, UCS-2, 8-bit, склейка UDH multipart, кодирование USSD DCS 15/72) |
| `src/core/scenarios.rs` | Движок пошаговых (7 типов шагов) и групповых сценариев, автозапуск по оператору |
| `src/core/db.rs` | Слой SQLite (`rusqlite` bundled), миграции, SMS + tombstones, звонки, контакты, логи |
| `src/core/excel.rs` | Генератор `scenario_results.xlsx` (`rust_xlsxwriter`), конструктор колонок, защита от блокировки |
| `src/core/audio_bridge.rs` | Потоковый аудиомост 8 кГц 16-бит моно PCM (320 байт/20 мс), ресэмплинг WAV |
| `src/core/webdav.rs` | Клиент WebDAV (Яндекс Диск, Облако Mail.ru, Custom URL) |
| `src/core/profiler.rs` | Выключаемый профилировщик подсистем, анализатор утечек, экспорт отчёта `.txt` |

## Слой Platform (`src/platform/`)
| Файл | Назначение |
| --- | --- |
| `src/platform/mod.rs` | Трейты `PlatformBackend`, `PortDiscovery`, `RasDialer`, `TrayController`, `ProcessMetricsProvider` |
| `src/platform/windows/mod.rs` | Сборка Windows-реализации `WindowsPlatform` |
| `src/platform/windows/serial_pnp.rs` | Поиск COM-портов (`SERIALCOMM` + PnP Parent ID) и приоритезация Huawei интерфейсов |
| `src/platform/windows/hotplug.rs` | Скрытое окно Win32 `WM_DEVICECHANGE` для мгновенного USB Hotplug |
| `src/platform/windows/ras.rs` | Подключение/отключение Windows RAS Dial-Up (`rasapi32`) |
| `src/platform/windows/tray.rs` | Системный трей Windows (`tray-icon`), обработка `CloseRequested` → `hide()` |
| `src/platform/windows/metrics.rs` | Метрики процесса Windows (CPU %, Working Set, Private Bytes, Handles, GDI/USER) |
| `src/platform/linux/mod.rs` | Заглушки и интерфейс для будущей сборки под Linux |
| `src/platform/android/mod.rs` | Заглушки и интерфейс для будущей сборки под Android |

## Слой Slint UI (`ui/`)
| Файл | Назначение |
| --- | --- |
| `ui/theme.slint` | Палитра Windows 11 Fluent Design (светлая/тёмная темы, радиусы 8px, типографика) |
| `ui/status_bar.slint` | Постоянный нижний статус-бар (ПК и компактный мобильный) |
| `ui/main_window.slint` | Главное адаптивное окно, левый Navigation Drawer + кнопки `↗` |
| `ui/detached_window.slint` | Оболочка открепляемого нативного окна Windows |
| `ui/workspace_builder.slint` | Конструктор рабочего пространства (3-колоночная сетка, 1/3–3/3, пресеты) |
| `ui/modules/*.slint` | 11 изолированных полноценных модулей (`network`, `multimodem`, `sms`, `ussd`, `calls`, `scenarios`, `contacts`, `terminal`, `profiler`, `webdav`, `settings`) |

## Веб-предпросмотр в Google AI Studio (`src/web/` + `src/App.tsx`)
| Файл | Назначение |
| --- | --- |
| `src/App.tsx` | Интерактивная веб-версия Huawei E173 Studio (все 12 модулей, Конструктор, открепляемые окна `↗`, трей, Android-режим) |
| `src/web/types.ts` | Типы состояния, модемов, SMS, USSD, звонков, сценариев, Excel, WebDAV и профилировщика |
| `src/web/initialState.ts` | Начальные данные и встроенные пресеты Конструктора и колонок Excel |
| `src/web/ModuleRenderer.tsx` | Единый рендерер всех модулей (Single Source of Truth для главного окна, окон `↗` и Конструктора) |
| `src/web/modules/*.tsx` | Изолированные React-компоненты модулей (`NetworkModule`, `MultimodemModule`, `SmsModule`, `UssdModule`, `CallsModule`, `ScenariosModule`, `ContactsModule`, `TerminalModule`, `ProfilerModule`, `WebDavModule`, `SettingsModule`, `WorkspaceBuilderModule`) |
