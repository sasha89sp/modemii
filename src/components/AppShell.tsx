import { useEffect, useRef, useState, type ReactNode } from 'react';
import {
  STATUS_BAR_BUTTON_META,
  type ModemDto,
  type NavTabId,
  type QuickBarPresetItem,
  type ResourceMetricsDto,
  type SidebarMode,
  type StatusBarButtonId,
  type StatusBarPos,
  type ViewportMode,
} from '../types/models';
import { NavIcon } from './Icons';

interface NavEntry {
  id: NavTabId;
  label: string;
  badge?: boolean;
}

const NAV_ITEMS: NavEntry[] = [
  { id: 'modem', label: 'Модем и сеть' },
  { id: 'multimodem', label: 'Мультимодем' },
  { id: 'sms', label: 'SMS', badge: true },
  { id: 'ussd', label: 'USSD' },
  { id: 'calls', label: 'Звонки' },
  { id: 'scenarios', label: 'Сценарии и Excel' },
  { id: 'contacts', label: 'Контакты' },
  { id: 'at', label: 'АТ-терминал' },
  { id: 'debug', label: 'Отладка' },
  { id: 'webdav', label: 'WebDAV' },
  { id: 'settings', label: 'Настройки' },
];

interface AppShellProps {
  version: string;
  activeTab: NavTabId;
  activeModem: ModemDto;
  modemsCount: number;
  unreadSms: number;
  multiRunning: boolean;
  webdavStatus: string;
  resources: ResourceMetricsDto;
  isLight: boolean;
  sidebarMode: SidebarMode;
  drawerOpen: boolean;
  mobileBottomBar: boolean;
  mobileStatusBarPos: StatusBarPos;
  statusBarButtons: StatusBarButtonId[];
  topBarPresets: QuickBarPresetItem[];
  topBarPresetIds: string[];
  topBarBusyId?: string | null;
  statusBarBusy?: { modemReset?: boolean; updating?: boolean; updateLabel?: string };
  onToggleStatusBarButton: (id: StatusBarButtonId) => void;
  onToggleTopBarPreset: (id: string) => void;
  onExecuteTopBarPreset: (id: string) => void;
  onStatusModemReset: () => void;
  onStatusAppRestart: () => void;
  onStatusCopySession: () => void;
  onStatusAutoUpdateRc: () => void;
  onToggleMenu: () => void;
  onCloseDrawer: () => void;
  onOpenDrawer: () => void;
  onSelectTab: (tab: NavTabId) => void;
  onToggleTheme: () => void;
  overlays?: ReactNode;
  children: ReactNode;
}

export function AppShell({
  version,
  activeTab,
  activeModem,
  modemsCount,
  unreadSms,
  multiRunning,
  webdavStatus,
  resources,
  isLight,
  sidebarMode,
  drawerOpen,
  mobileBottomBar,
  mobileStatusBarPos,
  statusBarButtons,
  topBarPresets,
  topBarPresetIds,
  topBarBusyId,
  statusBarBusy,
  onToggleStatusBarButton,
  onToggleTopBarPreset,
  onExecuteTopBarPreset,
  onStatusModemReset,
  onStatusAppRestart,
  onStatusCopySession,
  onStatusAutoUpdateRc,
  onToggleMenu,
  onCloseDrawer,
  onOpenDrawer,
  onSelectTab,
  onToggleTheme,
  overlays,
  children,
}: AppShellProps) {
  const [sbConfigOpen, setSbConfigOpen] = useState(false);
  const [qbConfigOpen, setQbConfigOpen] = useState(false);
  const [viewportMode, setViewportMode] = useState<ViewportMode>('desktop');
  const [shellWidth, setShellWidth] = useState<number>(() =>
    typeof window !== 'undefined' ? window.innerWidth : 1280,
  );
  const [mediumExpanded, setMediumExpanded] = useState(false);
  const shellRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    const el = shellRef.current;
    if (!el || typeof ResizeObserver === 'undefined') return;
    const ro = new ResizeObserver((entries) => {
      const w = Math.round(entries[0]?.contentRect.width ?? el.clientWidth);
      if (w > 0) setShellWidth(w);
    });
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  const isPhoneWidth = shellWidth > 0 && shellWidth < 768;
  const isMediumWidth = shellWidth >= 768 && shellWidth <= 1080;

  useEffect(() => {
    if (!isMediumWidth && mediumExpanded) {
      setMediumExpanded(false);
    }
  }, [isMediumWidth, mediumExpanded]);

  const handleMenuClick = () => {
    if (isPhoneWidth) {
      if (drawerOpen) onCloseDrawer();
      else onOpenDrawer();
      return;
    }
    if (isMediumWidth && sidebarMode === 'full') {
      setMediumExpanded((v) => !v);
      return;
    }
    onToggleMenu();
  };

  const pinnedPresets = topBarPresets.filter((item) => topBarPresetIds.includes(item.id));
  const sbClasses = ['app-sidebar'];
  if (sidebarMode === 'icons' || (isMediumWidth && sidebarMode === 'full' && !mediumExpanded)) {
    sbClasses.push('sidebar-icons');
  }
  if (mediumExpanded) sbClasses.push('sidebar-pinned-open');
  if (sidebarMode === 'hidden') sbClasses.push('sidebar-hidden');
  if (drawerOpen) sbClasses.push('drawer-open');

  const viewportSwitcherEl = (
    <div className="vp-switch" role="group" aria-label="Предпросмотр экрана">
      {([
        ['desktop', 'ПК', 'Полный экран (ПК)'],
        ['tablet', 'Планшет', 'Планшет (820 px)'],
        ['phone', 'Телефон', 'Телефон (390 px)'],
      ] as Array<[ViewportMode, string, string]>).map(([mode, label, tip]) => (
        <button
          key={mode}
          type="button"
          className={`vp-btn ${viewportMode === mode ? 'active' : ''}`}
          onClick={() => setViewportMode(mode)}
          title={tip}
        >
          {label}
        </button>
      ))}
    </div>
  );

  const statusBarEl = mobileStatusBarPos !== 'hidden' ? (
    <footer className="app-statusbar mono">
      <div className="row sb-summary">
        <span className={`led ${activeModem.online ? 'led-emerald' : 'led-rose'}`} />
        <span className="sb-summary-text" title={`${activeModem.name} (${activeModem.activePort}) · ${activeModem.operator} · ${activeModem.simState} · ${activeModem.signalPct}% · Модемов: ${modemsCount} · Сценарий: ${multiRunning ? 'Выполнение' : 'Ожидание'} · WebDAV: ${webdavStatus}`}>
          {activeModem.name} ({activeModem.activePort}) · {activeModem.operator} · {activeModem.simState} ·{' '}
          {activeModem.signalPct}% · {modemsCount} мод. · {multiRunning ? 'Выполняется' : 'Ожидание'} · WebDAV: {webdavStatus}
        </span>
      </div>

      <div className="sb-controls">
        <div className="sb-actions">
          {statusBarButtons.includes('modem_reset') && (
            <button
              className="sb-btn"
              disabled={statusBarBusy?.modemReset}
              onClick={onStatusModemReset}
              title="Перезагрузить модем (AT^RESET с откатом на AT+CFUN=1,1)"
            >
              {statusBarBusy?.modemReset ? '↻ ...' : '↻ Модем'}
            </button>
          )}
          {statusBarButtons.includes('app_restart') && (
            <button
              className="sb-btn"
              onClick={onStatusAppRestart}
              title="Полный перезапуск программы с сохранением БД"
            >
              ↻ Программа
            </button>
          )}
          {statusBarButtons.includes('copy_session') && (
            <button
              className="sb-btn"
              onClick={onStatusCopySession}
              title="Скопировать полный отчёт текущей сессии в буфер обмена"
            >
              Копир. сессию
            </button>
          )}
          {statusBarButtons.includes('update_rc') && (
            <button
              className={`sb-btn ${statusBarBusy?.updating ? 'sb-btn-accent' : ''}`}
              disabled={statusBarBusy?.updating}
              onClick={onStatusAutoUpdateRc}
              title="Автоматически проверить, скачать (SHA-256) и установить последнюю тестовую (RC) версию"
            >
              {statusBarBusy?.updating ? (statusBarBusy.updateLabel || '↓ ...') : '↓ Обновить RC'}
            </button>
          )}
          <button
            className={`sb-btn sb-btn-icon ${sbConfigOpen ? 'sb-btn-accent' : ''}`}
            onClick={() => setSbConfigOpen((v) => !v)}
            title="Настроить кнопки статус-бара"
            aria-label="Настроить кнопки статус-бара"
          >
            ⚙
          </button>

          {sbConfigOpen && (
            <div className="sb-popover">
              <div className="row-between" style={{ marginBottom: 6 }}>
                <span style={{ fontWeight: 600, fontSize: 11.5, color: 'var(--text-primary)' }}>
                  Кнопки статус-бара
                </span>
                <button className="btn btn-xs" onClick={() => setSbConfigOpen(false)}>×</button>
              </div>
              <div style={{ display: 'flex', flexDirection: 'column', gap: 5 }}>
                {STATUS_BAR_BUTTON_META.map((item) => (
                  <label key={item.id} className="row" style={{ cursor: 'pointer', fontSize: 11.5 }}>
                    <input
                      type="checkbox"
                      checked={statusBarButtons.includes(item.id)}
                      onChange={() => onToggleStatusBarButton(item.id)}
                      style={{ accentColor: 'var(--cyan)' }}
                    />
                    <span style={{ color: 'var(--text-primary)' }}>{item.label}</span>
                  </label>
                ))}
              </div>
            </div>
          )}
        </div>

        {viewportSwitcherEl}

        <div className="desktop-only" style={{ color: 'var(--text-muted)', flexShrink: 0, fontSize: 10.5 }}>
          Portable · v{version}
        </div>
      </div>
    </footer>
  ) : viewportMode !== 'desktop' ? (
    <footer className="app-statusbar mono" style={{ justifyContent: 'center' }}>
      {viewportSwitcherEl}
    </footer>
  ) : null;

  return (
    <div className={`viewport-stage vp-stage-${viewportMode}`}>
      <div ref={shellRef} className={`app-shell vp-${viewportMode}`}>
      <header className="app-header">
        <div className="row" style={{ minWidth: 0, flex: '1 1 auto' }}>
          <button className="btn btn-xs" onClick={handleMenuClick} title="Меню" style={{ padding: '5px 7px', flexShrink: 0 }}>
            <NavIcon id="menu" />
          </button>
          <span className="brand-icon">H</span>
          <span className="brand-title">
            Huawei E173 Studio{' '}
            <span className="mono brand-version">
              v{version}
            </span>
          </span>
          <button
            className={`pill ${modemsCount > 0 ? 'pill-emerald' : 'pill-amber'}`}
            style={{ cursor: 'pointer', flexShrink: 0 }}
            onClick={() => onSelectTab('multimodem')}
          >
            Модемов: {modemsCount}
          </button>
        </div>

        <div className="telemetry-strip desktop-only mono">
          <span className="tel-chip tel-chip-sec">CPU <b style={{ color: 'var(--text-primary)' }}>{resources.cpuTotalPct.toFixed(1)}%</b></span>
          <span className="tel-chip tel-chip-sec">RAM <b style={{ color: 'var(--text-primary)' }}>{Math.round(resources.ramMb)} МБ</b></span>
          <span className="tel-chip">
            <span className={`led ${activeModem.online ? 'led-emerald' : 'led-rose'}`} />
            <b style={{ color: 'var(--text-primary)' }}>{activeModem.activePort}</b>
          </span>
          <span className="tel-chip" style={{ color: activeModem.online ? 'var(--emerald-bright)' : 'var(--text-muted)' }}>
            {activeModem.id === 'none' ? '—' : `${activeModem.signalDbm} dBm`}
          </span>
          <span className="tel-chip" style={{ color: 'var(--cyan-bright)' }}>{activeModem.netType}</span>
        </div>

        <div className="row" style={{ flexShrink: 0 }}>
          <button className="btn btn-xs" onClick={onToggleTheme}>
            {isLight ? 'Тёмная' : 'Светлая'}
          </button>
        </div>
      </header>

      <div className="app-quickbar" aria-label="Быстрые пресеты">
        <div className="qb-scroll">
          {pinnedPresets.length > 0 ? (
            pinnedPresets.map((item) => {
              const busy = topBarBusyId === item.id;
              return (
                <button
                  key={item.id}
                  type="button"
                  className={`sb-btn qb-chip ${busy ? 'sb-btn-accent' : ''}`}
                  disabled={Boolean(topBarBusyId)}
                  onClick={() => onExecuteTopBarPreset(item.id)}
                  title={item.hint}
                >
                  <span className="qb-chip-ico">{busy ? '↻' : '▶'}</span>
                  <span className="qb-chip-label">{item.label}</span>
                </button>
              );
            })
          ) : (
            <span className="qb-empty">
              Закрепите частые пресеты через ⚙ справа или в Настройках
            </span>
          )}
        </div>
        <div className="qb-right">
          <button
            type="button"
            className={`sb-btn ${qbConfigOpen ? 'sb-btn-accent' : ''}`}
            onClick={() => setQbConfigOpen((v) => !v)}
            title="Настроить быстрые пресеты верхнего бара"
            aria-label="Настроить быстрые пресеты верхнего бара"
          >
            ⚙ Пресеты
          </button>
          {qbConfigOpen && (
            <div className="qb-popover">
              <div className="row-between" style={{ marginBottom: 6 }}>
                <span style={{ fontWeight: 600, fontSize: 11.5, color: 'var(--text-primary)' }}>
                  Быстрые пресеты (верхний бар)
                </span>
                <button type="button" className="btn btn-xs" onClick={() => setQbConfigOpen(false)}>×</button>
              </div>
              <div style={{ display: 'flex', flexDirection: 'column', gap: 5, maxHeight: 240, overflowY: 'auto' }}>
                {topBarPresets.length > 0 ? (
                  topBarPresets.map((item) => (
                    <label key={item.id} className="row" style={{ cursor: 'pointer', fontSize: 11.5, gap: 6 }}>
                      <input
                        type="checkbox"
                        checked={topBarPresetIds.includes(item.id)}
                        onChange={() => onToggleTopBarPreset(item.id)}
                        style={{ accentColor: 'var(--cyan)' }}
                      />
                      <span
                        className={`pill ${item.kind === 'scenario' ? 'pill-cyan' : 'pill-muted'}`}
                        style={{ fontSize: 9.5, padding: '1px 5px', flexShrink: 0 }}
                      >
                        {item.kind === 'scenario' ? 'СЦ' : 'ШАГ'}
                      </span>
                      <span
                        title={item.hint}
                        style={{ color: 'var(--text-primary)', overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}
                      >
                        {item.label}
                      </span>
                    </label>
                  ))
                ) : (
                  <span style={{ fontSize: 11, color: 'var(--text-muted)' }}>
                    Добавьте сценарии или шаги в разделе «Сценарии и Excel».
                  </span>
                )}
              </div>
            </div>
          )}
        </div>
      </div>

      {mobileStatusBarPos === 'top' && statusBarEl}

      <div className="app-body">
        {drawerOpen && <div className="drawer-backdrop" onClick={onCloseDrawer} />}

        <aside className={sbClasses.join(' ')}>
          <nav className="sidebar-nav" aria-label="Навигация">
            {NAV_ITEMS.map((item) => (
              <button
                key={item.id}
                className={`nav-item ${activeTab === item.id ? 'active' : ''}`}
                title={item.label}
                onClick={() => onSelectTab(item.id)}
              >
                <NavIcon id={item.id} />
                <span className="nav-label" style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                  {item.label}
                </span>
                {item.badge && unreadSms > 0 && <span className="nav-badge mono">{unreadSms}</span>}
              </button>
            ))}
          </nav>
          <div className="sidebar-footer">
            <button
              className={`nav-item nav-item-pinned ${activeTab === 'constructor' ? 'active' : ''}`}
              title="Конструктор"
              onClick={() => onSelectTab('constructor')}
            >
              <NavIcon id="constructor" />
              <span className="nav-label" style={{ fontWeight: 600 }}>Конструктор</span>
            </button>
          </div>
        </aside>

        <main className="main-content">{children}</main>
      </div>

      <nav className={`mobile-bottom-bar ${mobileBottomBar ? 'enabled' : ''}`} aria-label="Быстрая навигация">
        {([
          ['modem', 'Модем'],
          ['sms', 'SMS'],
          ['ussd', 'USSD'],
          ['debug', 'Логи'],
        ] as Array<[NavTabId, string]>).map(([id, label]) => (
          <button key={id} className={`mnav-btn ${activeTab === id ? 'active' : ''}`} onClick={() => onSelectTab(id)}>
            <NavIcon id={id} size={16} />
            <span>{label}</span>
            {id === 'sms' && unreadSms > 0 && (
              <span
                className="mono"
                style={{
                  position: 'absolute',
                  top: 2,
                  right: 12,
                  background: 'var(--cyan)',
                  color: '#041017',
                  fontSize: 9,
                  fontWeight: 700,
                  padding: '0 4px',
                  borderRadius: 99,
                }}
              >
                {unreadSms}
              </span>
            )}
          </button>
        ))}
        <button className="mnav-btn" onClick={onOpenDrawer}>
          <NavIcon id="menu" size={16} />
          <span>Ещё</span>
        </button>
      </nav>

      {(mobileStatusBarPos === 'bottom' || (mobileStatusBarPos === 'hidden' && viewportMode !== 'desktop')) && statusBarEl}
      {overlays}
    </div>
    </div>
  );
}
