import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { activityLogger, nowTimeStr } from './api/activityLogger';
import { normalizeBootstrapSnapshot, resolveActiveModem } from './api/snapshot';
import {
  createInitialPreviewSnapshot,
  createNeutralTauriSnapshot,
  isTauriRuntime,
  listenMultimodemProgress,
  listenPopupAction,
  listenScenarioProgress,
  listenStateSync,
  listenUpdateProgress,
  listenUrcCall,
  tauriBridge,
} from './api/tauriBridge';
import { AppShell } from './components/AppShell';
import { PopupStack } from './components/PopupStack';
import { ToastStack } from './components/ToastStack';
import { AtTerminalScreen } from './screens/AtTerminalScreen';
import { CallsScreen } from './screens/CallsScreen';
import { type ConstructorModuleId, ConstructorScreen } from './screens/ConstructorScreen';
import { ContactsScreen } from './screens/ContactsScreen';
import { DebugScreen } from './screens/DebugScreen';
import { ModemScreen } from './screens/ModemScreen';
import { MultimodemScreen } from './screens/MultimodemScreen';
import { ScenariosScreen } from './screens/ScenariosScreen';
import { SettingsScreen } from './screens/SettingsScreen';
import { SmsScreen } from './screens/SmsScreen';
import { UssdScreen } from './screens/UssdScreen';
import { WebDavScreen } from './screens/WebDavScreen';
import {
  formatStepHint,
  formatStepShortLabel,
  migrateLegacyTaskPresetsToScenarios,
  type StepRunState,
  type StepStatus,
} from './utils/scenarioHelpers';
import type {
  ActivityPageDto,
  AppSettingsDto,
  BootstrapSnapshotDto,
  ConstructorStateDto,
  CustomStepTemplateDto,
  DebugTelemetryDto,
  ExcelColumnDto,
  LogTag,
  NavTabId,
  PopupAlert,
  QuickBarPresetItem,
  RasConfigDto,
  ScenarioListStateDto,
  ScenarioProgressEventDto,
  ScenarioStepDto,
  StatusBarButtonId,
  ThemeMode,
  ToastItem,
  WavFileDto,
  WebDavConfigDto,
} from './types/models';

export default function App() {
  const [snap, setSnap] = useState<BootstrapSnapshotDto>(() =>
    isTauriRuntime() ? createNeutralTauriSnapshot() : createInitialPreviewSnapshot(),
  );
  const [bootstrapDone, setBootstrapDone] = useState<boolean>(() => !isTauriRuntime());
  const [activeTab, setActiveTab] = useState<NavTabId>('modem');
  const [drawerOpen, setDrawerOpen] = useState(false);
  const [isLight, setIsLight] = useState(false);

  const [multiMode, setMultiMode] = useState<'parallel' | 'sequential'>('parallel');
  const [multiScenario, setMultiScenario] = useState('Проверка номера + Баланс + SMS');
  const [multiRunning, setMultiRunning] = useState(false);
  const [scenarioRunning, setScenarioRunning] = useState(false);
  const [scenarioProgress, setScenarioProgress] = useState<ScenarioProgressEventDto | null>(null);
  const [stepRunStatesByScenario, setStepRunStatesByScenario] = useState<
    Record<string, Record<string, StepRunState>>
  >({});

  const [smsDraftTo, setSmsDraftTo] = useState('');
  const [smsDraftText, setSmsDraftText] = useState('');

  const [callNumber, setCallNumber] = useState('+78633092360');
  const [callActive, setCallActive] = useState(false);
  const [callSec, setCallSec] = useState(0);
  const [ussdSending, setUssdSending] = useState(false);
  const [incomingCall, setIncomingCall] = useState<{ number: string; time: number } | null>(null);
  const callTimerRef = useRef<number | null>(null);
  const callStartedAtRef = useRef<number | null>(null);
  const callActiveRef = useRef(false);
  const ussdSendingRef = useRef(false);
  callActiveRef.current = callActive;
  const handleToggleCallRef = useRef<(overrideNum?: string) => Promise<void>>(async () => {});
  const handleAnswerCallRef = useRef<(incomingNum?: string) => Promise<void>>(async () => {});
  const handleRejectCallRef = useRef<(incomingNum?: string) => Promise<void>>(async () => {});

  const [atLines, setAtLines] = useState<string[]>(() =>
    isTauriRuntime()
      ? ['[AT-терминал готов. Введите AT-команду и нажмите Enter]']
      : [
          '[19:10:02] > ATI',
          'Manufacturer: huawei',
          'Model: E173',
          'Revision: 11.126.85.00.209',
          'IMEI: UNKNOWN_COM4',
          'OK',
        ],
  );

  const [logScope, setLogScope] = useState<'session' | 'history'>('session');
  const [logTag, setLogTag] = useState<LogTag>('ALL');
  const [logLimit, setLogLimit] = useState(200);
  const [activityPage, setActivityPage] = useState<ActivityPageDto>(() =>
    activityLogger.query('session', 'ALL', 0, 200),
  );

  const [toasts, setToasts] = useState<ToastItem[]>([]);
  const [popups, setPopups] = useState<PopupAlert[]>([]);
  const [debugTelemetry, setDebugTelemetry] = useState<DebugTelemetryDto | null>(null);
  const [debugLive, setDebugLive] = useState(true);
  const [audioOutputs, setAudioOutputs] = useState<string[]>(['По умолчанию']);
  const [statusBarBusy, setStatusBarBusy] = useState<{
    modemReset?: boolean;
    updating?: boolean;
    updateLabel?: string;
  }>({});
  const [topBarBusyId, setTopBarBusyId] = useState<string | null>(null);
  const pauseAbortRef = useRef<(() => void) | null>(null);
  const singleStepCancelRef = useRef(false);
  const topBarBusyIdRef = useRef<string | null>(null);
  topBarBusyIdRef.current = topBarBusyId;

  const snapRef = useRef(snap);
  snapRef.current = snap;
  const activeTabRef = useRef(activeTab);
  activeTabRef.current = activeTab;

  const notify = useCallback((message: string, variant: ToastItem['variant'] = 'cyan') => {
    const id = `t_${Date.now()}_${Math.random().toString(36).slice(2, 6)}`;
    setToasts((prev) => [...prev.slice(-4), { id, message, variant }]);
    window.setTimeout(() => {
      setToasts((prev) => prev.filter((x) => x.id !== id));
    }, 2800);
  }, []);

  const logScopeRef = useRef(logScope);
  logScopeRef.current = logScope;
  const logTagRef = useRef(logTag);
  logTagRef.current = logTag;
  const logLimitRef = useRef(logLimit);
  logLimitRef.current = logLimit;
  const activityReqSeqRef = useRef(0);

  const refreshActivity = useCallback(
    async (
      scope = logScopeRef.current,
      tag = logTagRef.current,
      limit = logLimitRef.current,
    ) => {
      const seq = ++activityReqSeqRef.current;
      try {
        const res = await tauriBridge.activityQuery(scope, tag, 0, limit);
        if (seq !== activityReqSeqRef.current) return;
        setActivityPage((prev) => {
          const next = res.data;
          if (
            prev.sessionId === next.sessionId &&
            prev.totalCount === next.totalCount &&
            prev.errorCount === next.errorCount &&
            prev.warnCount === next.warnCount &&
            prev.items.length === next.items.length &&
            (prev.items[0]?.seq ?? -1) === (next.items[0]?.seq ?? -1)
          ) {
            return prev;
          }
          return next;
        });
      } catch (err) {
        if (seq === activityReqSeqRef.current) {
          notify(err instanceof Error ? err.message : 'Ошибка загрузки журнала', 'rose');
        }
      }
    },
    [notify],
  );

  const refreshTelemetry = useCallback(async () => {
    try {
      const res = await tauriBridge.debugGetTelemetry(snapRef.current);
      setDebugTelemetry(res.data);
      setSnap((prev) => {
        const rPrev = prev.resources;
        const rNext = res.data.resources;
        const headerChanged =
          rPrev.cpuTotalPct.toFixed(1) !== rNext.cpuTotalPct.toFixed(1) ||
          Math.round(rPrev.ramMb) !== Math.round(rNext.ramMb) ||
          rPrev.handles !== rNext.handles ||
          prev.crashLog.exists !== res.data.crashLog.exists;
        if (!headerChanged) return prev;
        return {
          ...prev,
          resources: rNext,
          subsystems: res.data.subsystems,
          crashLog: res.data.crashLog,
        };
      });
    } catch {
      // ignore background telemetry transient errors
    }
  }, []);

  const applyTheme = useCallback((mode: ThemeMode) => {
    const light =
      mode === 'light' ||
      (mode === 'system' && window.matchMedia('(prefers-color-scheme: light)').matches);
    document.documentElement.classList.toggle('light', light);
    document.documentElement.classList.toggle('dark', !light);
    setIsLight(light);
    try {
      localStorage.setItem('e173_theme', mode);
    } catch {
      // ignore storage quota errors
    }
  }, []);

  const bootstrappedRef = useRef(false);
  const stateSyncReceivedRef = useRef(false);

  const pushPopupAlert = useCallback((alert: PopupAlert) => {
    setPopups((prev) => [...prev.filter((x) => x.id !== alert.id), alert].slice(-4));
    if (isTauriRuntime()) {
      void tauriBridge.popupPush(alert);
    }
    if (alert.kind === 'sms') {
      const timeoutSec = Math.max(3, snapRef.current.settings.smsPopupTimeoutSec || 10);
      window.setTimeout(() => {
        setPopups((prev) => prev.filter((x) => x.id !== alert.id));
        if (isTauriRuntime()) {
          void tauriBridge.popupDismiss(alert.id);
        }
      }, timeoutSec * 1000);
    }
  }, []);

  const dismissPopupAlert = useCallback((id: string) => {
    setPopups((prev) => prev.filter((x) => x.id !== id));
    if (isTauriRuntime()) {
      void tauriBridge.popupDismiss(id);
    }
  }, []);

  const handleRestartApp = useCallback(async () => {
    try {
      await activityLogger.track('Runtime', 'Полный перезапуск приложения', () => tauriBridge.appRestart());
      notify('Выполняется перезапуск Huawei E173 Studio...', 'cyan');
    } catch (err) {
      notify(err instanceof Error ? err.message : 'Ошибка перезапуска', 'rose');
    }
  }, [notify]);

  const handleCopyFullSession = useCallback(async () => {
    try {
      const port = snapRef.current.modems.find((m) => m.id === snapRef.current.activeModemId)?.activePort || '—';
      const res = await tauriBridge.debugBuildSessionReport(
        logScope,
        activeTab,
        snapRef.current.version,
        `ActivePort: ${port}`,
      );
      await navigator.clipboard.writeText(res.data.text);
      notify(
        `Вся сессия скопирована (${res.data.entriesCount} событий, ${res.data.marksCount} отметок F8, ${Math.round(res.data.sizeBytes / 1024)} КБ)`,
        'emerald',
      );
    } catch (err) {
      notify(err instanceof Error ? err.message : 'Ошибка копирования отчёта сессии', 'rose');
    }
  }, [activeTab, logScope, notify]);

  const handleToggleStatusBarButton = useCallback(
    (id: StatusBarButtonId) => {
      const cur = snapRef.current.settings.statusBarButtons ?? [];
      const nextButtons = cur.includes(id) ? cur.filter((b) => b !== id) : [...cur, id];
      const nextSettings: AppSettingsDto = {
        ...snapRef.current.settings,
        statusBarButtons: nextButtons,
      };
      setSnap((prev) => ({ ...prev, settings: nextSettings }));
      void tauriBridge.settingsSave(nextSettings).catch((err) => {
        notify(err instanceof Error ? err.message : 'Ошибка сохранения статус-бара', 'rose');
      });
    },
    [notify],
  );

  const settingsSaveTimerRef = useRef<number | null>(null);
  const settingsSaveSeqRef = useRef(0);

  const persistSettingsNow = useCallback(
    (target: AppSettingsDto, seq: number) => {
      void tauriBridge
        .settingsSave(target)
        .then((res) => {
          if (seq !== settingsSaveSeqRef.current) return;
          setSnap((prev) => ({
            ...prev,
            settings: {
              ...prev.settings,
              settingsRevision: res.data.settingsRevision,
              autostart: res.data.autostart,
              autostartNeedsRepair: res.data.autostartNeedsRepair,
              autostartDetail: res.data.autostartDetail,
            },
          }));
        })
        .catch((err) => {
          notify(err instanceof Error ? err.message : 'Ошибка автосохранения настроек', 'rose');
        });
    },
    [notify],
  );

  const commitSettings = useCallback(
    (next: AppSettingsDto, immediate = false) => {
      const seq = settingsSaveSeqRef.current + 1;
      settingsSaveSeqRef.current = seq;
      snapRef.current = { ...snapRef.current, settings: next };
      setSnap((prev) => ({ ...prev, settings: next }));
      if (settingsSaveTimerRef.current !== null) {
        window.clearTimeout(settingsSaveTimerRef.current);
        settingsSaveTimerRef.current = null;
      }
      if (immediate) {
        persistSettingsNow(next, seq);
      } else {
        settingsSaveTimerRef.current = window.setTimeout(() => {
          settingsSaveTimerRef.current = null;
          persistSettingsNow(snapRef.current.settings, seq);
        }, 350);
      }
    },
    [persistSettingsNow],
  );

  useEffect(() => {
    return () => {
      if (settingsSaveTimerRef.current !== null) {
        window.clearTimeout(settingsSaveTimerRef.current);
        settingsSaveTimerRef.current = null;
      }
    };
  }, []);

  const handleToggleTopBarPreset = useCallback(
    (id: string) => {
      const cur = snapRef.current.settings.topBarPresetIds ?? [];
      const nextIds = cur.includes(id) ? cur.filter((x) => x !== id) : [...cur, id];
      const nextSettings: AppSettingsDto = {
        ...snapRef.current.settings,
        topBarPresetIds: nextIds,
      };
      setSnap((prev) => ({ ...prev, settings: nextSettings }));
      void tauriBridge.settingsSave(nextSettings).catch((err) => {
        const msg = err instanceof Error ? err.message : 'Ошибка сохранения быстрого бара';
        activityLogger.log('WARN', 'UI', `Ошибка сохранения topBarPresetIds: ${msg}`);
        notify(msg, 'rose');
      });
    },
    [notify],
  );

  const handleToggleCustomStepTemplate = useCallback(
    (step: ScenarioStepDto) => {
      const cur = snapRef.current.settings.customStepTemplates ?? [];
      const exists = cur.some((ct) => ct.id === step.id);
      const label = formatStepShortLabel(step);
      const nextList: CustomStepTemplateDto[] = exists
        ? cur.filter((ct) => ct.id !== step.id)
        : [
            ...cur,
            {
              id: step.id,
              label,
              stepType: step.stepType,
              param1: step.param1,
              param2: step.param2,
              param3: step.param3,
              note: step.note ?? '',
            },
          ];
      const nextSettings: AppSettingsDto = {
        ...snapRef.current.settings,
        customStepTemplates: nextList,
      };
      setSnap((prev) => ({ ...prev, settings: nextSettings }));
      activityLogger.log(
        'INFO',
        'Scenario',
        exists
          ? `Удалён личный шаблон шага «${label}» (${step.stepType})`
          : `Сохранён личный шаблон шага «${label}» (${step.stepType})`,
      );
      notify(
        exists
          ? `Шаг «${label}» убран из шаблонов`
          : `Шаг «${label}» закреплён в «★ Мои шаблоны»`,
        exists ? 'amber' : 'emerald',
      );
      void tauriBridge.settingsSave(nextSettings).catch((err) => {
        const msg = err instanceof Error ? err.message : 'Ошибка сохранения шаблона шага';
        activityLogger.log('WARN', 'Scenario', `Ошибка сохранения customStepTemplates: ${msg}`);
        notify(msg, 'rose');
      });
    },
    [notify],
  );

  const handleStatusModemReset = useCallback(async () => {
    if (statusBarBusy.modemReset) return;
    setStatusBarBusy((prev) => ({ ...prev, modemReset: true }));
    try {
      const res = await activityLogger.track(
        'Modem',
        'StatusBar: Перезагрузка модема (reset)',
        () => tauriBridge.modemPowerAction('reset'),
        {
          activePort: snapRef.current.modems.find((m) => m.id === snapRef.current.activeModemId)?.activePort ?? '',
          tag: 'TX',
          backendLogged: true,
        },
      );
      notify(res.message, 'amber');
    } catch (err) {
      notify(err instanceof Error ? err.message : 'Ошибка перезагрузки модема', 'rose');
    } finally {
      setStatusBarBusy((prev) => ({ ...prev, modemReset: false }));
    }
  }, [notify, statusBarBusy.modemReset]);

  const handleStatusAutoUpdateRc = useCallback(async () => {
    if (statusBarBusy.updating) return;
    setStatusBarBusy((prev) => ({ ...prev, updating: true, updateLabel: '↓ Проверка...' }));
    let unlisten = () => {};
    try {
      unlisten = await listenUpdateProgress((ev) => {
        setStatusBarBusy((prev) => ({
          ...prev,
          updating: true,
          updateLabel: ev.progressPct > 0 ? `↓ ${ev.progressPct}%` : '↓ Загрузка...',
        }));
      });
      notify('Проверка последней тестовой (RC) версии...', 'cyan');
      const check = await tauriBridge.checkAppUpdate('sasha89sp/modemii', true);
      if (!check.updateAvailable || !check.assetUrl || !check.assetName) {
        notify(check.message || 'Установлена актуальная тестовая версия', 'cyan');
        return;
      }
      notify(`Найдена ${check.latestTag} — скачивание и установка...`, 'emerald');
      const msg = await tauriBridge.downloadAndInstallAppUpdate(
        check.assetUrl,
        check.assetName,
        check.checksumsUrl,
        (ev) => {
          setStatusBarBusy((prev) => ({
            ...prev,
            updating: true,
            updateLabel: `↓ ${ev.progressPct}%`,
          }));
        },
      );
      notify(msg, 'emerald');
    } catch (err) {
      notify(err instanceof Error ? err.message : 'Ошибка автообновления RC', 'rose');
    } finally {
      unlisten();
      setStatusBarBusy((prev) => ({ ...prev, updating: false, updateLabel: undefined }));
    }
  }, [notify, statusBarBusy.updating]);

  useEffect(() => {
    let unlistenSync: () => void = () => {};
    let unlistenCall: () => void = () => {};
    let unlistenPopupAct: () => void = () => {};
    let unlistenScenarioProg: () => void = () => {};
    let unlistenMultiProg: () => void = () => {};

    if (isTauriRuntime()) {
      void listenScenarioProgress((ev) => {
        if (ev.stepId && ev.stepStatus) {
          let scId = snapRef.current.scenarios?.[snapRef.current.activeScenarioIdx ?? 0]?.id ?? 'sc_0';
          const busy = topBarBusyIdRef.current;
          if (busy && busy.startsWith('step:')) {
            const rest = busy.slice(5);
            const sep = rest.indexOf(':');
            if (sep > 0 && rest.slice(sep + 1) === ev.stepId) {
              scId = rest.slice(0, sep);
            }
          }
          const allowed: StepStatus[] = ['idle', 'running', 'ok', 'warn', 'error', 'skipped'];
          const st: StepStatus = allowed.includes(ev.stepStatus as StepStatus)
            ? (ev.stepStatus as StepStatus)
            : 'idle';
          setStepRunStatesByScenario((prev) => ({
            ...prev,
            [scId]: {
              ...(prev[scId] ?? {}),
              [ev.stepId!]: {
                status: st,
                command: ev.stepCommand ?? prev[scId]?.[ev.stepId!]?.command,
                text: ev.stepResult ?? prev[scId]?.[ev.stepId!]?.text ?? '',
              },
            },
          }));
          if (st !== 'running' && st !== 'idle') {
            const dNow = new Date();
            const pad2 = (n: number) => String(n).padStart(2, '0');
            const fullTs = `${dNow.getFullYear()}-${pad2(dNow.getMonth() + 1)}-${pad2(dNow.getDate())} ${pad2(dNow.getHours())}:${pad2(dNow.getMinutes())}:${pad2(dNow.getSeconds())}`;
            setSnap((prev) => {
              const activeScId = prev.scenarios?.[prev.activeScenarioIdx ?? 0]?.id ?? 'sc_0';
              const nextScenarios = (prev.scenarios ?? []).map((sc) =>
                sc.id === scId
                  ? {
                      ...sc,
                      steps: sc.steps.map((s) =>
                        s.id === ev.stepId ? { ...s, lastRunAt: fullTs } : s,
                      ),
                    }
                  : sc,
              );
              const nextScenarioSteps =
                scId === activeScId
                  ? prev.scenarioSteps.map((s) =>
                      s.id === ev.stepId ? { ...s, lastRunAt: fullTs } : s,
                    )
                  : prev.scenarioSteps;
              return {
                ...prev,
                scenarios: nextScenarios,
                scenarioSteps: nextScenarioSteps,
              };
            });
          }
        }
        if (ev.text) {
          setScenarioProgress(ev);
        }
      }).then((fn) => {
        unlistenScenarioProg = fn;
      });
      void listenMultimodemProgress((ev) => {
        setSnap((prev) => ({
          ...prev,
          modems: prev.modems.map((m) =>
            m.id === ev.modemId ? { ...m, progressPct: ev.pct, progressNote: ev.text } : m,
          ),
        }));
      }).then((fn) => {
        unlistenMultiProg = fn;
      });
      void listenStateSync((ev) => {
        stateSyncReceivedRef.current = true;
        const nextActiveId = ev.activeModemId || (ev.modems[0]?.id ?? '');
        const hasOnlineActive = ev.modems.some(
          (m) => m.id === nextActiveId && m.online && Boolean(m.activePort),
        );
        if (callActiveRef.current && !hasOnlineActive) {
          if (callTimerRef.current !== null) {
            window.clearInterval(callTimerRef.current);
            callTimerRef.current = null;
          }
          callStartedAtRef.current = null;
          setCallActive(false);
          setCallSec(0);
          activityLogger.log('DIAG', 'Voice', 'Сброшен залипший статус звонка: активный модем отключён');
        }
        setSnap((prev) => ({
          ...prev,
          modems: ev.modems,
          activeModemId: nextActiveId,
          smsMessages: ev.smsMessages,
          smsCounters: ev.smsCounters,
          callHistory: ev.callHistory,
          scenarioRuns: Array.isArray(ev.scenarioRuns) ? ev.scenarioRuns : prev.scenarioRuns,
        }));
      }).then((fn) => {
        unlistenSync = fn;
      });

      void listenUrcCall((incomingNumber: string) => {
        setIncomingCall({ number: incomingNumber || 'Неизвестный', time: Date.now() });
      }).then((fn) => {
        unlistenCall = fn;
      });

      void listenPopupAction(({ action, alert }) => {
        setPopups((prev) => prev.filter((x) => x.id !== alert.id));
        if (action === 'accept') {
          setActiveTab('calls');
          void handleAnswerCallRef.current(alert.phone);
        } else if (action === 'reject') {
          void handleRejectCallRef.current(alert.phone);
        } else if (action === 'open') {
          setActiveTab('sms');
        }
      }).then((fn) => {
        unlistenPopupAct = fn;
      });
    }

    return () => {
      unlistenSync();
      unlistenCall();
      unlistenPopupAct();
      unlistenScenarioProg();
      unlistenMultiProg();
    };
  }, [pushPopupAlert, notify]);

  useEffect(() => {
    if (bootstrappedRef.current) return;
    bootstrappedRef.current = true;
    let catchupTimer: number | null = null;
    const tBootStart = performance.now();

    void (async () => {
      try {
        const res = await tauriBridge.appBootstrap();
        const fallbackBase = isTauriRuntime()
          ? createNeutralTauriSnapshot()
          : createInitialPreviewSnapshot();
        const normalized = normalizeBootstrapSnapshot(res?.data, fallbackBase);
        let finalSnap = normalized;
        if (!isTauriRuntime()) {
          try {
            const rawLegacy = localStorage.getItem('e173_task_presets_v1');
            if (rawLegacy) {
              const parsed = JSON.parse(rawLegacy);
              const existing = normalized.scenarios ?? [];
              const existingIds = new Set(existing.map((s) => s.id));
              const migrated = migrateLegacyTaskPresetsToScenarios(parsed, existingIds);
              if (migrated.length > 0) {
                const nextScenarios = [...existing, ...migrated];
                finalSnap = {
                  ...normalized,
                  scenarios: nextScenarios,
                  scenarioNames: nextScenarios.map((s) => s.name),
                };
              }
            }
          } catch {
            // ignore broken legacy localStorage
          }
        }
        setSnap(finalSnap);
        if (finalSnap.atHistory && finalSnap.atHistory.length > 0) {
          const restored: string[] = [];
          for (const h of finalSnap.atHistory) {
            const portTag = h.port ? ` (${h.port})` : '';
            restored.push(`[${h.ts}${portTag}] > ${h.cmd}`);
            if (h.response) {
              for (const line of h.response.split(/\r?\n/)) {
                if (line.trim()) restored.push(line);
              }
            }
            restored.push('');
          }
          setAtLines(restored);
        }
        if (finalSnap.scenarioNames?.length) {
          setMultiScenario((cur) =>
            finalSnap.scenarioNames!.includes(cur) ? cur : finalSnap.scenarioNames![0],
          );
        }
        activityLogger.setSessionId(finalSnap.sessionId);
        applyTheme(finalSnap.settings.theme);
        if (finalSnap.settings.rememberWindowState && finalSnap.settings.lastActiveTab) {
          const validTabs = new Set<string>([
            'modem', 'multimodem', 'sms', 'ussd', 'calls', 'scenarios',
            'tasks', 'contacts', 'at', 'debug', 'webdav', 'settings', 'constructor',
          ]);
          if (validTabs.has(finalSnap.settings.lastActiveTab)) {
            const restored = finalSnap.settings.lastActiveTab === 'tasks' ? 'scenarios' : finalSnap.settings.lastActiveTab;
            setActiveTab(restored as NavTabId);
          }
        }
        setBootstrapDone(true);

        if (isTauriRuntime()) {
          requestAnimationFrame(() => {
            requestAnimationFrame(() => {
              const uiReadyMs = Math.max(1, Math.round(performance.now() - tBootStart));
              void tauriBridge.windowMarkReady(uiReadyMs).catch((err) => {
                activityLogger.log('WARN', 'Boot', `Ошибка windowMarkReady: ${err instanceof Error ? err.message : String(err)}`);
              });
            });
          });
        }

        await refreshActivity('session', 'ALL', 200);

        // Background worker runs initial COM scan at +350ms and emits asrx://state-sync.
        // Only run catch-up if no state-sync arrived and no modems were present at bootstrap.
        if (isTauriRuntime() && normalized.settings.autoConnect && normalized.modems.length === 0) {
          catchupTimer = window.setTimeout(() => {
            if (stateSyncReceivedRef.current || snapRef.current.modems.length > 0) return;
            void (async () => {
              try {
                const again = await tauriBridge.appBootstrap();
                const normAgain = normalizeBootstrapSnapshot(again?.data, normalized);
                if (normAgain.modems.length > 0 || normAgain.smsMessages.length > normalized.smsMessages.length) {
                  setSnap(normAgain);
                }
                await refreshTelemetry();
                await refreshActivity();
              } catch (err) {
                activityLogger.log('WARN', 'Boot', `Ошибка catch-up bootstrap: ${err instanceof Error ? err.message : String(err)}`);
              }
            })();
          }, 1100);
        }
      } catch (err) {
        setBootstrapDone(true);
        if (isTauriRuntime()) {
          void tauriBridge.windowMarkReady(Math.round(performance.now() - tBootStart)).catch((markErr) => {
            activityLogger.log('WARN', 'Boot', `Ошибка windowMarkReady (fallback): ${markErr instanceof Error ? markErr.message : String(markErr)}`);
          });
        }
        notify(err instanceof Error ? err.message : 'Ошибка инициализации', 'rose');
      }
    })();

    return () => {
      if (catchupTimer !== null) window.clearTimeout(catchupTimer);
    };
  }, [applyTheme, notify, refreshActivity, refreshTelemetry]);

  useEffect(() => {
    document.body.dataset.activeTab = activeTab;
    if (activeTab !== 'debug' || !debugLive) return;
    void refreshTelemetry();
    void refreshActivity();
    const timer = window.setInterval(() => {
      void refreshTelemetry();
      void refreshActivity();
    }, 1500);
    return () => window.clearInterval(timer);
  }, [activeTab, debugLive, refreshTelemetry, refreshActivity]);

  useEffect(() => {
    applyTheme(snap.settings.theme);
  }, [snap.settings.theme, applyTheme]);

  useEffect(() => {
    let timer: number | null = null;
    const unsub = activityLogger.subscribe(() => {
      if (activeTabRef.current !== 'debug') return;
      if (timer !== null) window.clearTimeout(timer);
      timer = window.setTimeout(() => {
        timer = null;
        void refreshActivity();
      }, 120);
    });
    return () => {
      if (timer !== null) window.clearTimeout(timer);
      unsub();
    };
  }, [refreshActivity]);

  const activeModem = useMemo(
    () => resolveActiveModem(snap.modems, snap.activeModemId),
    [snap.modems, snap.activeModemId],
  );

  const unreadSms = useMemo(
    () => snap.smsMessages.filter((s) => s.folder === 'inbox' && s.unread).length,
    [snap.smsMessages],
  );

  const executeScenarioStep = useCallback(
    async (step: ScenarioStepDto, scenarioName: string): Promise<string> => {
      const label = formatStepShortLabel(step);
      if (step.stepType === 'Звонок+WAV/DTMF' || step.stepType === 'Звонок') {
        const dur = Math.max(1, Math.min(1800, Number(step.param2) || 15));
        const spec = step.param3.trim();
        const res = await activityLogger.track(
          'ScenarioStep',
          `[${scenarioName}] Звонок ${step.param1} (${dur}с, ${spec || 'без таймлайна'})`,
          () => tauriBridge.callRunVoicePreset(step.param1, dur, spec, step.id),
          { activePort: activeModem.activePort, tag: 'TX', backendLogged: true },
        );
        return res.data || res.message;
      }
      if (step.stepType === 'Номер USSD' || step.stepType === 'Произв. USSD' || step.stepType === 'Баланс') {
        const dcs = step.param2.includes('72') ? 'DCS 72' : 'DCS 15';
        const res = await activityLogger.track(
          'ScenarioStep',
          `[${scenarioName}] ${label}`,
          () => tauriBridge.ussdSend(step.param1, dcs, activeModem.activePort),
          { activePort: activeModem.activePort, tag: 'RX', backendLogged: true },
        );
        setSnap((prev) => ({ ...prev, ussdLog: [res.data, ...prev.ussdLog].slice(0, 100) }));
        return res.data.resp;
      }
      if (step.stepType === 'Отпр. SMS') {
        const res = await activityLogger.track(
          'ScenarioStep',
          `[${scenarioName}] SMS -> ${step.param1}`,
          () => tauriBridge.smsSend(step.param1, step.param2, activeModem),
          { activePort: activeModem.activePort, tag: 'TX', backendLogged: true },
        );
        setSnap((prev) => ({
          ...prev,
          smsMessages: [res.data, ...prev.smsMessages],
          smsCounters: { ...prev.smsCounters, dbTotal: prev.smsMessages.length + 1 },
        }));
        return res.message;
      }
      if (step.stepType === 'Контакт') {
        const targetStorage = step.param3.toUpperCase().includes('SIM') ? 'sim' : 'sqlite';
        const simCount = snapRef.current.contacts.filter((c) => c.source === 'SIM').length;
        const res = await activityLogger.track(
          'ScenarioStep',
          `[${scenarioName}] Контакт ${step.param1} (${targetStorage})`,
          () => tauriBridge.contactsAdd(step.param1, step.param2, targetStorage, simCount),
          { backendLogged: true },
        );
        setSnap((prev) => ({ ...prev, contacts: [res.data, ...prev.contacts] }));
        return `${res.data.name} (${res.data.slot})`;
      }
      if (step.stepType === 'Пауза (с)') {
        const dur = Math.max(1, Math.min(600, Number(step.param1) || 2));
        const aborted = await new Promise<boolean>((resolve) => {
          const timer = window.setTimeout(() => {
            pauseAbortRef.current = null;
            resolve(false);
          }, dur * 1000);
          pauseAbortRef.current = () => {
            window.clearTimeout(timer);
            pauseAbortRef.current = null;
            resolve(true);
          };
        });
        return aborted || singleStepCancelRef.current
          ? 'Пауза отменена пользователем'
          : `Пауза ${dur} с`;
      }
      const digits = step.param1.trim();
      for (const ch of digits) {
        await tauriBridge.atSendCommand(`AT+VTS=${ch}`, activeModem);
      }
      return `DTMF ${digits}`;
    },
    [activeModem],
  );

  const handleStopExecution = useCallback(async () => {
    singleStepCancelRef.current = true;
    pauseAbortRef.current?.();
    const activeBusy = topBarBusyIdRef.current;
    activityLogger.log(
      'WARN',
      'Scenario',
      activeBusy
        ? `Пользователь отменил выполнение (${activeBusy})`
        : `Пользователь остановил сценарий «${snapRef.current.scenarioName}»`,
      { activePort: activeModem.activePort },
    );
    setScenarioProgress({
      modemId: activeModem.id,
      pct: 0,
      text: 'Остановка по запросу пользователя…',
    });
    try {
      const res = await tauriBridge.scenarioStop();
      notify(
        activeBusy ? 'Отмена шага (AT+CHUP)…' : res.message,
        'amber',
      );
    } catch (err) {
      const msg = err instanceof Error ? err.message : 'Ошибка остановки сценария';
      activityLogger.log('WARN', 'Scenario', `Ошибка scenarioStop: ${msg}`, {
        activePort: activeModem.activePort,
      });
      notify(msg, 'rose');
    }
  }, [activeModem.activePort, activeModem.id, notify]);

  const handleExecuteStepFromScreen = useCallback(
    async (step: ScenarioStepDto, scenarioName: string): Promise<string> => {
      if (topBarBusyIdRef.current || scenarioRunning) {
        const msg = 'Дождитесь завершения текущего шага или нажмите «Отмена»';
        activityLogger.log('WARN', 'ScenarioStep', msg, {
          activePort: activeModem.activePort,
        });
        notify(msg, 'amber');
        throw new Error(msg);
      }
      const curIdx = snapRef.current.activeScenarioIdx ?? 0;
      const scId = snapRef.current.scenarios?.[curIdx]?.id ?? 'sc_0';
      const stepPinId = `step:${scId}:${step.id}`;
      const cmdLabel = step.param1 ? `${step.stepType}: ${step.param1}` : step.stepType;
      const t0 = Date.now();

      singleStepCancelRef.current = false;
      setTopBarBusyId(stepPinId);
      setScenarioProgress({
        modemId: activeModem.id,
        pct: 5,
        text: `Выполнение: ${formatStepShortLabel(step)}…`,
      });
      setStepRunStatesByScenario((prev) => ({
        ...prev,
        [scId]: {
          ...(prev[scId] ?? {}),
          [step.id]: { status: 'running', command: cmdLabel, text: 'Выполняется…' },
        },
      }));

      try {
        const res = await executeScenarioStep(step, scenarioName);
        const sec = ((Date.now() - t0) / 1000).toFixed(1);
        const isWarnText = /остановлено|отменена|ошибка WAV|нет ответа|отбой/i.test(res);
        const dNow = new Date();
        const pad2 = (n: number) => String(n).padStart(2, '0');
        const fullTs = `${dNow.getFullYear()}-${pad2(dNow.getMonth() + 1)}-${pad2(dNow.getDate())} ${pad2(dNow.getHours())}:${pad2(dNow.getMinutes())}:${pad2(dNow.getSeconds())}`;
        setSnap((prev) => {
          const nextSteps = prev.scenarioSteps.map((s) =>
            s.id === step.id ? { ...s, lastRunAt: fullTs } : s,
          );
          const nextScenarios = (prev.scenarios ?? []).map((sc) =>
            sc.id === scId
              ? { ...sc, steps: sc.steps.map((s) => (s.id === step.id ? { ...s, lastRunAt: fullTs } : s)) }
              : sc,
          );
          if (curIdx === (prev.activeScenarioIdx ?? 0)) {
            void tauriBridge.scenarioSaveSteps(nextSteps).catch(() => {});
          }
          return { ...prev, scenarioSteps: nextSteps, scenarios: nextScenarios };
        });
        setStepRunStatesByScenario((prev) => {
          const existing = prev[scId]?.[step.id];
          if (existing && existing.status !== 'running') {
            return prev;
          }
          return {
            ...prev,
            [scId]: {
              ...(prev[scId] ?? {}),
              [step.id]: {
                status: isWarnText ? 'warn' : 'ok',
                command: `${cmdLabel} · ${sec}с`,
                text: res || 'OK',
              },
            },
          };
        });
        setScenarioProgress({
          modemId: activeModem.id,
          pct: isWarnText ? 0 : 100,
          text: res || 'Шаг завершён',
        });
        return res;
      } catch (err) {
        const sec = ((Date.now() - t0) / 1000).toFixed(1);
        const msg = err instanceof Error ? err.message : 'Ошибка выполнения шага';
        setStepRunStatesByScenario((prev) => ({
          ...prev,
          [scId]: {
            ...(prev[scId] ?? {}),
            [step.id]: { status: 'error', command: `${cmdLabel} · ${sec}с`, text: msg },
          },
        }));
        setScenarioProgress({
          modemId: activeModem.id,
          pct: 0,
          text: `Ошибка: ${msg}`,
        });
        throw err;
      } finally {
        setTopBarBusyId(null);
      }
    },
    [activeModem.activePort, activeModem.id, executeScenarioStep, notify, scenarioRunning],
  );

  const topBarPresets = useMemo<QuickBarPresetItem[]>(() => {
    const items: QuickBarPresetItem[] = [];
    const scList = snap.scenarios ?? [];
    for (const sc of scList) {
      items.push({
        id: `scen:${sc.id}`,
        label: sc.name,
        hint: `Сценарий: ${sc.name} (${sc.steps.length} шагов)`,
        kind: 'scenario',
      });
      for (const st of sc.steps) {
        items.push({
          id: `step:${sc.id}:${st.id}`,
          label: formatStepShortLabel(st),
          hint: formatStepHint(sc.name, st),
          kind: 'step',
        });
      }
    }
    return items;
  }, [snap.scenarios]);

  const handleExecuteTopBarPreset = useCallback(
    async (id: string) => {
      if (topBarBusyId || scenarioRunning) {
        notify('Дождитесь завершения текущего запуска или нажмите Стоп', 'amber');
        return;
      }
      if (id.startsWith('step:')) {
        const rest = id.slice(5);
        const sep = rest.indexOf(':');
        if (sep < 0) return;
        const scenId = rest.slice(0, sep);
        const stepId = rest.slice(sep + 1);
        const sc = (snapRef.current.scenarios ?? []).find((s) => s.id === scenId);
        const st = sc?.steps.find((x) => x.id === stepId);
        if (!sc || !st) {
          notify('Шаг сценария не найден — возможно, он был удалён', 'amber');
          return;
        }
        singleStepCancelRef.current = false;
        setTopBarBusyId(id);
        try {
          const summary = await executeScenarioStep(st, sc.name);
          const isWarn = /остановлено|отменена|ошибка WAV|нет ответа|отбой/i.test(summary);
          notify(`${formatStepShortLabel(st)}: ${summary}`, isWarn ? 'amber' : 'emerald');
        } catch (err) {
          notify(err instanceof Error ? err.message : 'Ошибка выполнения шага', 'rose');
        } finally {
          setTopBarBusyId(null);
        }
        return;
      }
      if (id.startsWith('scen:')) {
        const scenId = id.slice(5);
        if (scenarioRunning) {
          notify('Сценарий уже выполняется', 'amber');
          return;
        }
        if (ussdSendingRef.current) {
          notify('Дождитесь завершения USSD-запроса перед запуском сценария', 'amber');
          activityLogger.log('DIAG', 'Scenario', 'Старт сценария отложен: идёт активный USSD-запрос');
          return;
        }
        const currentScenarios = snapRef.current.scenarios ?? [];
        const idx = currentScenarios.findIndex((s) => s.id === scenId);
        if (idx < 0) {
          notify('Сценарий не найден — возможно, он был удалён', 'amber');
          return;
        }
        const targetSc = currentScenarios[idx];
        setTopBarBusyId(id);
        setScenarioRunning(true);
        setScenarioProgress({ modemId: activeModem.id, pct: 2, text: `Запуск «${targetSc.name}»...` });
        try {
          if (idx !== (snapRef.current.activeScenarioIdx ?? 0)) {
            const selRes = await tauriBridge.scenarioSelect(idx, currentScenarios);
            const st = selRes.data;
            const active = st.items[st.activeIndex] ?? st.items[0];
            setSnap((prev) => ({
              ...prev,
              scenarios: st.items,
              activeScenarioIdx: st.activeIndex,
              scenarioNames: st.items.map((x) => x.name),
              scenarioName: active?.name ?? prev.scenarioName,
              scenarioOp: active?.opFilter ?? '',
              scenarioAutoStart: active?.autoStart ?? false,
              scenarioContinueOnErr: active?.continueOnErr ?? true,
              scenarioSteps: active?.steps ?? [],
            }));
          }
          const res = await activityLogger.track(
            'Scenario',
            `Быстрый запуск «${targetSc.name}»`,
            () => tauriBridge.scenarioRun(activeModem),
            { backendLogged: true },
          );
          setSnap((prev) => {
            const first = prev.scenarioRuns[0];
            const isDup = first && first.ts === res.data.ts && first.cachedLabel === res.data.cachedLabel;
            return {
              ...prev,
              scenarioRuns: isDup
                ? [res.data, ...prev.scenarioRuns.slice(1)]
                : [res.data, ...prev.scenarioRuns],
            };
          });
          setScenarioProgress({ modemId: activeModem.id, pct: 100, text: res.message });
          const runToastVariant =
            res.data.status === 'СОВПАЛ' || res.data.status === 'БЕЗ ПРОВЕРКИ'
              ? 'emerald'
              : res.data.status === 'ОЖИДАЕТ SMS'
                ? 'cyan'
                : res.data.status === 'НЕ СОВПАЛ'
                  ? 'rose'
                  : 'amber';
          notify(res.message, runToastVariant);
        } catch (err) {
          const msg = err instanceof Error ? err.message : 'Ошибка выполнения сценария';
          setScenarioProgress({ modemId: activeModem.id, pct: 0, text: `Ошибка: ${msg}` });
          notify(msg, 'rose');
        } finally {
          setScenarioRunning(false);
          setTopBarBusyId(null);
        }
      }
    },
    [activeModem, executeScenarioStep, notify, scenarioRunning, topBarBusyId],
  );

  const markF8 = useCallback(async () => {
    try {
      const modemLabel = `${activeModem.name} (${activeModem.activePort})`;
      const res = await tauriBridge.debugMarkF8(activeTab, modemLabel, activeModem.activePort);
      notify(res.data?.note || res.message, 'cyan');
      await refreshActivity();
    } catch (err) {
      notify(err instanceof Error ? err.message : 'Ошибка отметки F8', 'rose');
    }
  }, [activeTab, activeModem.name, activeModem.activePort, notify, refreshActivity]);

  const captureF9 = useCallback(async () => {
    try {
      const res = await activityLogger.track(
        'Monitor',
        `F9 Скриншот окна (вкладка: ${activeTab})`,
        () => tauriBridge.debugCaptureScreenshot(`Вкладка: ${activeTab}`),
        { activePort: activeModem.activePort },
      );
      notify(res.message, 'emerald');
      await refreshActivity();
    } catch (err) {
      notify(err instanceof Error ? err.message : 'Ошибка скриншота F9', 'rose');
    }
  }, [activeTab, activeModem.activePort, notify, refreshActivity]);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'F8') {
        e.preventDefault();
        void markF8();
      } else if (e.key === 'F9') {
        e.preventDefault();
        void captureF9();
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [markF8, captureF9]);

  useEffect(() => {
    return () => {
      if (callTimerRef.current !== null) window.clearInterval(callTimerRef.current);
    };
  }, []);

  useEffect(() => {
    if (!callActive || !isTauriRuntime()) return;
    let sawActive = false;
    let idleStreak = 0;
    let lastPollErr = '';
    const poller = window.setInterval(() => {
      void tauriBridge
        .callPollState()
        .then((res) => {
          lastPollErr = '';
          const st = res.data?.state;
          if (st === 'active' || st === 'dialing' || st === 'alerting') {
            sawActive = true;
            idleStreak = 0;
          } else if (st === 'idle') {
            idleStreak += 1;
            if (sawActive || idleStreak >= 2) {
              if (callTimerRef.current !== null) {
                window.clearInterval(callTimerRef.current);
                callTimerRef.current = null;
              }
              callStartedAtRef.current = null;
              setCallActive(false);
              setCallSec(0);
              if (sawActive) {
                notify('Собеседник завершил вызов', 'cyan');
              } else {
                activityLogger.log('DIAG', 'Voice', 'Сброшен неактивный статус звонка (clcc=idle ×2)');
              }
            }
          }
        })
        .catch((err) => {
          const msg = err instanceof Error ? err.message : String(err);
          if (msg !== lastPollErr) {
            lastPollErr = msg;
            activityLogger.log('WARN', 'Voice', `Ошибка опроса состояния звонка (callPollState): ${msg}`, {
              errorCode: 'CALL_POLL_ERR',
            });
          }
        });
    }, 2500);
    return () => window.clearInterval(poller);
  }, [callActive, notify]);

  const handleSelectTab = (tab: NavTabId) => {
    setActiveTab(tab);
    document.body.dataset.activeTab = tab;
    setDrawerOpen(false);
    if (snapRef.current.settings.rememberWindowState) {
      void tauriBridge.windowSaveActiveTab(tab).catch((err) => {
        activityLogger.log('WARN', 'UI', `Ошибка сохранения активной вкладки (${tab}): ${err instanceof Error ? err.message : String(err)}`);
      });
    }
    if (tab === 'debug') void refreshActivity();
  };

  const handleToggleMenu = () => {
    if (window.innerWidth < 768) {
      setDrawerOpen((v) => !v);
    } else {
      const nextMode: AppSettingsDto['sidebarMode'] =
        snap.settings.sidebarMode === 'full' ? 'icons' : 'full';
      const nextSettings: AppSettingsDto = { ...snap.settings, sidebarMode: nextMode };
      setSnap((prev) => ({ ...prev, settings: nextSettings }));
      void tauriBridge.settingsSave(nextSettings).catch((err) => {
        const msg = err instanceof Error ? err.message : String(err);
        activityLogger.log('WARN', 'Settings', `Не удалось сохранить режим боковой панели (${nextMode}): ${msg}`, {
          errorCode: 'SETTINGS_SAVE_ERR',
        });
      });
    }
  };

  const handleToggleCall = async (overrideNum?: string) => {
    const targetNum = (overrideNum ?? callNumber).trim();
    if (callActive) {
      const elapsedFromClock =
        callStartedAtRef.current !== null
          ? Math.max(0, Math.floor((Date.now() - callStartedAtRef.current) / 1000))
          : callSec;
      const finishedSec = elapsedFromClock > 14400 ? 0 : elapsedFromClock;
      if (elapsedFromClock > 14400) {
        activityLogger.log(
          'DIAG',
          'Voice',
          `Сброшена аномальная длительность вызова перед AT+CHUP (${elapsedFromClock}с -> 0с)`,
        );
      }
      const finishedNum = callNumber;
      if (callTimerRef.current !== null) {
        window.clearInterval(callTimerRef.current);
        callTimerRef.current = null;
      }
      callStartedAtRef.current = null;
      setCallActive(false);
      setCallSec(0);
      try {
        await activityLogger.track(
          'Voice',
          `AT+CHUP (dur=${finishedSec}с)`,
          () => tauriBridge.callHangup(finishedNum, finishedSec),
          { activePort: activeModem.activePort, tag: 'TX', backendLogged: true },
        );
        const mins = String(Math.floor(finishedSec / 60)).padStart(2, '0');
        const secs = String(finishedSec % 60).padStart(2, '0');
        setSnap((prev) => ({
          ...prev,
          callHistory: prev.callHistory.map((h, i) =>
            i === 0 && (!finishedNum || h.number === finishedNum)
              ? { ...h, dur: `${mins}:${secs}` }
              : h,
          ),
        }));
        notify(`Вызов завершён (${mins}:${secs})`);
      } catch (err) {
        notify(err instanceof Error ? err.message : 'Ошибка сброса вызова', 'rose');
      }
      return;
    }

    if (!targetNum) {
      notify('Введите номер абонента', 'amber');
      return;
    }
    setCallNumber(targetNum);
    try {
      const res = await activityLogger.track(
        'Voice',
        `ATD${targetNum};`,
        () => tauriBridge.callDial(targetNum, activeModem),
        { activePort: activeModem.activePort, tag: 'TX', backendLogged: true },
      );
      setSnap((prev) => ({ ...prev, callHistory: [res.data, ...prev.callHistory] }));
      callStartedAtRef.current = Date.now();
      setCallActive(true);
      setCallSec(0);
      if (callTimerRef.current !== null) {
        window.clearInterval(callTimerRef.current);
      }
      callTimerRef.current = window.setInterval(() => {
        if (callStartedAtRef.current !== null) {
          setCallSec(Math.max(0, Math.floor((Date.now() - callStartedAtRef.current) / 1000)));
        }
      }, 1000);
      notify(res.message, 'emerald');
    } catch (err) {
      notify(err instanceof Error ? err.message : 'Ошибка вызова', 'rose');
    }
  };

  const handleAnswerCall = async (incomingNum?: string) => {
    const targetNum = (incomingNum ?? incomingCall?.number ?? callNumber).trim();
    setIncomingCall(null);
    setCallNumber(targetNum);
    try {
      const res = await activityLogger.track(
        'Voice',
        `ATA (ответ на ${targetNum || 'вызов'})`,
        () => tauriBridge.callAnswer(targetNum, activeModem),
        { activePort: activeModem.activePort, tag: 'TX', backendLogged: true },
      );
      if (res.data) {
        setSnap((prev) => ({ ...prev, callHistory: [res.data, ...prev.callHistory] }));
      }
      callStartedAtRef.current = Date.now();
      setCallActive(true);
      setCallSec(0);
      if (callTimerRef.current !== null) {
        window.clearInterval(callTimerRef.current);
      }
      callTimerRef.current = window.setInterval(() => {
        if (callStartedAtRef.current !== null) {
          setCallSec(Math.max(0, Math.floor((Date.now() - callStartedAtRef.current) / 1000)));
        }
      }, 1000);
      notify(`Разговор начат: ${targetNum || 'Входящий'}`, 'emerald');
    } catch (err) {
      notify(err instanceof Error ? err.message : 'Ошибка ответа на вызов', 'rose');
    }
  };

  const handleRejectCall = async (incomingNum?: string) => {
    const targetNum = (incomingNum ?? incomingCall?.number ?? '').trim();
    setIncomingCall(null);
    try {
      await activityLogger.track(
        'Voice',
        `AT+CHUP (сброс входящего ${targetNum})`,
        () => tauriBridge.callHangup(targetNum, 0),
        { activePort: activeModem.activePort, tag: 'TX', backendLogged: true },
      );
      notify('Входящий вызов сброшен (AT+CHUP)');
    } catch (err) {
      notify(err instanceof Error ? err.message : 'Ошибка сброса вызова', 'rose');
    }
  };

  const handleSendUssd = async (code: string): Promise<boolean> => {
    const trimmed = code.trim();
    if (!trimmed && snap.ussdDcs !== 'CUSD=2') return false;
    if (ussdSendingRef.current) {
      notify('Дождитесь завершения текущего USSD-запроса', 'amber');
      activityLogger.log('DIAG', 'USSD', `Повторный клик USSD пропущен (${trimmed || 'CUSD=2'}): запрос уже выполняется`);
      return false;
    }
    ussdSendingRef.current = true;
    setUssdSending(true);
    try {
      const res = await activityLogger.track(
        'USSD',
        `USSD ${trimmed || 'CUSD=2'} (${snap.ussdDcs})`,
        () => tauriBridge.ussdSend(trimmed, snap.ussdDcs, activeModem.activePort, snap.ussdMode),
        { activePort: activeModem.activePort, tag: 'RX', backendLogged: true },
      );
      setSnap((prev) => {
        const nextLog = [res.data, ...prev.ussdLog].slice(0, 100);
        const isCancel = prev.ussdDcs === 'CUSD=2';
        const nextPresets = isCancel
          ? prev.ussdPresets
          : prev.ussdPresets.map((p) =>
              p.code.trim() === trimmed ? { ...p, lastRunAt: res.data.ts } : p,
            );
        let nextModems = prev.modems;
        const resp = res.data.resp ?? '';
        if (trimmed.includes('100') || resp.toLowerCase().includes('баланс')) {
          const m = resp.match(/(-?\d+(?:[.,]\d{1,2})?)\s*(?:р|руб|₽)/i);
          if (m) {
            const val = Number(m[1].replace(',', '.'));
            if (Number.isFinite(val)) {
              const formatted = `${val.toFixed(2)} ₽`;
              nextModems = prev.modems.map((md) =>
                md.id === prev.activeModemId ? { ...md, balance: formatted } : md,
              );
            }
          }
        }
        return { ...prev, ussdLog: nextLog, ussdPresets: nextPresets, modems: nextModems };
      });
      notify(res.message, 'emerald');
      return true;
    } catch (err) {
      notify(err instanceof Error ? err.message : 'Ошибка USSD', 'rose');
      return false;
    } finally {
      ussdSendingRef.current = false;
      setUssdSending(false);
    }
  };

  const spawnSmsPopup = () => {
    void tauriBridge.testAlertSound('sms').catch((err) => {
      const msg = err instanceof Error ? err.message : String(err);
      activityLogger.log('WARN', 'Sound', `Не удалось проиграть звук SMS: ${msg}`, {
        errorCode: 'SOUND_ALERT_ERR',
      });
    });
    pushPopupAlert({
      id: `p_${Date.now()}`,
      kind: 'sms',
      title: 'Новое SMS (+CMTI)',
      subtitle: '06.МТС Сервис (111)',
      phone: '111',
      body: 'Ваш номер телефона 79894258592',
    });
    activityLogger.log('URC', activeModem.activePort, '+CMTI: "ME",1 · 06.МТС Сервис (111)', {
      activePort: activeModem.activePort,
    });
  };

  const spawnCallPopup = () => {
    void tauriBridge.testAlertSound('call').catch((err) => {
      const msg = err instanceof Error ? err.message : String(err);
      activityLogger.log('WARN', 'Sound', `Не удалось проиграть звук вызова: ${msg}`, {
        errorCode: 'SOUND_ALERT_ERR',
      });
    });
    pushPopupAlert({
      id: `p_${Date.now()}`,
      kind: 'call',
      title: 'Входящий звонок (+CLIP)',
      subtitle: '+78633092360 (хофф)',
      phone: '+78633092360',
      body: '',
    });
    activityLogger.log('URC', activeModem.activePort, '+CLIP: "+78633092360",145', {
      activePort: activeModem.activePort,
    });
  };
  handleToggleCallRef.current = handleToggleCall;
  handleAnswerCallRef.current = handleAnswerCall;
  handleRejectCallRef.current = handleRejectCall;

  const renderModuleScreen = (modId: ConstructorModuleId) => {
    switch (modId) {
      case 'modem':
        return (
          <ModemScreen
            modem={activeModem}
            netMode={snap.netMode}
            usbComp={snap.usbComp}
            ras={snap.ras}
            onSetNetMode={async (mode) => {
              try {
                const res = await activityLogger.track('AT', `AT^SYSCFG (${mode})`, () => tauriBridge.modemSetNetMode(mode), {
                  activePort: activeModem.activePort,
                  tag: 'TX',
                  backendLogged: true,
                });
                setSnap((prev) => ({ ...prev, netMode: res.data }));
                notify(res.message, 'emerald');
              } catch (err) {
                notify(err instanceof Error ? err.message : 'Ошибка смены режима сети', 'rose');
              }
            }}
            onSetUsbComp={async (comp) => {
              try {
                const res = await activityLogger.track('AT', `AT^U2DIAG (${comp})`, () => tauriBridge.modemSetUsbComp(comp), {
                  activePort: activeModem.activePort,
                  tag: 'TX',
                  backendLogged: true,
                });
                setSnap((prev) => ({ ...prev, usbComp: res.data }));
                notify(res.message);
              } catch (err) {
                notify(err instanceof Error ? err.message : 'Ошибка смены USB-композиции', 'rose');
              }
            }}
            onSendNck={async (nck) => {
              try {
                const res = await activityLogger.track(
                  'AT',
                  `AT^CARDLOCK=${nck}`,
                  () => tauriBridge.modemSendNck(nck),
                  { activePort: activeModem.activePort, tag: 'TX', backendLogged: true },
                );
                notify(res.message, 'emerald');
              } catch (err) {
                notify(err instanceof Error ? err.message : 'Ошибка NCK', 'amber');
              }
            }}
            onPowerAction={async (action) => {
              try {
                const res = await activityLogger.track(
                  'Modem',
                  `Power action: ${action}`,
                  () => tauriBridge.modemPowerAction(action),
                  { activePort: activeModem.activePort, tag: action === 'usb_reset' ? 'WARN' : 'TX', backendLogged: true },
                );
                notify(res.message, 'amber');
              } catch (err) {
                notify(err instanceof Error ? err.message : `Ошибка ${action}`, 'rose');
              }
            }}
            onScanPorts={async () => {
              try {
                const res = await activityLogger.track(
                  'COM_SCAN',
                  'Поиск COM-портов',
                  () => tauriBridge.modemScanPorts(snap.modems),
                  { backendLogged: true },
                );
                const list = Array.isArray(res.data) ? res.data : [];
                setSnap((prev) => ({
                  ...prev,
                  modems: list,
                  activeModemId:
                    prev.activeModemId && list.some((m) => m.id === prev.activeModemId)
                      ? prev.activeModemId
                      : (list[0]?.id ?? ''),
                }));
                notify(res.message, list.length ? 'emerald' : 'amber');
              } catch (err) {
                notify(err instanceof Error ? err.message : 'Ошибка поиска COM-портов', 'rose');
              }
            }}
            onCheckBalance={() => void handleSendUssd('*100#')}
            onNotify={notify}
            onChangeRas={(next: RasConfigDto) => setSnap((prev) => ({ ...prev, ras: next }))}
            onUnlockSim={async (pin, puk, newPin) => {
              try {
                const res = await activityLogger.track(
                  'AT',
                  puk ? 'AT+CPIN=***,***' : 'AT+CPIN=***',
                  () => tauriBridge.modemUnlockSim(pin, puk, newPin),
                  { activePort: activeModem.activePort, tag: 'TX', backendLogged: true },
                );
                notify(res.message, 'emerald');
                void refreshTelemetry();
              } catch (err) {
                notify(err instanceof Error ? err.message : 'Ошибка разблокировки SIM', 'rose');
                throw err;
              }
            }}
            onToggleRas={async () => {
              try {
                const res = await activityLogger.track(
                  'RAS',
                  `Переключение RAS (apn=${snap.ras.apn} pass=${snap.ras.pass})`,
                  () => tauriBridge.modemToggleRas(snap.ras),
                  { backendLogged: true },
                );
                setSnap((prev) => ({ ...prev, ras: res.data }));
                notify(res.message, res.data.connected ? 'emerald' : 'cyan');
              } catch (err) {
                notify(err instanceof Error ? err.message : 'Ошибка RAS', 'rose');
              }
            }}
          />
        );
      case 'multimodem':
        return (
          <MultimodemScreen
            modems={snap.modems}
            activeModemId={snap.activeModemId}
            multiMode={multiMode}
            multiScenario={multiScenario}
            scenarioNames={snap.scenarioNames}
            multiRunning={multiRunning}
            onSetMode={setMultiMode}
            onSetScenario={setMultiScenario}
            onToggleChecked={(id) =>
              setSnap((prev) => ({
                ...prev,
                modems: prev.modems.map((m) => (m.id === id ? { ...m, checked: !m.checked } : m)),
              }))
            }
            onSelectActive={async (id, openModem) => {
              try {
                await tauriBridge.modemSetActive(id);
                setSnap((prev) => ({ ...prev, activeModemId: id }));
                if (openModem) setActiveTab('modem');
              } catch (err) {
                notify(err instanceof Error ? err.message : 'Ошибка выбора модема', 'rose');
              }
            }}
            onRenameActive={async (name) => {
              if (!snap.modems.length || activeModem.id === 'none') {
                return notify('Сначала подключите модем', 'amber');
              }
              if (!name.trim()) return notify('Введите имя модема', 'amber');
              try {
                const res = await activityLogger.track(
                  'MultiModem',
                  `Переименование ${activeModem.activePort} -> ${name}`,
                  () => tauriBridge.multimodemRename(activeModem.id, name, snap.modems),
                  { backendLogged: true },
                );
                setSnap((prev) => ({ ...prev, modems: res.data }));
                notify(res.message, 'emerald');
              } catch (err) {
                notify(err instanceof Error ? err.message : 'Ошибка переименования', 'rose');
              }
            }}
            onRunBatch={async () => {
              const ids = snap.modems.filter((m) => m.checked).map((m) => m.id);
              if (!ids.length) return notify('Отметьте модемы', 'amber');
              setMultiRunning(true);
              try {
                const res = await activityLogger.track(
                  'MultiModem',
                  `Пакетный запуск «${multiScenario}»`,
                  () => tauriBridge.multimodemRunBatch(ids, multiMode, multiScenario),
                  { backendLogged: true },
                );
                notify(res.message, 'emerald');
              } catch (err) {
                notify(err instanceof Error ? err.message : 'Ошибка пакетного запуска', 'rose');
              } finally {
                window.setTimeout(() => setMultiRunning(false), 900);
              }
            }}
          />
        );
      case 'sms':
        return (
          <SmsScreen
            messages={snap.smsMessages}
            counters={snap.smsCounters}
            autoOffload={snap.settings.smsAutoDb}
            draftTo={smsDraftTo}
            draftText={smsDraftText}
            onChangeDraftTo={setSmsDraftTo}
            onChangeDraftText={setSmsDraftText}
            onToggleAutoOffload={async () => {
              const nextSettings = {
                ...snap.settings,
                smsAutoDb: !snap.settings.smsAutoDb,
              };
              setSnap((prev) => ({ ...prev, settings: nextSettings }));
              try {
                const res = await activityLogger.track(
                  'Settings',
                  'Автовыгрузка SMS',
                  () => tauriBridge.settingsSave(nextSettings),
                  { backendLogged: true },
                );
                setSnap((prev) => ({ ...prev, settings: res.data }));
                notify(
                  nextSettings.smsAutoDb
                    ? 'Автовыгрузка SMS при подключении и +CMTI включена'
                    : 'Автовыгрузка SMS отключена',
                  'emerald',
                );
              } catch (err) {
                notify(err instanceof Error ? err.message : 'Ошибка сохранения настройки', 'amber');
              }
            }}
            onCheckSim={async () => {
              try {
                const res = await activityLogger.track('SMS', 'AT+CPMS?', () => tauriBridge.smsCheckSim(snap.smsCounters), { tag: 'TX', backendLogged: true });
                setSnap((prev) => ({ ...prev, smsCounters: res.data }));
                notify(res.message);
              } catch (err) {
                notify(err instanceof Error ? err.message : 'Ошибка проверки SIM', 'rose');
              }
            }}
            onSyncAll={async () => {
              try {
                const res = await activityLogger.track(
                  'SMS',
                  'Синхр. SM+ME -> SQLite',
                  () => tauriBridge.smsSyncAll(snap.smsCounters, snap.smsMessages),
                  { backendLogged: true },
                );
                setSnap((prev) => ({
                  ...prev,
                  smsCounters: res.data.counters,
                  smsMessages: res.data.messages,
                }));
                notify(res.message, 'emerald');
              } catch (err) {
                notify(err instanceof Error ? err.message : 'Ошибка синхронизации SMS', 'rose');
              }
            }}
            onClearSim={async () => {
              try {
                const res = await activityLogger.track('SMS', 'AT+CMGD=1,4 очистка SIM', () => tauriBridge.smsClearSim(snap.smsCounters), { tag: 'WARN', backendLogged: true });
                setSnap((prev) => ({ ...prev, smsCounters: res.data }));
                notify(res.message, 'amber');
              } catch (err) {
                notify(err instanceof Error ? err.message : 'Ошибка очистки SIM', 'rose');
              }
            }}
            onToggleSelect={(id) =>
              setSnap((prev) => ({
                ...prev,
                smsMessages: prev.smsMessages.map((m) => (m.id === id ? { ...m, selected: !m.selected } : m)),
              }))
            }
            onSelectAll={(folder) =>
              setSnap((prev) => ({
                ...prev,
                smsMessages: prev.smsMessages.map((m) => (m.folder === folder ? { ...m, selected: true } : m)),
              }))
            }
            onDeleteSelected={async (folder) => {
              const ids = snap.smsMessages.filter((m) => m.folder === folder && m.selected).map((m) => m.id);
              if (!ids.length) return notify('Нет выделенных SMS', 'amber');
              try {
                await activityLogger.track(
                  'SMS',
                  `Удаление ${ids.length} SMS из ${folder}`,
                  () => tauriBridge.smsDeleteSelected(folder, ids),
                  { backendLogged: true },
                );
                setSnap((prev) => {
                  const next = prev.smsMessages.filter((m) => !(m.folder === folder && ids.includes(m.id)));
                  return { ...prev, smsMessages: next, smsCounters: { ...prev.smsCounters, dbTotal: next.length } };
                });
                notify(`Удалено: ${ids.length}`);
              } catch (err) {
                notify(err instanceof Error ? err.message : 'Ошибка удаления SMS', 'rose');
              }
            }}
            onMarkRead={async (id) => {
              try {
                await tauriBridge.smsMarkRead(id);
                setSnap((prev) => ({
                  ...prev,
                  smsMessages: prev.smsMessages.map((m) => (m.id === id ? { ...m, unread: false } : m)),
                }));
              } catch (err) {
                notify(err instanceof Error ? err.message : 'Ошибка отметки SMS', 'rose');
              }
            }}
            onMoveTrash={async (id) => {
              try {
                await tauriBridge.smsMoveTrash(id);
                setSnap((prev) => ({
                  ...prev,
                  smsMessages: prev.smsMessages.map((m) => (m.id === id ? { ...m, folder: 'trash', unread: false, selected: false } : m)),
                }));
                notify('Перемещено в корзину');
              } catch (err) {
                notify(err instanceof Error ? err.message : 'Ошибка переноса в корзину', 'rose');
              }
            }}
            onSaveDraft={async () => {
              if (!smsDraftText.trim()) return notify('Введите текст черновика', 'amber');
              try {
                const res = await tauriBridge.smsSaveDraft(smsDraftTo, smsDraftText);
                setSnap((prev) => {
                  const next = [res.data, ...prev.smsMessages];
                  return { ...prev, smsMessages: next, smsCounters: { ...prev.smsCounters, dbTotal: next.length } };
                });
                setSmsDraftText('');
                notify(res.message, 'emerald');
              } catch (err) {
                notify(err instanceof Error ? err.message : 'Ошибка сохранения черновика', 'rose');
              }
            }}
            onCallSender={(phone) => {
              setCallNumber(phone);
              setActiveTab('calls');
            }}
            onSendSms={async () => {
              if (!smsDraftTo.trim() || !smsDraftText.trim()) return notify('Введите номер и текст SMS', 'amber');
              try {
                const res = await activityLogger.track(
                  'SMS',
                  `AT+CMGS="${smsDraftTo.trim()}"`,
                  () => tauriBridge.smsSend(smsDraftTo, smsDraftText, activeModem),
                  { activePort: activeModem.activePort, tag: 'TX', backendLogged: true },
                );
                setSnap((prev) => {
                  const next = [res.data, ...prev.smsMessages];
                  return { ...prev, smsMessages: next, smsCounters: { ...prev.smsCounters, dbTotal: next.length } };
                });
                setSmsDraftText('');
                notify(res.message, 'emerald');
              } catch (err) {
                notify(err instanceof Error ? err.message : 'Ошибка отправки SMS', 'rose');
              }
            }}
          />
        );
      case 'ussd':
        return (
          <UssdScreen
            ussdMode={snap.ussdMode}
            ussdDcs={snap.ussdDcs}
            ussdLog={snap.ussdLog}
            presets={snap.ussdPresets}
            onSetMode={(m) => setSnap((prev) => ({ ...prev, ussdMode: m }))}
            onSetDcs={(d) => setSnap((prev) => ({ ...prev, ussdDcs: d }))}
            onClearLog={async () => {
              try {
                await tauriBridge.ussdClearHistory();
                setSnap((prev) => ({ ...prev, ussdLog: [] }));
                notify('История USSD очищена', 'emerald');
              } catch (err) {
                notify(err instanceof Error ? err.message : 'Ошибка очистки истории USSD', 'rose');
              }
            }}
            onSend={handleSendUssd}
            onTogglePreset={async (id) => {
              const target = snap.ussdPresets.find((p) => p.id === id);
              if (!target) return;
              const nextChecked = !target.checked;
              setSnap((prev) => ({
                ...prev,
                ussdPresets: prev.ussdPresets.map((p) => (p.id === id ? { ...p, checked: nextChecked } : p)),
              }));
              try {
                await tauriBridge.ussdTogglePreset(id, nextChecked);
              } catch (err) {
                notify(err instanceof Error ? err.message : 'Ошибка сохранения флага USSD', 'rose');
              }
            }}
            onAddPreset={async (title, code, checked = true) => {
              if (!title.trim() || !code.trim()) return notify('Заполните название и код', 'amber');
              try {
                const res = await tauriBridge.ussdSavePreset(title, code, snap.ussdDcs, checked);
                setSnap((prev) => ({ ...prev, ussdPresets: [...prev.ussdPresets, res.data] }));
                if (checked) notify(res.message, 'emerald');
              } catch (err) {
                notify(err instanceof Error ? err.message : 'Ошибка сохранения USSD-пресета', 'rose');
              }
            }}
            onDeletePreset={async (id) => {
              try {
                await tauriBridge.ussdDeletePreset(id);
                setSnap((prev) => ({
                  ...prev,
                  ussdPresets: prev.ussdPresets
                    .filter((p) => p.id !== id)
                    .map((p, idx) => ({ ...p, id: `u${idx + 1}` })),
                }));
              } catch (err) {
                notify(err instanceof Error ? err.message : 'Ошибка удаления USSD-пресета', 'rose');
              }
            }}
            busy={ussdSending}
            onNotify={notify}
            onRunBatch={(pauseSec, repeats) => {
              const selected = snap.ussdPresets.filter((p) => p.checked);
              if (!selected.length) return notify('Нет отмеченных команд', 'amber');
              if (ussdSendingRef.current) {
                notify('Дождитесь завершения текущего USSD-запроса', 'amber');
                return;
              }
              const safePauseMs = Math.max(1, Math.min(60, pauseSec)) * 1000;
              const safeRepeats = Math.max(1, Math.min(10, repeats));
              const total = selected.length * safeRepeats;
              const batchT0 = performance.now();
              activityLogger.log(
                'INFO',
                'USSD_Batch',
                `Старт пакетного USSD: команд=${selected.length}, повторов=${safeRepeats} (всего=${total}), пауза=${safePauseMs / 1000}с`,
                { activePort: activeModem.activePort },
              );
              notify(`Запущен пакет: ${total} запросов (пауза ${safePauseMs / 1000}с)`, 'cyan');
              void (async () => {
                let okCount = 0;
                let errCount = 0;
                for (let r = 0; r < safeRepeats; r += 1) {
                  for (let i = 0; i < selected.length; i += 1) {
                    const ok = await handleSendUssd(selected[i].code);
                    if (ok) okCount += 1;
                    else errCount += 1;
                    const isLast = r === safeRepeats - 1 && i === selected.length - 1;
                    if (!isLast) {
                      await new Promise((resolve) => window.setTimeout(resolve, safePauseMs));
                    }
                  }
                }
                const durationMs = Math.round(performance.now() - batchT0);
                activityLogger.log(
                  errCount > 0 ? 'WARN' : 'INFO',
                  'USSD_Batch',
                  `Пакетный USSD завершён: всего=${total}, успешно=${okCount}, ошибок=${errCount}, пауза=${safePauseMs / 1000}с`,
                  { activePort: activeModem.activePort, durationMs },
                );
                notify(`Пакет USSD завершён (${okCount}/${total})`, errCount > 0 ? 'amber' : 'emerald');
              })();
            }}
          />
        );
      case 'calls':
        return (
          <CallsScreen
            activeModem={activeModem}
            callNumber={callNumber}
            callActive={callActive}
            callSec={callSec}
            callHistory={snap.callHistory}
            wavFiles={snap.wavFiles}
            audioOutputs={audioOutputs}
            incomingCall={incomingCall}
            onChangeNumber={setCallNumber}
            onToggleCall={() => void handleToggleCall()}
            onAnswerCall={(num) => void handleAnswerCall(num)}
            onRejectCall={(num) => void handleRejectCall(num)}
            onDialNumber={(num) => void handleToggleCall(num)}
            onSmsNumber={(num) => {
              setSmsDraftTo(num);
              setActiveTab('sms');
            }}
            onDeleteCall={async (id) => {
              try {
                await tauriBridge.callDelete(id);
                setSnap((prev) => ({ ...prev, callHistory: prev.callHistory.filter((h) => h.id !== id) }));
                notify('Запись удалена');
              } catch (err) {
                notify(err instanceof Error ? err.message : 'Ошибка удаления звонка', 'rose');
              }
            }}
            onClearCalls={async () => {
              try {
                const res = await tauriBridge.callClearAll();
                setSnap((prev) => ({ ...prev, callHistory: [] }));
                notify(res.message, 'amber');
              } catch (err) {
                notify(err instanceof Error ? err.message : 'Ошибка очистки журнала', 'rose');
              }
            }}
            onDtmf={async (tone) => {
              if (callActive) {
                try {
                  const res = await activityLogger.track('Voice', `AT+VTS="${tone}"`, () => tauriBridge.callDtmf(tone), { tag: 'TX', backendLogged: true });
                  notify(res.message);
                } catch (err) {
                  notify(err instanceof Error ? err.message : 'Ошибка DTMF', 'rose');
                }
              } else {
                setCallNumber((n) => {
                  const next = n + tone;
                  activityLogger.log('DIAG', 'Dialpad', `key='${tone}' callActive=false len=${n.length}->${next.length}`, { activePort: activeModem.activePort });
                  return next;
                });
              }
            }}
            onCheckCvoice={async () => {
              try {
                const res = await activityLogger.track('Voice', 'AT^CVOICE?', () => tauriBridge.callCheckCvoice(), { tag: 'TX', backendLogged: true });
                notify(res.message, 'emerald');
              } catch (err) {
                notify(err instanceof Error ? err.message : 'Ошибка AT^CVOICE?', 'rose');
              }
            }}
            onSetCvoiceZero={async () => {
              try {
                const res = await activityLogger.track('Voice', 'AT^CVOICE=0', () => tauriBridge.callSetCvoiceZero(), { tag: 'TX', backendLogged: true });
                notify(res.message, 'emerald');
              } catch (err) {
                notify(err instanceof Error ? err.message : 'Ошибка AT^CVOICE=0', 'rose');
              }
            }}
            onRefreshAudioDevices={async () => {
              try {
                const res = await tauriBridge.callListAudioDevices();
                const outputs = res.data.outputs.length ? res.data.outputs : ['По умолчанию'];
                setAudioOutputs(outputs);
                notify(`Найдено аудиовыходов: ${outputs.length}`, 'emerald');
              } catch (err) {
                notify(err instanceof Error ? err.message : 'Ошибка опроса аудиоустройств', 'rose');
              }
            }}
            onSelectAudioOutput={async (dev) => {
              try {
                const res = await tauriBridge.callSetAudioDevice(dev);
                notify(res.message, 'cyan');
              } catch (err) {
                notify(err instanceof Error ? err.message : 'Ошибка выбора аудиоустройства', 'rose');
              }
            }}
            onQuickAddContact={async (num) => {
              try {
                const res = await tauriBridge.contactsAdd(`Контакт ${num.slice(-4)}`, num, 'sqlite', 0);
                setSnap((prev) => ({
                  ...prev,
                  contacts: [res.data, ...prev.contacts],
                  callHistory: prev.callHistory.map((h) => (h.number === num ? { ...h, inContacts: true } : h)),
                }));
                notify('Добавлен в SQLite', 'emerald');
              } catch (err) {
                notify(err instanceof Error ? err.message : 'Ошибка добавления контакта', 'rose');
              }
            }}
            onRecordWav={async (name) => {
              try {
                const res = await tauriBridge.callWavRecord(name);
                setSnap((prev) => ({ ...prev, wavFiles: [...prev.wavFiles.filter((w) => w.name !== res.data.name), res.data] }));
                notify(res.message, 'emerald');
              } catch (err) {
                notify(err instanceof Error ? err.message : 'Ошибка записи WAV', 'rose');
              }
            }}
            onWavRecordStart={async (name) => {
              const res = await tauriBridge.callWavRecordStart(name);
              notify(res.message, 'cyan');
            }}
            onWavRecordStop={async (): Promise<WavFileDto | null> => {
              const res = await tauriBridge.callWavRecordStop();
              setSnap((prev) => ({ ...prev, wavFiles: [...prev.wavFiles.filter((w) => w.name !== res.data.name), res.data] }));
              notify(res.message, 'emerald');
              return res.data;
            }}
            onImportWav={async (file) => {
              if (file.size > 5 * 1024 * 1024) {
                notify('Файл WAV превышает 5 МБ (используйте короткие фразы 8 кГц моно)', 'amber');
                return;
              }
              try {
                const buf = await file.arrayBuffer();
                const bytes = Array.from(new Uint8Array(buf));
                const res = await tauriBridge.callWavImport(file.name, bytes);
                setSnap((prev) => ({ ...prev, wavFiles: [...prev.wavFiles.filter((w) => w.name !== res.data.name), res.data] }));
                notify(res.message, 'emerald');
              } catch (err) {
                notify(err instanceof Error ? err.message : 'Ошибка импорта WAV', 'rose');
              }
            }}
            onRefreshWav={async () => {
              try {
                const res = await tauriBridge.callWavList(snap.wavFiles);
                setSnap((prev) => ({ ...prev, wavFiles: res.data }));
                notify(res.message, 'cyan');
              } catch (err) {
                notify(err instanceof Error ? err.message : 'Ошибка обновления WAV', 'rose');
              }
            }}
            onPlayWav={async (name, volume) => {
              try {
                const res = await tauriBridge.callWavPlay(name, volume);
                notify(res.message, 'cyan');
              } catch (err) {
                notify(err instanceof Error ? err.message : 'Ошибка воспроизведения WAV', 'rose');
              }
            }}
            onInjectWav={async (name) => {
              try {
                const res = await tauriBridge.callWavInject(name);
                notify(res.message, 'emerald');
              } catch (err) {
                notify(err instanceof Error ? err.message : 'Ошибка передачи WAV в линию', 'rose');
              }
            }}
            onDeleteWav={async (name) => {
              try {
                await tauriBridge.callWavDelete(name);
                setSnap((prev) => ({ ...prev, wavFiles: prev.wavFiles.filter((w) => w.name !== name) }));
                notify(`Удалено: ${name}`);
              } catch (err) {
                notify(err instanceof Error ? err.message : 'Ошибка удаления WAV', 'rose');
              }
            }}
            onNotify={notify}
          />
        );
      case 'scenarios': {
        const applyListState = (st: ScenarioListStateDto) => {
          const active = st.items[st.activeIndex] ?? st.items[0];
          setSnap((prev) => ({
            ...prev,
            scenarios: st.items,
            activeScenarioIdx: st.activeIndex,
            scenarioNames: st.items.map((x) => x.name),
            scenarioName: active?.name ?? prev.scenarioName,
            scenarioOp: active?.opFilter ?? '',
            scenarioAutoStart: active?.autoStart ?? false,
            scenarioContinueOnErr: active?.continueOnErr ?? true,
            scenarioSteps: active?.steps ?? [],
          }));
        };
        const currentScenarios =
          snap.scenarios && snap.scenarios.length > 0
            ? snap.scenarios
            : [
                {
                  id: 'sc_0',
                  name: snap.scenarioName,
                  opFilter: snap.scenarioOp,
                  autoStart: snap.scenarioAutoStart,
                  continueOnErr: snap.scenarioContinueOnErr,
                  steps: snap.scenarioSteps,
                },
              ];
        const currentIdx = snap.activeScenarioIdx ?? 0;

        return (
          <ScenariosScreen
            scenarios={currentScenarios}
            activeScenarioIdx={currentIdx}
            name={snap.scenarioName}
            opFilter={snap.scenarioOp}
            autoStart={snap.scenarioAutoStart}
            continueOnErr={snap.scenarioContinueOnErr}
            steps={snap.scenarioSteps}
            running={scenarioRunning}
            progress={scenarioProgress}
            excelPreset={snap.excelPreset}
            excelPresets={snap.excelPresets}
            excelCols={snap.excelCols}
            excelPresetCols={snap.excelPresetCols}
            runs={snap.scenarioRuns}
            wavFiles={snap.wavFiles}
            ussdPresets={snap.ussdPresets}
            contacts={snap.contacts}
            topBarPresetIds={snap.settings.topBarPresetIds ?? []}
            customTemplates={snap.settings.customStepTemplates ?? []}
            busyStepId={topBarBusyId}
            vadRmsThreshold={snap.settings.vadRmsThreshold ?? 380}
            vadMaxWaitSec={snap.settings.vadMaxWaitSec ?? 45}
            muteMicInScenario={snap.settings.muteMicInScenario ?? true}
            stepRunStates={stepRunStatesByScenario[currentScenarios[currentIdx]?.id ?? 'sc_0']}
            onSaveVadSettings={(nextVad) => {
              const nextSettings = {
                ...snapRef.current.settings,
                ...nextVad,
              };
              setSnap((prev) => ({ ...prev, settings: nextSettings }));
              void tauriBridge
                .settingsSave(nextSettings)
                .then(() => notify('Настройки VAD сохранены', 'emerald'))
                .catch((err) =>
                  notify(err instanceof Error ? err.message : 'Ошибка сохранения VAD', 'rose'),
                );
            }}
            onWavRecordStart={async (wavStem) => {
              const res = await tauriBridge.callWavRecordStart(wavStem);
              notify(res.message, 'cyan');
            }}
            onWavRecordStop={async (): Promise<WavFileDto | null> => {
              const res = await tauriBridge.callWavRecordStop();
              setSnap((prev) => ({ ...prev, wavFiles: [...prev.wavFiles.filter((w) => w.name !== res.data.name), res.data] }));
              notify(res.message, 'emerald');
              return res.data;
            }}
            onImportWav={async (file) => {
              if (file.size > 5 * 1024 * 1024) {
                notify('Файл WAV превышает 5 МБ (используйте короткие фразы 8 кГц моно)', 'amber');
                return;
              }
              const buf = await file.arrayBuffer();
              const bytes = Array.from(new Uint8Array(buf));
              const res = await tauriBridge.callWavImport(file.name, bytes);
              setSnap((prev) => ({ ...prev, wavFiles: [...prev.wavFiles.filter((w) => w.name !== res.data.name), res.data] }));
              notify(res.message, 'emerald');
            }}
            onRefreshWav={async () => {
              const res = await tauriBridge.callWavList(snap.wavFiles);
              setSnap((prev) => ({ ...prev, wavFiles: res.data }));
              notify(res.message, 'cyan');
            }}
            onPlayWav={async (wavName, volume = 80) => {
              const res = await tauriBridge.callWavPlay(wavName, volume);
              notify(res.message, 'cyan');
            }}
            onDeleteWav={async (wavName) => {
              await tauriBridge.callWavDelete(wavName);
              setSnap((prev) => ({ ...prev, wavFiles: prev.wavFiles.filter((w) => w.name !== wavName) }));
              notify(`Удалено: ${wavName}`);
            }}
            onToggleTopBarPreset={handleToggleTopBarPreset}
            onToggleCustomTemplate={handleToggleCustomStepTemplate}
            onExecuteStep={handleExecuteStepFromScreen}
            onSelectScenario={async (idx) => {
              try {
                const res = await tauriBridge.scenarioSelect(idx, currentScenarios);
                applyListState(res.data);
              } catch (err) {
                notify(err instanceof Error ? err.message : 'Ошибка переключения сценария', 'rose');
              }
            }}
            onCreateScenario={async (newName) => {
              try {
                const res = await tauriBridge.scenarioCreate(newName, currentScenarios);
                applyListState(res.data);
                notify(res.message, 'emerald');
              } catch (err) {
                notify(err instanceof Error ? err.message : 'Ошибка создания сценария', 'rose');
              }
            }}
            onDuplicateScenario={async (idx) => {
              try {
                const res = await tauriBridge.scenarioDuplicate(idx, currentScenarios);
                applyListState(res.data);
                notify(res.message, 'emerald');
              } catch (err) {
                notify(err instanceof Error ? err.message : 'Ошибка дублирования сценария', 'rose');
              }
            }}
            onMoveScenario={async (fromIdx, toIdx) => {
              try {
                const res = await tauriBridge.scenarioMove(
                  fromIdx,
                  toIdx,
                  currentScenarios,
                  currentIdx,
                );
                applyListState(res.data);
                notify(res.message, 'cyan');
              } catch (err) {
                notify(err instanceof Error ? err.message : 'Ошибка перемещения сценария', 'rose');
              }
            }}
            onDeleteScenario={async (idx) => {
              try {
                const res = await tauriBridge.scenarioDelete(idx, currentScenarios);
                applyListState(res.data);
                notify(res.message, 'amber');
              } catch (err) {
                notify(err instanceof Error ? err.message : 'Ошибка удаления сценария', 'rose');
              }
            }}
            onSaveHeader={async (name, op, autoStart, cont) => {
              try {
                await tauriBridge.scenarioSaveHeader(name, op, autoStart, cont);
                setSnap((prev) => {
                  const list = (prev.scenarios ?? currentScenarios).map((s, i) =>
                    i === (prev.activeScenarioIdx ?? 0)
                      ? { ...s, name, opFilter: op, autoStart, continueOnErr: cont }
                      : s,
                  );
                  return {
                    ...prev,
                    scenarios: list,
                    scenarioNames: list.map((x) => x.name),
                    scenarioName: name,
                    scenarioOp: op,
                    scenarioAutoStart: autoStart,
                    scenarioContinueOnErr: cont,
                  };
                });
              } catch (err) {
                notify(err instanceof Error ? err.message : 'Ошибка сохранения шапки сценария', 'rose');
              }
            }}
            onSaveSteps={async (steps: ScenarioStepDto[]) => {
              const curIdx = snapRef.current.activeScenarioIdx ?? 0;
              const curSteps =
                snapRef.current.scenarios?.[curIdx]?.steps ?? snapRef.current.scenarioSteps;
              if (JSON.stringify(curSteps) === JSON.stringify(steps)) {
                return;
              }
              try {
                await tauriBridge.scenarioSaveSteps(steps);
                setSnap((prev) => {
                  const list = (prev.scenarios ?? currentScenarios).map((s, i) =>
                    i === (prev.activeScenarioIdx ?? 0) ? { ...s, steps } : s,
                  );
                  return { ...prev, scenarios: list, scenarioSteps: steps };
                });
              } catch (err) {
                notify(err instanceof Error ? err.message : 'Ошибка сохранения шагов сценария', 'rose');
              }
            }}
            onRun={async () => {
              if (scenarioRunning) return;
              if (ussdSendingRef.current) {
                notify('Дождитесь завершения USSD-запроса перед запуском сценария', 'amber');
                activityLogger.log('DIAG', 'Scenario', 'Старт сценария отложен: идёт активный USSD-запрос');
                return;
              }
              const runScId = currentScenarios[currentIdx]?.id ?? 'sc_0';
              setStepRunStatesByScenario((prev) => ({ ...prev, [runScId]: {} }));
              setScenarioRunning(true);
              setScenarioProgress({ modemId: activeModem.id, pct: 2, text: `Запуск «${snap.scenarioName}»...` });
              try {
                const res = await activityLogger.track(
                  'Scenario',
                  `Запуск «${snap.scenarioName}»`,
                  () => tauriBridge.scenarioRun(activeModem),
                  { backendLogged: true },
                );
                setSnap((prev) => {
                  const first = prev.scenarioRuns[0];
                  const isDup = first && first.ts === res.data.ts && first.cachedLabel === res.data.cachedLabel;
                  return {
                    ...prev,
                    scenarioRuns: isDup
                      ? [res.data, ...prev.scenarioRuns.slice(1)]
                      : [res.data, ...prev.scenarioRuns],
                  };
                });
                setScenarioProgress({ modemId: activeModem.id, pct: 100, text: res.message });
                const runToastVariant =
                  res.data.status === 'СОВПАЛ' || res.data.status === 'БЕЗ ПРОВЕРКИ'
                    ? 'emerald'
                    : res.data.status === 'ОЖИДАЕТ SMS'
                      ? 'cyan'
                      : res.data.status === 'НЕ СОВПАЛ'
                        ? 'rose'
                        : 'amber';
                notify(res.message, runToastVariant);
              } catch (err) {
                const msg = err instanceof Error ? err.message : 'Ошибка выполнения сценария';
                setScenarioProgress({ modemId: activeModem.id, pct: 0, text: `Ошибка: ${msg}` });
                notify(msg, 'rose');
              } finally {
                setScenarioRunning(false);
              }
            }}
            onStop={handleStopExecution}
            onSaveExcel={async (preset, presets, cols: ExcelColumnDto[]) => {
              try {
                await tauriBridge.excelSaveColumns(preset, presets, cols);
                setSnap((prev) => {
                  const nextMap: Record<string, ExcelColumnDto[]> = {};
                  presets.forEach((pName) => {
                    if (pName === preset) nextMap[pName] = cols;
                    else if (prev.excelPresetCols?.[pName]) nextMap[pName] = prev.excelPresetCols[pName];
                  });
                  return { ...prev, excelPreset: preset, excelPresets: presets, excelCols: cols, excelPresetCols: nextMap };
                });
              } catch (err) {
                notify(err instanceof Error ? err.message : 'Ошибка сохранения колонок Excel', 'rose');
              }
            }}
            onRebuildExcel={async () => {
              try {
                const res = await activityLogger.track(
                  'Excel',
                  'Пересборка scenario_results.xlsx',
                  () => tauriBridge.excelRebuild(),
                  { backendLogged: true },
                );
                notify(res.message, 'emerald');
              } catch (err) {
                notify(err instanceof Error ? err.message : 'Ошибка пересборки Excel', 'rose');
              }
            }}
            onNotify={notify}
          />
        );
      }
      case 'tasks':
        return renderModuleScreen('scenarios');
      case 'contacts':
        return (
          <ContactsScreen
            contacts={snap.contacts}
            onAdd={async (name, phone, target, extra) => {
              if (!name.trim() || !phone.trim()) return notify('Введите имя и номер', 'amber');
              try {
                const simCount = snap.contacts.filter((c) => c.source === 'SIM').length;
                const res = await activityLogger.track(
                  'Contacts',
                  `Добавлен контакт ${name} (${target})`,
                  () => tauriBridge.contactsAdd(name, phone, target, simCount, extra),
                  { backendLogged: true },
                );
                setSnap((prev) => ({ ...prev, contacts: [res.data, ...prev.contacts] }));
                notify(res.message, 'emerald');
              } catch (err) {
                notify(err instanceof Error ? err.message : 'Ошибка добавления контакта', 'rose');
              }
            }}
            onUpdate={async (id, name, phone, extra) => {
              if (!name.trim() || !phone.trim()) return notify('Введите имя и номер', 'amber');
              try {
                const res = await activityLogger.track(
                  'Contacts',
                  `Обновлён контакт ${name}`,
                  () => tauriBridge.contactsUpdate(id, name, phone, extra),
                  { backendLogged: true },
                );
                setSnap((prev) => ({
                  ...prev,
                  contacts: prev.contacts.map((c) => (c.id === id ? res.data : c)),
                }));
                notify(res.message, 'emerald');
              } catch (err) {
                notify(err instanceof Error ? err.message : 'Ошибка обновления контакта', 'rose');
              }
            }}
            onDelete={async (id) => {
              try {
                await tauriBridge.contactsDelete(id);
                setSnap((prev) => ({ ...prev, contacts: prev.contacts.filter((c) => c.id !== id) }));
                notify('Контакт удалён');
              } catch (err) {
                notify(err instanceof Error ? err.message : 'Ошибка удаления контакта', 'rose');
              }
            }}
            onCall={(phone) => {
              setCallNumber(phone);
              setActiveTab('calls');
            }}
            onSms={(phone) => {
              setSmsDraftTo(phone);
              setActiveTab('sms');
            }}
            onNotify={notify}
          />
        );
      case 'at':
        return (
          <AtTerminalScreen
            lines={atLines}
            onClear={async () => {
              try {
                await tauriBridge.atClearHistory();
                setAtLines([]);
                notify('История AT-терминала очищена', 'emerald');
              } catch (err) {
                notify(err instanceof Error ? err.message : 'Ошибка очистки истории AT', 'rose');
              }
            }}
            onSend={async (cmd) => {
              const c = cmd.trim().toUpperCase();
              if (!c) return;
              try {
                const res = await activityLogger.track(
                  'AT',
                  c,
                  () => tauriBridge.atSendCommand(c, activeModem),
                  { activePort: activeModem.activePort, tag: 'TX', backendLogged: true },
                );
                setAtLines((prev) => [...prev, `[${nowTimeStr()}] > ${c}`, ...res.data, '']);
              } catch (err) {
                const msg = err instanceof Error ? err.message : String(err);
                setAtLines((prev) => [...prev, `[${nowTimeStr()}] > ${c}`, `ERROR: ${msg}`, '']);
                notify(msg, 'rose');
              }
            }}
          />
        );
      case 'debug':
        return (
          <DebugScreen
            version={snap.version}
            crashLog={debugTelemetry?.crashLog ?? snap.crashLog}
            resources={debugTelemetry?.resources ?? snap.resources}
            subsystems={debugTelemetry?.subsystems ?? snap.subsystems}
            env={debugTelemetry?.env ?? null}
            portDiagnostics={debugTelemetry?.portDiagnostics ?? []}
            page={activityPage}
            scope={logScope}
            tagFilter={logTag}
            livePolling={debugLive}
            onToggleLivePolling={() => setDebugLive((v) => !v)}
            onChangeScope={(sc) => {
              logScopeRef.current = sc;
              logLimitRef.current = 200;
              setLogScope(sc);
              setLogLimit(200);
              void refreshActivity(sc, logTagRef.current, 200);
            }}
            onChangeTag={(tg) => {
              logTagRef.current = tg;
              setLogTag(tg);
              void refreshActivity(logScopeRef.current, tg, logLimitRef.current);
            }}
            onRefresh={() => {
              void refreshTelemetry();
              void refreshActivity();
            }}
            onLoadMore={() => {
              const next = logLimitRef.current + 200;
              logLimitRef.current = next;
              setLogLimit(next);
              void refreshActivity(logScopeRef.current, logTagRef.current, next);
            }}
            onClearSession={async () => {
              try {
                await tauriBridge.activityClearSession();
                await refreshActivity();
                notify('Журнал текущей сессии очищен');
              } catch (err) {
                notify(err instanceof Error ? err.message : 'Ошибка очистки журнала', 'rose');
              }
            }}
            onRunFullDiag={async () => {
              try {
                const res = await activityLogger.track(
                  'Diagnostics',
                  'Полная AT-диагностика (15 команд)',
                  () => tauriBridge.debugRunFullDiag(activeModem.activePort),
                  { activePort: activeModem.activePort, tag: 'DIAG', backendLogged: true },
                );
                await refreshTelemetry();
                await refreshActivity();
                notify(res.message, 'emerald');
              } catch (err) {
                notify(err instanceof Error ? err.message : 'Ошибка AT-диагностики', 'rose');
              }
            }}
            onScanPorts={async () => {
              try {
                const res = await activityLogger.track(
                  'COM_SCAN',
                  'Поиск COM из отладчика',
                  () => tauriBridge.modemScanPorts(snap.modems),
                  { backendLogged: true },
                );
                const list = Array.isArray(res.data) ? res.data : [];
                setSnap((prev) => ({
                  ...prev,
                  modems: list,
                  activeModemId:
                    prev.activeModemId && list.some((m) => m.id === prev.activeModemId)
                      ? prev.activeModemId
                      : (list[0]?.id ?? ''),
                }));
                await refreshTelemetry();
                await refreshActivity();
                notify(res.message, list.length ? 'emerald' : 'amber');
              } catch (err) {
                notify(err instanceof Error ? err.message : 'Ошибка поиска COM-портов', 'rose');
              }
            }}
            onMarkF8={() => void markF8()}
            onCopyFullSession={() => void handleCopyFullSession()}
            onCaptureF9={() => void captureF9()}
            onRestartApp={() => void handleRestartApp()}
            onExportBundle={async () => {
              try {
                const res = await activityLogger.track(
                  'Monitor',
                  'Экспорт единого дампа (.txt)',
                  () =>
                    tauriBridge.debugExportUnifiedBundle(
                      logScope,
                      snap.version,
                      `ActivePort: ${activeModem.activePort}`,
                      activeTab,
                    ),
                );
                notify(res.message, 'emerald');
              } catch (err) {
                notify(err instanceof Error ? err.message : 'Ошибка экспорта дампа', 'rose');
              }
            }}
            onNotify={notify}
          />
        );
      case 'webdav':
        return (
          <WebDavScreen
            config={snap.webdav}
            onChange={(next: WebDavConfigDto) => setSnap((prev) => ({ ...prev, webdav: next }))}
            onSave={async () => {
              try {
                const res = await activityLogger.track(
                  'WebDAV',
                  `Сохранение WebDAV url=${snap.webdav.url} pass=${snap.webdav.pass}`,
                  () => tauriBridge.webdavSaveConfig(snap.webdav),
                  { backendLogged: true },
                );
                setSnap((prev) => ({ ...prev, webdav: res.data }));
                notify(res.message, 'emerald');
              } catch (err) {
                notify(err instanceof Error ? err.message : 'Ошибка сохранения WebDAV', 'rose');
              }
            }}
            onAction={async (action) => {
              try {
                const res = await activityLogger.track(
                  'WebDAV',
                  `Действие: ${action}`,
                  () => tauriBridge.webdavAction(action, snap.webdav),
                  { backendLogged: true },
                );
                setSnap((prev) => ({ ...prev, webdav: res.data }));
                notify(res.message, 'emerald');
              } catch (err) {
                notify(err instanceof Error ? err.message : `Ошибка WebDAV (${action})`, 'rose');
              }
            }}
          />
        );
      case 'settings':
        return (
          <SettingsScreen
            version={snap.version}
            changelogMd={snap.changelogMd}
            settings={snap.settings}
            wavFiles={snap.wavFiles}
            scenarioNames={snap.scenarioNames ?? snap.scenarios?.map((s) => s.name) ?? []}
            onChange={(next: AppSettingsDto, immediate?: boolean) => commitSettings(next, immediate)}
            onSavePin={async (pin) => {
              try {
                const res = await activityLogger.track(
                  'SecretStore',
                  `Сохранение PIN pin=${pin}`,
                  () => tauriBridge.settingsSavePin(pin),
                  { backendLogged: true },
                );
                setSnap((prev) => ({ ...prev, settings: { ...prev.settings, hasSavedPin: res.data } }));
                notify(res.message, 'emerald');
              } catch (err) {
                notify(err instanceof Error ? err.message : 'Ошибка PIN', 'amber');
              }
            }}
            onApplyMasterPassword={async (password) => {
              try {
                const res = await tauriBridge.settingsSetMasterPassword(password);
                notify(res.message, 'emerald');
              } catch (err) {
                notify(err instanceof Error ? err.message : 'Ошибка мастер-пароля', 'rose');
              }
            }}
            onToggleStatusBarButton={handleToggleStatusBarButton}
            topBarPresets={topBarPresets}
            onToggleTopBarPreset={handleToggleTopBarPreset}
            onQuickUpdateRc={() => void handleStatusAutoUpdateRc()}
            onSpawnSmsPopup={spawnSmsPopup}
            onSpawnCallPopup={spawnCallPopup}
            onCreateBackup={async () => {
              try {
                const res = await activityLogger.track(
                  'Backup',
                  'Создание резервной копии',
                  () => tauriBridge.backupCreateNow(),
                  { backendLogged: true },
                );
                notify(res.message, 'emerald');
              } catch (err) {
                notify(err instanceof Error ? err.message : 'Ошибка создания бэкапа', 'rose');
              }
            }}
            onRepairAutostart={async () => {
              try {
                const res = await activityLogger.track(
                  'Autostart',
                  'Исправление пути автозапуска Windows',
                  () => tauriBridge.settingsRepairAutostart(),
                  { backendLogged: true },
                );
                setSnap((prev) => ({
                  ...prev,
                  settings: {
                    ...prev.settings,
                    autostart: res.data.autostart,
                    autostartNeedsRepair: res.data.autostartNeedsRepair,
                    autostartDetail: res.data.autostartDetail,
                  },
                }));
                notify(res.message, res.data.autostartNeedsRepair ? 'amber' : 'emerald');
              } catch (err) {
                notify(err instanceof Error ? err.message : 'Ошибка обновления пути автозапуска', 'rose');
              }
            }}
            onRestartApp={() => void handleRestartApp()}
            onNotify={notify}
          />
        );
    }
  };

  if (!bootstrapDone) {
    return <div className="viewport-stage"><div className="app-shell" /></div>;
  }

  return (
    <>
      <AppShell
        version={snap.version}
        activeTab={activeTab}
        activeModem={activeModem}
        modemsCount={snap.modems.length}
        unreadSms={unreadSms}
        multiRunning={multiRunning || scenarioRunning}
        webdavStatus={snap.webdav.status}
        resources={snap.resources}
        isLight={isLight}
        sidebarMode={snap.settings.sidebarMode}
        drawerOpen={drawerOpen}
        mobileBottomBar={snap.settings.mobileBottomBar}
        mobileStatusBarPos={snap.settings.mobileStatusBarPos}
        statusBarButtons={snap.settings.statusBarButtons}
        topBarPresets={topBarPresets}
        topBarPresetIds={snap.settings.topBarPresetIds ?? []}
        topBarBusyId={topBarBusyId}
        statusBarBusy={statusBarBusy}
        onToggleStatusBarButton={handleToggleStatusBarButton}
        onToggleTopBarPreset={handleToggleTopBarPreset}
        onExecuteTopBarPreset={(id) => void handleExecuteTopBarPreset(id)}
        onStatusModemReset={() => void handleStatusModemReset()}
        onStatusAppRestart={() => void handleRestartApp()}
        onStatusCopySession={() => void handleCopyFullSession()}
        onStatusAutoUpdateRc={() => void handleStatusAutoUpdateRc()}
        onToggleMenu={handleToggleMenu}
        onCloseDrawer={() => setDrawerOpen(false)}
        onOpenDrawer={() => setDrawerOpen(true)}
        onSelectTab={handleSelectTab}
        onToggleTheme={() => {
          const nextSettings: AppSettingsDto = { ...snap.settings, theme: isLight ? 'dark' : 'light' };
          setSnap((prev) => ({ ...prev, settings: nextSettings }));
          void tauriBridge.settingsSave(nextSettings).catch((err) => {
            const msg = err instanceof Error ? err.message : String(err);
            activityLogger.log('WARN', 'Settings', `Не удалось сохранить тему (${nextSettings.theme}): ${msg}`, {
              errorCode: 'SETTINGS_SAVE_ERR',
            });
          });
        }}
        overlays={
          <>
            <ToastStack items={toasts} />
            {!isTauriRuntime() && (
              <PopupStack
                popups={popups}
                corner={snap.settings.popupCorner}
                onDismiss={dismissPopupAlert}
                onAcceptCall={(p) => {
                  dismissPopupAlert(p.id);
                  void handleToggleCall(p.phone);
                }}
                onRejectCall={(p) => {
                  dismissPopupAlert(p.id);
                  activityLogger.log('TX', activeModem.activePort, 'AT+CHUP (входящий отклонён)', {
                    activePort: activeModem.activePort,
                  });
                  notify('Сброшено (AT+CHUP)');
                }}
              />
            )}
          </>
        }
      >
        {snap.readOnlyWarning && (
          <div className="mb-2.5 border border-[var(--amber)] bg-[var(--bg-card)] px-3 py-2 text-[12px] text-[var(--amber)] rounded-[var(--r)]">
            {snap.readOnlyWarning}
          </div>
        )}
        {activeTab === 'constructor' ? (
          <ConstructorScreen
            state={snap.constructorState}
            renderModule={renderModuleScreen}
            onChangeState={async (next: ConstructorStateDto) => {
              setSnap((prev) => ({ ...prev, constructorState: next }));
              await tauriBridge.constructorSaveState(next);
            }}
            onOpenTab={handleSelectTab}
            onNotify={notify}
          />
        ) : (
          renderModuleScreen(activeTab)
        )}
      </AppShell>
    </>
  );
}
