import { useEffect, useState } from 'react';
import type {
  ActivityPageDto,
  CrashLogInfoDto,
  DebugEnvironmentDto,
  DebugPortDiagnosticDto,
  LogTag,
  ResourceMetricsDto,
  SubsystemProfileDto,
} from '../types/models';
import { activityLogger } from '../api/activityLogger';

interface DebugScreenProps {
  version: string;
  crashLog: CrashLogInfoDto;
  resources: ResourceMetricsDto;
  subsystems: SubsystemProfileDto[];
  env?: DebugEnvironmentDto | null;
  portDiagnostics?: DebugPortDiagnosticDto[];
  page: ActivityPageDto;
  scope: 'session' | 'history';
  tagFilter: LogTag;
  livePolling: boolean;
  onToggleLivePolling: () => void;
  onChangeScope: (scope: 'session' | 'history') => void;
  onChangeTag: (tag: LogTag) => void;
  onRefresh: () => void;
  onLoadMore: () => void;
  onClearSession: () => void;
  onRunFullDiag: () => void;
  onScanPorts: () => void;
  onMarkF8: () => void;
  onCopyFullSession: () => void;
  onCaptureF9: () => void;
  onExportBundle: () => void;
  onRestartApp: () => void;
  onNotify: (msg: string, variant?: 'cyan' | 'emerald' | 'amber' | 'rose') => void;
}

const FILTERS: LogTag[] = ['ALL', 'TX', 'RX', 'URC', 'MARK', 'UI', 'INFO', 'WARN', 'ERR', 'DIAG'];

const TAG_COLOR: Record<string, string> = {
  TX: 'var(--cyan-bright)',
  RX: 'var(--emerald-bright)',
  URC: 'var(--purple)',
  MARK: '#38bdf8',
  UI: '#a78bfa',
  INFO: 'var(--info-blue)',
  WARN: 'var(--amber)',
  ERR: 'var(--rose-bright)',
  DIAG: 'var(--text-muted)',
};

const fmt1 = (n: number | undefined | null) => (Number.isFinite(n) ? Number(n).toFixed(1) : '0.0');

export function DebugScreen({
  version,
  crashLog,
  resources,
  subsystems,
  env,
  portDiagnostics = [],
  page,
  scope,
  tagFilter,
  livePolling,
  onToggleLivePolling,
  onChangeScope,
  onChangeTag,
  onRefresh,
  onLoadMore,
  onClearSession,
  onRunFullDiag,
  onScanPorts,
  onMarkF8,
  onCopyFullSession,
  onCaptureF9,
  onExportBundle,
  onRestartApp,
  onNotify,
}: DebugScreenProps) {
  const [resMonEnabled, setResMonEnabled] = useState(true);
  const [lastShotNote, setLastShotNote] = useState('');

  useEffect(() => {
    const unsub = activityLogger.subscribe(() => {
      // Kept subscribed for immediate preview feedback
    });
    return unsub;
  }, []);

  const copyText = async (text: string, label: string) => {
    try {
      await navigator.clipboard.writeText(text);
      onNotify(label, 'emerald');
    } catch {
      onNotify('Буфер обмена недоступен в текущем окне', 'amber');
    }
  };

  const handleCopyScreenshot = () => {
    const note = `Метка скриншота сессии ${page.sessionId} (v${version}).`;
    setLastShotNote(note);
    onCaptureF9();
    void copyText(note, 'Метка скриншота F9 записана и скопирована');
  };

  const handleCopyReport = () => {
    const envLines = env
      ? [
          `UserData: ${env.dataDir} (readOnly=${env.readOnly})`,
          `Subsystems: tray=${env.trayReady} worker=${env.workerRunning} hotplug=${env.hotplugActive} inTray=${env.minimizedToTray}`,
          `Autostart: ${env.autostartMode} (${env.autostartDetail})`,
          `SQLite: SMS=${env.dbSmsCount} Calls=${env.dbCallsCount} Contacts=${env.dbContactsCount} Runs=${env.dbRunsCount} Tombstones=${env.dbTombstonesCount}`,
          `Last Scan: ${env.lastScanAt} (${env.lastScanMs} ms), Ports=${portDiagnostics.length}`,
        ]
      : [];
    const report = [
      `Huawei E173 Studio v${version} — Сводный отчёт диагностики`,
      `Session: ${page.sessionId}`,
      `CPU: ${fmt1(resources.cpuTotalPct)}% (peak ${fmt1(resources.cpuPeakPct)}%) · RAM: ${fmt1(resources.ramMb)} МБ (peak ${fmt1(resources.ramPeakMb)} МБ) · Handles: ${resources.handles}`,
      ...envLines,
      `Ошибок: ${page.errorCount} · Предупреждений: ${page.warnCount} · Всего записей: ${page.totalCount}`,
    ].join('\n');
    void copyText(report, 'Сводный отчёт скопирован');
  };

  return (
    <>
      <div className="card">
        <div className="card-hdr">
          <div className="row wrap">
            <span className="card-title">Отладка и Реальный монитор</span>
            <button
              className={`pill mono ${livePolling ? 'pill-emerald' : 'pill-amber'}`}
              style={{ cursor: 'pointer' }}
              onClick={onToggleLivePolling}
              title="Автоматическое обновление телеметрии каждые 1.5 сек"
            >
              {livePolling ? 'LIVE 1.5с' : 'ПАУЗА'}
            </button>
          </div>
          <div className="row wrap">
            <button
              className="btn btn-xs btn-primary"
              onClick={onCopyFullSession}
              title="Полное копирование всей сессии из Rust-бэкенда: паспорт, настройки, модемы, порты, метки F8, crash.log и все события"
            >
              Копировать всю сессию
            </button>
            <button className="btn btn-xs" onClick={onExportBundle}>Экспорт дампа (.txt)</button>
            <button
              className="btn btn-xs btn-solid-danger"
              onClick={onRestartApp}
              title="Полный перезапуск процесса с сохранением БД"
            >
              ↻ Перезапуск
            </button>
          </div>
        </div>
        <div
          className="card-body"
          style={{ padding: '7px 12px', gap: 6, borderBottom: crashLog.exists ? '1px solid var(--border-hairline)' : undefined }}
        >
          <div className="row wrap" style={{ gap: 6 }}>
            <button className="btn btn-xs btn-primary" onClick={onRunFullDiag}>▶ Полная AT-диагностика</button>
            <button className="btn btn-xs" onClick={onScanPorts}>Поиск COM сейчас</button>
            <button className="btn btn-xs" onClick={handleCopyReport}>Собрать сводную</button>
            <button
              className="btn btn-xs"
              onClick={onMarkF8}
              title="Горячая клавиша F8 — фиксирует точное время, текущую вкладку и скриншот"
            >
              F8 Метка/Скрин
            </button>
            <button
              className="btn btn-xs"
              onClick={handleCopyScreenshot}
              title="Регистрирует метку F9 и копирует метаданные (захват пикселей WebView2 ограничен)"
            >
              Метка скрина
            </button>
            <button className="btn btn-xs" onClick={onCaptureF9}>F9 Скриншот</button>
          </div>
        </div>
        {crashLog.exists && (
          <div className="card-body" style={{ padding: '8px 12px' }}>
            <div
              className="well mono"
              style={{
                padding: '7px 10px',
                borderColor: 'var(--amber-border)',
                background: 'var(--amber-bg)',
                color: 'var(--amber)',
                fontSize: 11.5,
              }}
            >
              Обнаружен crash.log ({crashLog.sizeBytes} байт): {crashLog.path} — приложите его при диагностике.
              {lastShotNote ? ` · ${lastShotNote}` : ''}
            </div>
          </div>
        )}
      </div>

      <div className="card">
        <div className="card-hdr">
          <div className="row wrap">
            <span className="card-title">
              Единый журнал событий ({scope === 'session' ? 'Текущая сессия' : 'Вся история'} · {page.totalCount})
            </span>
            <button className="pill pill-rose mono" style={{ cursor: 'pointer' }} onClick={() => onChangeTag('ERR')}>
              ERR ({page.errorCount})
            </button>
            <button className="pill pill-amber mono" style={{ cursor: 'pointer' }} onClick={() => onChangeTag('WARN')}>
              WARN ({page.warnCount})
            </button>
          </div>
          <div className="row wrap">
            <div className="seg-group">
              <button className={`seg-btn ${scope === 'session' ? 'active' : ''}`} onClick={() => onChangeScope('session')}>
                Текущая сессия
              </button>
              <button className={`seg-btn ${scope === 'history' ? 'active' : ''}`} onClick={() => onChangeScope('history')}>
                Вся история
              </button>
            </div>
            <button className="btn btn-xs" onClick={onRefresh}>Обновить</button>
            <button className="btn btn-xs btn-solid-danger" onClick={onClearSession}>Очистить</button>
          </div>
        </div>

        <div className="card-body" style={{ padding: '7px 12px', borderBottom: '1px solid var(--border-hairline)' }}>
          <div className="row wrap">
            {FILTERS.map((f) => (
              <button
                key={f}
                className={`btn btn-xs mono ${tagFilter === f ? 'btn-active' : ''}`}
                onClick={() => onChangeTag(f)}
              >
                {f}
              </button>
            ))}
          </div>
        </div>

        <div className="table-wrap" style={{ maxHeight: 380, overflowY: 'auto' }}>
          <table className="data-table mono resp-table resp-table-wide" style={{ fontSize: 11.5 }}>
            <thead>
              <tr>
                <th style={{ width: 78 }}>Время</th>
                <th style={{ width: 62 }}>Тег</th>
                <th style={{ width: 132 }}>Источник</th>
                <th style={{ width: 82 }}>Порт</th>
                <th style={{ width: 66 }} className="num">мс</th>
                <th>Событие (секреты маскированы)</th>
              </tr>
            </thead>
            <tbody>
              {page.items.length ? (
                page.items.map((l) => (
                  <tr key={`${l.sessionId}-${l.seq}`}>
                    <td className="card-sub resp-check-cell" style={{ whiteSpace: 'nowrap' }}>{l.ts}</td>
                    <td className="resp-title-cell" style={{ fontWeight: 700, color: TAG_COLOR[l.tag] ?? 'var(--text-primary)', whiteSpace: 'nowrap' }}>{l.tag}</td>
                    <td data-label="Источник" className="card-sub" style={{ whiteSpace: 'nowrap' }}>{l.source}</td>
                    <td data-label="Порт" className="card-sub" style={{ whiteSpace: 'nowrap' }}>{l.activePort || l.sourcePort || '—'}</td>
                    <td data-label="Время, мс" className="num card-sub">{l.durationMs !== null ? l.durationMs : '—'}</td>
                    <td data-label="Событие" className="resp-stack" style={{ overflowWrap: 'break-word' }}>
                      {l.errorCode && (
                        <span className="pill pill-rose mono" style={{ marginRight: 6 }}>{l.errorCode}</span>
                      )}
                      {l.message}
                    </td>
                  </tr>
                ))
              ) : (
                <tr>
                  <td colSpan={6} className="table-empty-cell">
                    Событий по текущему фильтру нет
                  </td>
                </tr>
              )}
            </tbody>
          </table>
        </div>

        {page.hasMore && (
          <div className="card-hdr" style={{ borderTop: '1px solid var(--border-card)', borderBottom: 'none' }}>
            <span className="card-sub mono">Показано {page.items.length} из {page.totalCount}</span>
            <button className="btn btn-xs btn-primary" onClick={onLoadMore}>
              Загрузить ещё (+200)
            </button>
          </div>
        )}
      </div>

      <div className="argus-grid grid-2" style={{ alignItems: 'start' }}>
        {env && (
          <div className="card">
            <div className="card-hdr">
              <span className="card-title">Паспорт среды, БД и трея</span>
              <span className="mono card-sub">
                v{env.version} · {env.os}/{env.arch} · скан {env.lastScanAt} ({env.lastScanMs} мс)
              </span>
            </div>
            <div className="card-body flush">
              <table className="prop-table kv mono" style={{ fontSize: 11.5 }}>
                <tbody>
                  <tr>
                    <td className="p-label">Папка UserData/</td>
                    <td className="p-ctrl">
                      <span style={{ overflowWrap: 'anywhere' }}>{env.dataDir}</span>{' '}
                      <span className={`pill ${env.readOnly ? 'pill-rose' : 'pill-emerald'}`} style={{ marginLeft: 6 }}>
                        {env.readOnly ? 'ТОЛЬКО ЧТЕНИЕ' : 'Запись OK'}
                      </span>
                      {env.readOnlyReason && <div className="card-sub" style={{ marginTop: 2 }}>{env.readOnlyReason}</div>}
                    </td>
                  </tr>
                  <tr>
                    <td className="p-label">Аргументы запуска</td>
                    <td className="p-ctrl" style={{ overflowWrap: 'anywhere' }}>
                      [{env.launchArgs}] · --minimized: <b>{env.startedMinimized ? 'да' : 'нет'}</b> · в трее:{' '}
                      <b>{env.minimizedToTray ? 'да' : 'нет'}</b>
                    </td>
                  </tr>
                  <tr>
                    <td className="p-label">Фоновые подсистемы</td>
                    <td className="p-ctrl">
                      <div className="ctrl-pills-wrap">
                        <span className={`pill ${env.trayReady ? 'pill-emerald' : 'pill-rose'}`}>
                          Трей: {env.trayReady ? 'OK' : 'НЕТ'}
                        </span>
                        <span className={`pill ${env.workerRunning ? 'pill-emerald' : 'pill-rose'}`}>
                          Воркер: {env.workerRunning ? 'АКТИВЕН' : 'СТОП'}
                        </span>
                        <span className={`pill ${env.hotplugActive ? 'pill-emerald' : 'pill-amber'}`}>
                          Hotplug: {env.hotplugActive ? 'WM_DEVICECHANGE' : 'Опрос'}
                        </span>
                      </div>
                    </td>
                  </tr>
                  <tr>
                    <td className="p-label">Автозапуск Windows</td>
                    <td className="p-ctrl">
                      <div>
                        <b>{env.autostartMode}</b>
                        {env.autostartNeedsRepair && (
                          <span className="pill pill-amber" style={{ marginLeft: 6 }}>ТРЕБУЕТ РЕМОНТА</span>
                        )}
                      </div>
                      <div className="card-sub" style={{ marginTop: 2 }}>{env.autostartDetail}</div>
                    </td>
                  </tr>
                  <tr>
                    <td className="p-label">Счётчики SQLite WAL</td>
                    <td className="p-ctrl">
                      SMS: <b>{env.dbSmsCount}</b> · Звонки: <b>{env.dbCallsCount}</b> · Контакты: <b>{env.dbContactsCount}</b> ·
                      Прогоны: <b>{env.dbRunsCount}</b> · Tombstones: <b>{env.dbTombstonesCount}</b>
                    </td>
                  </tr>
                </tbody>
              </table>
            </div>
          </div>
        )}

        <div className="col-stack" style={env ? undefined : { gridColumn: '1 / -1' }}>
          <div className="card">
            <div className="card-hdr">
              <span className="card-title">Монитор ресурсов Windows (CPU / RAM / Handles)</span>
              <button
                className={`switch ${resMonEnabled ? 'on' : ''}`}
                onClick={() => {
                  const next = !resMonEnabled;
                  setResMonEnabled(next);
                  if (next !== livePolling) onToggleLivePolling();
                }}
                aria-label="Монитор ресурсов Windows"
              />
            </div>
            {resMonEnabled && (
              <div className="card-body">
                <div className="argus-grid grid-3" style={{ gap: 8 }}>
                  <div className="well" style={{ padding: '9px 10px' }}>
                    <div className="card-sub">CPU (GetProcessTimes)</div>
                    <div className="mono" style={{ fontSize: 16, fontWeight: 700, margin: '2px 0' }}>
                      {fmt1(resources.cpuTotalPct)}%
                    </div>
                    <div className="mono" style={{ fontSize: 10.5, color: 'var(--emerald-bright)' }}>
                      User: {fmt1(resources.cpuUserPct)}% · Kernel: {fmt1(resources.cpuKernelPct)}% · Пик: {fmt1(resources.cpuPeakPct)}%
                    </div>
                  </div>
                  <div className="well" style={{ padding: '9px 10px' }}>
                    <div className="card-sub">RAM (Working Set / Пик)</div>
                    <div className="mono" style={{ fontSize: 16, fontWeight: 700, margin: '2px 0' }}>
                      {fmt1(resources.ramMb)} МБ
                    </div>
                    <div className="mono" style={{ fontSize: 10.5, color: 'var(--cyan-bright)' }}>
                      Private: {fmt1(resources.ramPrivateMb)} МБ · Пик: {fmt1(resources.ramPeakMb)} МБ
                    </div>
                  </div>
                  <div className="well" style={{ padding: '9px 10px' }}>
                    <div className="card-sub">Win32 Handles</div>
                    <div className="mono" style={{ fontSize: 16, fontWeight: 700, margin: '2px 0' }}>
                      {resources.handles}
                    </div>
                    <div className="mono" style={{ fontSize: 10.5, color: 'var(--amber)' }}>
                      GDI: {resources.gdiHandles} · USER: {resources.userHandles}
                    </div>
                  </div>
                </div>
              </div>
            )}
          </div>

          <div className="card">
            <div className="card-hdr">
              <span className="card-title">Профиль подсистем и узкие места (&gt;100 мс)</span>
            </div>
            <div className="table-wrap">
              <table className="data-table mono resp-table">
                <thead>
                  <tr>
                    <th>Подсистема</th>
                    <th className="num">Вызовы</th>
                    <th className="num">Среднее</th>
                    <th className="num">Макс.</th>
                    <th className="num">Доля</th>
                    <th className="num">Ошибки</th>
                  </tr>
                </thead>
                <tbody>
                  {subsystems.length ? (
                    subsystems.map((sub) => (
                      <tr key={sub.name}>
                        <td className="resp-title-cell" style={{ fontWeight: 600 }}>{sub.name}</td>
                        <td data-label="Вызовы" className="num">{sub.calls}</td>
                        <td data-label="Среднее" className="num">{fmt1(sub.avgMs)} мс</td>
                        <td data-label="Макс." className="num" style={{ color: sub.isBottleneck ? 'var(--amber)' : undefined }}>
                          {fmt1(sub.maxMs)} мс
                        </td>
                        <td data-label="Доля" className="num" style={{ color: sub.sharePct >= 50 ? 'var(--amber)' : undefined }}>
                          {sub.sharePct}%
                        </td>
                        <td data-label="Ошибки" className="num">{sub.errors}</td>
                      </tr>
                    ))
                  ) : (
                    <tr>
                      <td colSpan={6} className="table-empty-cell">
                        Ожидание замеров подсистем (COM / AT / USSD / SMS)
                      </td>
                    </tr>
                  )}
                </tbody>
              </table>
            </div>
          </div>
        </div>
      </div>

      <div className="card">
        <div className="card-hdr">
          <span className="card-title">Трассировка COM-портов и USB PnP ({portDiagnostics.length})</span>
          <button className="btn btn-xs" onClick={onScanPorts}>Пересканировать порты</button>
        </div>
        <div className="table-wrap" style={{ maxHeight: 260, overflowY: 'auto' }}>
          <table className="data-table mono resp-table resp-table-wide" style={{ fontSize: 11.5 }}>
            <thead>
              <tr>
                <th style={{ width: 76 }}>Порт</th>
                <th style={{ width: 92 }}>Источник</th>
                <th style={{ width: 170 }}>Роль / USB</th>
                <th style={{ width: 96 }}>VID:PID</th>
                <th style={{ width: 66 }} className="num">Open</th>
                <th style={{ width: 66 }} className="num">AT</th>
                <th style={{ width: 132 }}>Статус</th>
                <th>Описание / Ошибка</th>
              </tr>
            </thead>
            <tbody>
              {portDiagnostics.length ? (
                portDiagnostics.map((d, idx) => (
                  <tr key={`${d.port}_${d.source}_${idx}`}>
                    <td className="resp-title-cell" style={{ fontWeight: 700, color: 'var(--cyan-bright)', whiteSpace: 'nowrap' }}>{d.port}</td>
                    <td data-label="Источник" className="card-sub" style={{ whiteSpace: 'nowrap' }}>{d.source}</td>
                    <td data-label="Роль / USB" className="card-sub" style={{ whiteSpace: 'nowrap' }}>{d.role}</td>
                    <td data-label="VID:PID" className="card-sub" style={{ whiteSpace: 'nowrap' }}>{d.vidPid}</td>
                    <td data-label="Open" className="num card-sub">{d.openMs}мс</td>
                    <td data-label="AT" className="num card-sub">{d.probeMs}мс</td>
                    <td
                      data-label="Статус"
                      style={{
                        fontWeight: 600,
                        whiteSpace: 'nowrap',
                        color: d.status.startsWith('OK')
                          ? 'var(--emerald-bright)'
                          : d.status.includes('Ошибка') || d.status.includes('Нет ответа')
                            ? 'var(--rose-bright)'
                            : 'var(--amber)',
                      }}
                    >
                      {d.status}
                    </td>
                    <td data-label="Описание" className="resp-stack" style={{ overflowWrap: 'break-word' }}>{d.detail || d.description}</td>
                  </tr>
                ))
              ) : (
                <tr>
                  <td colSpan={8} className="table-empty-cell">
                    Нажмите «Поиск COM сейчас», чтобы увидеть пошаговую трассировку всех COM-портов системы
                  </td>
                </tr>
              )}
            </tbody>
          </table>
        </div>
      </div>
    </>
  );
}
