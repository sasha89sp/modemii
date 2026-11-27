import React, { useRef } from 'react';
import {
  Activity,
  ArrowUpRight,
  Cloud,
  Hash,
  LayoutGrid,
  Menu,
  MessageSquare,
  Minus,
  Monitor,
  Moon,
  Phone,
  Radio,
  Server,
  Settings,
  Smartphone,
  Sun,
  Terminal,
  Users,
  X,
  Zap,
} from 'lucide-react';
import { APP_VERSION } from './web/initialState';
import { ModuleRenderer } from './web/ModuleRenderer';
import { StudioProvider, useStudio } from './web/store';
import type { ModuleId } from './web/types';

const NAV_ITEMS: { id: Exclude<ModuleId, 'builder'>; label: string; icon: React.ComponentType<{ className?: string }> }[] = [
  { id: 'dashboard', label: 'Модем и сеть', icon: Radio },
  { id: 'multimodem', label: 'Мультимодем', icon: Server },
  { id: 'sms', label: 'SMS', icon: MessageSquare },
  { id: 'ussd', label: 'USSD', icon: Hash },
  { id: 'calls', label: 'Звонки', icon: Phone },
  { id: 'scenarios', label: 'Сценарии и Excel', icon: Zap },
  { id: 'contacts', label: 'Контакты', icon: Users },
  { id: 'terminal', label: 'AT-терминал', icon: Terminal },
  { id: 'profiler', label: 'Профилировщик', icon: Activity },
  { id: 'webdav', label: 'WebDAV', icon: Cloud },
  { id: 'settings', label: 'Настройки', icon: Settings },
];

function StudioShell() {
  const {
    theme,
    toggleTheme,
    deviceMode,
    setDeviceMode,
    activeTab,
    setActiveTab,
    sidebarCollapsed,
    setSidebarCollapsed,
    mobileDrawerOpen,
    setMobileDrawerOpen,
    minimizedToTray,
    setMinimizedToTray,
    builderFullscreen,
    activeModem,
    modems,
    activeScenarioStatus,
    webdav,
    settings,
    detachedWindows,
    openDetachedWindow,
    closeDetachedWindow,
    focusDetachedWindow,
    moveDetachedWindow,
    incomingCallPopup,
    setIncomingCallPopup,
    incomingSmsPopup,
    setIncomingSmsPopup,
    startOrHangupCall,
    toastMessage,
    notify,
  } = useStudio();

  const dragRef = useRef<{ id: ModuleId; startX: number; startY: number; origX: number; origY: number } | null>(null);
  const isMobile = deviceMode === 'mobile';

  const onDragStart = (e: React.MouseEvent, id: ModuleId, origX: number, origY: number) => {
    focusDetachedWindow(id);
    dragRef.current = { id, startX: e.clientX, startY: e.clientY, origX, origY };

    const handleMove = (mv: MouseEvent) => {
      if (!dragRef.current) return;
      const dx = mv.clientX - dragRef.current.startX;
      const dy = mv.clientY - dragRef.current.startY;
      moveDetachedWindow(dragRef.current.id, dragRef.current.origX + dx, dragRef.current.origY + dy);
    };

    const handleUp = () => {
      dragRef.current = null;
      window.removeEventListener('mousemove', handleMove);
      window.removeEventListener('mouseup', handleUp);
    };

    window.addEventListener('mousemove', handleMove);
    window.addEventListener('mouseup', handleUp);
  };

  const handleCloseMain = () => {
    if (settings.minimizeToTray) {
      setMinimizedToTray(true);
    } else {
      notify('Сворачивание в трей отключено в Настройках');
    }
  };

  return (
    <div
      className={`h-screen w-screen overflow-hidden flex items-center justify-center bg-[#d8d8d8] dark:bg-[#111111] text-neutral-900 dark:text-neutral-100 ${
        isMobile ? 'p-3' : ''
      }`}
    >
      {/* Main Desktop / Android Shell */}
      <div
        className={`relative flex flex-col bg-[#f3f3f3] dark:bg-[#1c1c1c] overflow-hidden shadow-2xl transition-all duration-200 ${
          isMobile
            ? 'w-[390px] max-w-full h-full max-h-[820px] rounded-[28px] border-[6px] border-neutral-800'
            : 'w-full h-full'
        }`}
      >
        {/* Windows 11 Fluent Title Bar */}
        <header className="h-11 shrink-0 bg-[#fbfbfb] dark:bg-[#242424] border-b border-[#e5e5e5] dark:border-[#383838] px-3 flex items-center justify-between gap-4 select-none">
          <div className="flex items-center gap-2.5 min-w-0">
            <button
              type="button"
              onClick={() => (isMobile ? setMobileDrawerOpen((v) => !v) : setSidebarCollapsed((v) => !v))}
              aria-label="Переключить меню"
              className="w-8 h-8 rounded-md flex items-center justify-center hover:bg-neutral-200 dark:hover:bg-[#333333] shrink-0"
            >
              <Menu className="w-4 h-4" />
            </button>
            <div className="w-5 h-5 rounded bg-[#0078d4] text-white text-xs font-bold flex items-center justify-center shrink-0">
              H
            </div>
            <span className="text-xs font-semibold tracking-tight whitespace-nowrap truncate">
              Huawei E173 Studio
            </span>
          </div>

          {/* Right controls: viewport switch, theme, window minimize/close-to-tray */}
          <div className="flex items-center gap-1.5 shrink-0">
            <div className="hidden sm:flex items-center p-0.5 rounded-md bg-[#efefef] dark:bg-[#1c1c1c] border border-[#e5e5e5] dark:border-[#383838]">
              <button
                type="button"
                onClick={() => {
                  setDeviceMode('desktop');
                  setMobileDrawerOpen(false);
                }}
                title="Режим ПК (Windows 11)"
                className={`inline-flex items-center gap-1 px-2 py-1 rounded text-[11px] font-medium whitespace-nowrap ${
                  !isMobile ? 'bg-[#0078d4] text-white' : 'text-neutral-500 hover:text-neutral-900 dark:hover:text-neutral-200'
                }`}
              >
                <Monitor className="w-3.5 h-3.5" />
                <span>ПК</span>
              </button>
              <button
                type="button"
                onClick={() => {
                  setDeviceMode('mobile');
                  setMobileDrawerOpen(false);
                }}
                title="Мобильный режим (Android)"
                className={`inline-flex items-center gap-1 px-2 py-1 rounded text-[11px] font-medium whitespace-nowrap ${
                  isMobile ? 'bg-[#0078d4] text-white' : 'text-neutral-500 hover:text-neutral-900 dark:hover:text-neutral-200'
                }`}
              >
                <Smartphone className="w-3.5 h-3.5" />
                <span>Android</span>
              </button>
            </div>

            {isMobile && (
              <button
                type="button"
                onClick={() => setDeviceMode('desktop')}
                title="Вернуться в режим ПК"
                className="px-2 py-1 rounded-md text-[11px] font-medium bg-[#0078d4] text-white whitespace-nowrap"
              >
                ПК
              </button>
            )}

            <button
              type="button"
              onClick={toggleTheme}
              title="Переключить тему"
              className="w-8 h-8 rounded-md flex items-center justify-center hover:bg-neutral-200 dark:hover:bg-[#333333]"
            >
              {theme === 'dark' ? <Sun className="w-4 h-4" /> : <Moon className="w-4 h-4" />}
            </button>

            {!isMobile && (
              <>
                <button
                  type="button"
                  onClick={() => setMinimizedToTray(true)}
                  title="Свернуть в системный трей"
                  className="w-8 h-8 rounded-md flex items-center justify-center hover:bg-neutral-200 dark:hover:bg-[#333333]"
                >
                  <Minus className="w-4 h-4" />
                </button>
                <button
                  type="button"
                  onClick={handleCloseMain}
                  title="Закрыть в системный трей (фон активен)"
                  className="w-8 h-8 rounded-md flex items-center justify-center hover:bg-rose-600 hover:text-white transition-colors"
                >
                  <X className="w-4 h-4" />
                </button>
              </>
            )}
          </div>
        </header>

        {/* Body: Left Navigation Drawer + Main Workspace */}
        <div className="flex-1 flex overflow-hidden relative">
          {/* Mobile backdrop */}
          {isMobile && mobileDrawerOpen && (
            <div
              onClick={() => setMobileDrawerOpen(false)}
              className="absolute inset-0 bg-black/50 z-30"
            />
          )}

          {/* Left Navigation Drawer */}
          <aside
            className={`bg-[#fbfbfb] dark:bg-[#242424] border-r border-[#e5e5e5] dark:border-[#383838] flex flex-col justify-between z-40 transition-all duration-200 overflow-hidden ${
              isMobile
                ? `absolute top-0 bottom-0 left-0 w-60 ${mobileDrawerOpen ? 'translate-x-0' : '-translate-x-full'}`
                : activeTab === 'builder' && builderFullscreen
                ? 'w-0 border-r-0'
                : sidebarCollapsed
                ? 'w-14 shrink-0'
                : 'w-56 shrink-0'
            }`}
          >
            <nav className="flex-1 overflow-y-auto p-2 space-y-0.5">
              {NAV_ITEMS.map((item) => {
                const Icon = item.icon;
                const active = activeTab === item.id;
                return (
                  <div
                    key={item.id}
                    className={`group flex items-center justify-between rounded-md transition-colors ${
                      active
                        ? 'bg-[#0078d4]/15 text-[#0078d4] dark:text-sky-400 font-semibold'
                        : 'text-neutral-700 dark:text-neutral-300 hover:bg-neutral-200/70 dark:hover:bg-[#303030]'
                    }`}
                  >
                    <button
                      type="button"
                      onClick={() => {
                        setActiveTab(item.id);
                        setMobileDrawerOpen(false);
                      }}
                      title={item.label}
                      className="flex-1 flex items-center gap-2.5 px-2.5 py-2 text-xs text-left min-w-0"
                    >
                      <Icon className="w-4 h-4 shrink-0" />
                      {(!sidebarCollapsed || isMobile) && <span className="truncate">{item.label}</span>}
                    </button>

                    {!isMobile && !sidebarCollapsed && (
                      <button
                        type="button"
                        onClick={() => openDetachedWindow(item.id, item.label)}
                        title={`Открыть «${item.label}» в отдельном окне`}
                        className="opacity-0 group-hover:opacity-100 focus-visible:opacity-100 mr-1 w-6 h-6 rounded hover:bg-neutral-300 dark:hover:bg-[#3f3f3f] flex items-center justify-center shrink-0 transition-opacity"
                      >
                        <ArrowUpRight className="w-3.5 h-3.5" />
                      </button>
                    )}
                  </div>
                );
              })}
            </nav>

            {/* Accent Workspace Builder button */}
            <div className="p-2 border-t border-[#e5e5e5] dark:border-[#383838]">
              <div
                className={`flex items-center justify-between rounded-md transition-colors ${
                  activeTab === 'builder'
                    ? 'bg-[#0078d4] text-white'
                    : 'bg-[#0078d4]/15 text-[#0078d4] dark:text-sky-400 hover:bg-[#0078d4]/25'
                }`}
              >
                <button
                  type="button"
                  onClick={() => {
                    setActiveTab('builder');
                    setMobileDrawerOpen(false);
                  }}
                  title="Конструктор рабочего пространства"
                  className="flex-1 flex items-center gap-2.5 px-2.5 py-2 text-xs font-semibold text-left min-w-0"
                >
                  <LayoutGrid className="w-4 h-4 shrink-0" />
                  {(!sidebarCollapsed || isMobile) && <span className="truncate">Конструктор</span>}
                </button>
                {!isMobile && !sidebarCollapsed && (
                  <button
                    type="button"
                    onClick={() => openDetachedWindow('builder', 'Конструктор рабочего стола')}
                    title="Открыть Конструктор в отдельном окне"
                    className="mr-1 w-6 h-6 rounded hover:bg-black/15 flex items-center justify-center shrink-0"
                  >
                    <ArrowUpRight className="w-3.5 h-3.5" />
                  </button>
                )}
              </div>
            </div>
          </aside>

          {/* Main Content Area */}
          <main className="flex-1 overflow-y-auto p-4 bg-[#f3f3f3] dark:bg-[#1c1c1c]">
            <ModuleRenderer moduleId={activeTab} />
          </main>
        </div>

        {/* Persistent Bottom Status Bar */}
        <footer className="h-7 shrink-0 bg-[#fbfbfb] dark:bg-[#242424] border-t border-[#e5e5e5] dark:border-[#383838] px-3 flex items-center justify-between gap-3 text-[11px] text-neutral-600 dark:text-neutral-400 select-none overflow-hidden whitespace-nowrap">
          {isMobile ? (
            <>
              <div className="flex items-center gap-2 truncate font-mono tabular-nums">
                <span className="font-semibold text-neutral-900 dark:text-neutral-200">{activeModem.label}</span>
                <span>·</span>
                <span>{activeModem.signalPercent}%</span>
                <span>·</span>
                <span>{activeModem.simReady ? 'SIM OK' : 'Нет SIM'}</span>
              </div>
              <span className="font-mono">v{APP_VERSION}</span>
            </>
          ) : (
            <>
              <div className="flex items-center gap-2.5 truncate">
                <span className="font-semibold text-neutral-900 dark:text-neutral-200 font-mono tabular-nums">
                  {activeModem.label} ({activeModem.portAt}) · Модемов: {modems.length}
                </span>
                <span aria-hidden="true">·</span>
                <span className="font-mono tabular-nums">
                  {activeModem.operator} {activeModem.networkType} · {activeModem.signalPercent}% ({activeModem.signalDbm} dBm)
                </span>
                <span aria-hidden="true">·</span>
                <span className={activeModem.simReady ? 'text-emerald-600 dark:text-emerald-400' : 'text-rose-500'}>
                  {activeModem.simReady ? 'SIM READY' : 'Нет SIM'}
                </span>
                <span aria-hidden="true">·</span>
                <span>Сценарий: {activeScenarioStatus}</span>
                <span aria-hidden="true">·</span>
                <span className="text-emerald-600 dark:text-emerald-400">{webdav.status}</span>
              </div>

              <div className="flex items-center gap-2.5 shrink-0 font-mono">
                <span>Portable (UserData/)</span>
                <span aria-hidden="true">·</span>
                <span>v{APP_VERSION}</span>
              </div>
            </>
          )}
        </footer>

        {/* Detached Native-Style Floating Windows Layer (Desktop only) */}
        {!isMobile && detachedWindows.length > 0 && (
          <div className="pointer-events-none absolute inset-0 z-50 overflow-hidden">
            {detachedWindows.map((win) => (
              <div
                key={win.id}
                onMouseDown={() => focusDetachedWindow(win.id)}
                style={{ left: win.x, top: win.y, width: win.w, height: win.h, zIndex: win.z }}
                className="pointer-events-auto absolute rounded-lg bg-[#f3f3f3] dark:bg-[#1c1c1c] border border-[#d4d4d4] dark:border-[#484848] shadow-2xl flex flex-col overflow-hidden resize"
              >
                <div
                  onMouseDown={(e) => onDragStart(e, win.id, win.x, win.y)}
                  className="h-9 shrink-0 bg-[#fbfbfb] dark:bg-[#242424] border-b border-[#e5e5e5] dark:border-[#383838] px-3 flex items-center justify-between cursor-move select-none"
                >
                  <span className="text-xs font-semibold truncate">
                    {win.title} · Отдельное окно
                  </span>
                  <button
                    type="button"
                    onClick={(e) => {
                      e.stopPropagation();
                      closeDetachedWindow(win.id);
                    }}
                    aria-label="Закрыть окно"
                    className="w-6 h-6 rounded hover:bg-rose-600 hover:text-white flex items-center justify-center"
                  >
                    <X className="w-3.5 h-3.5" />
                  </button>
                </div>
                <div className="flex-1 overflow-y-auto p-3">
                  <ModuleRenderer moduleId={win.id} />
                </div>
              </div>
            ))}
          </div>
        )}

        {/* Windows System Tray Overlay when main window closed via [X] */}
        {minimizedToTray && (
          <div className="absolute inset-0 z-[70] bg-neutral-950/95 flex flex-col items-center justify-center p-6 text-center text-neutral-100">
            <div className="max-w-md bg-[#242424] border border-[#383838] rounded-xl p-6 shadow-2xl space-y-4">
              <div className="w-12 h-12 mx-auto rounded-lg bg-[#0078d4]/20 border border-[#0078d4]/40 flex items-center justify-center text-[#0078d4] font-bold text-lg">
                H
              </div>
              <h2 className="text-base font-semibold">Приложение свёрнуто в системный трей</h2>
              <p className="text-xs text-neutral-400 leading-relaxed">
                Главное окно скрыто (Window::hide()). В фоне продолжают работать USB Hotplug, приём SMS (+CMTI),
                входящие звонки (+CLIP) и автосценарии в режиме энергосбережения.
              </p>
              <div className="flex flex-wrap items-center justify-center gap-2 pt-1">
                <button
                  type="button"
                  onClick={() => setMinimizedToTray(false)}
                  className="px-4 py-2 rounded-md bg-[#0078d4] hover:bg-[#1084d8] text-white text-xs font-medium"
                >
                  Показать главное окно
                </button>
                <button
                  type="button"
                  onClick={() => setIncomingCallPopup(true)}
                  className="px-3.5 py-2 rounded-md bg-[#2b2b2b] hover:bg-[#383838] border border-[#383838] text-xs"
                >
                  Тест звонка из трея
                </button>
              </div>
            </div>

            <div className="absolute bottom-0 left-0 right-0 h-10 bg-[#1f1f1f] border-t border-[#383838] px-4 flex items-center justify-between text-xs text-neutral-400">
              <span>Панель задач Windows 11</span>
              <button
                type="button"
                onClick={() => setMinimizedToTray(false)}
                className="px-3 py-1 rounded bg-[#0078d4]/25 border border-[#0078d4]/50 text-sky-300 hover:bg-[#0078d4]/40"
              >
                Huawei E173 Studio (Трей · Показать)
              </button>
            </div>
          </div>
        )}
      </div>

      {/* Floating Incoming Call & New SMS Popups (always on top, even from Tray) */}
      <div className="fixed bottom-9 right-4 z-[90] flex flex-col gap-2.5 w-80 max-w-[92vw] pointer-events-none">
        {incomingCallPopup && (
          <div className="pointer-events-auto p-3.5 rounded-lg bg-[#242424] text-neutral-100 border border-emerald-500/60 shadow-2xl space-y-2.5">
            <div className="flex items-center justify-between text-xs">
              <span className="font-semibold text-emerald-400">Входящий вызов (+CLIP)</span>
              <span className="text-neutral-400 font-mono">{activeModem.label} ({activeModem.portAt})</span>
            </div>
            <div>
              <div className="text-sm font-bold font-mono">+7 (918) 555-01-92</div>
              <div className="text-xs text-neutral-400">Аудиомост 8 кГц PCM готов (AT^DDSETEX=2)</div>
            </div>
            <div className="flex gap-1.5">
              <button
                type="button"
                onClick={() => {
                  setIncomingCallPopup(false);
                  setMinimizedToTray(false);
                  setActiveTab('calls');
                  startOrHangupCall('+7 (918) 555-01-92');
                }}
                className="flex-1 py-1.5 rounded-md bg-emerald-600 hover:bg-emerald-700 text-xs font-medium text-white"
              >
                Принять
              </button>
              <button
                type="button"
                onClick={() => notify('Рингтон приглушён')}
                className="px-2.5 py-1.5 rounded-md bg-[#333333] hover:bg-[#404040] text-xs"
              >
                Тише
              </button>
              <button
                type="button"
                onClick={() => setIncomingCallPopup(false)}
                className="px-2.5 py-1.5 rounded-md bg-rose-600 hover:bg-rose-700 text-xs text-white"
              >
                Сбросить
              </button>
            </div>
          </div>
        )}

        {incomingSmsPopup && (
          <div className="pointer-events-auto p-3.5 rounded-lg bg-[#242424] text-neutral-100 border border-[#0078d4]/60 shadow-2xl space-y-2">
            <div className="flex items-center justify-between text-xs">
              <span className="font-semibold text-sky-400">Новое SMS (+CMTI)</span>
              <span className="text-neutral-400 font-mono">{activeModem.label}</span>
            </div>
            <div className="text-xs font-semibold">MTS</div>
            <div className="text-xs text-neutral-300">Поступил платёж 200.00 руб. Баланс: 650.00 руб.</div>
            <div className="flex gap-1.5 pt-0.5">
              <button
                type="button"
                onClick={() => {
                  setIncomingSmsPopup(false);
                  setMinimizedToTray(false);
                  setActiveTab('sms');
                }}
                className="flex-1 py-1.5 rounded-md bg-[#0078d4] hover:bg-[#1084d8] text-xs font-medium text-white"
              >
                Открыть SMS
              </button>
              <button
                type="button"
                onClick={() => setIncomingSmsPopup(false)}
                className="px-2.5 py-1.5 rounded-md bg-[#333333] hover:bg-[#404040] text-xs"
              >
                Прочитано
              </button>
            </div>
          </div>
        )}
      </div>

      {/* Transient Toast */}
      {toastMessage && (
        <div className="fixed bottom-10 left-1/2 -translate-x-1/2 z-[95] px-4 py-2 rounded-lg bg-[#242424] text-neutral-100 border border-[#383838] text-xs shadow-xl">
          {toastMessage}
        </div>
      )}
    </div>
  );
}

export default function App() {
  return (
    <StudioProvider>
      <StudioShell />
    </StudioProvider>
  );
}
