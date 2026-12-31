import {
  APP_VERSION_FALLBACK,
  EMPTY_MODEM,
  type BootstrapSnapshotDto,
  type ModemDto,
} from '../types/models';

export function resolveActiveModem(modems: ModemDto[], activeModemId: string): ModemDto {
  if (!Array.isArray(modems) || modems.length === 0) {
    return EMPTY_MODEM;
  }
  return modems.find((m) => m.id === activeModemId) ?? modems[0] ?? EMPTY_MODEM;
}

export function normalizeBootstrapSnapshot(
  raw: Partial<BootstrapSnapshotDto> | null | undefined,
  fallback: BootstrapSnapshotDto,
): BootstrapSnapshotDto {
  if (!raw || typeof raw !== 'object') {
    return fallback;
  }

  const modems = Array.isArray(raw.modems) ? raw.modems : [];
  const activeModemId =
    typeof raw.activeModemId === 'string' && raw.activeModemId
      ? raw.activeModemId
      : (modems[0]?.id ?? '');

  const rawSettings = raw.settings ?? fallback.settings;
  const rawCtor = raw.constructorState ?? fallback.constructorState;
  const rawPresets =
    rawCtor?.presets && Object.keys(rawCtor.presets).length > 0
      ? rawCtor.presets
      : fallback.constructorState.presets;
  const firstPresetKey = Object.keys(rawPresets)[0] ?? 'Оператор';
  const activePreset =
    rawCtor?.activePreset && rawPresets[rawCtor.activePreset]
      ? rawCtor.activePreset
      : firstPresetKey;

  return {
    ...fallback,
    ...raw,
    version: raw.version || fallback.version || APP_VERSION_FALLBACK,
    sessionId: raw.sessionId || fallback.sessionId,
    platform: raw.platform || fallback.platform,
    changelogMd: raw.changelogMd ?? fallback.changelogMd,
    activeModemId,
    modems,
    ras: { ...fallback.ras, ...(raw.ras ?? {}) },
    smsMessages: Array.isArray(raw.smsMessages) ? raw.smsMessages : [],
    smsCounters: { ...fallback.smsCounters, ...(raw.smsCounters ?? {}) },
    ussdLog: Array.isArray(raw.ussdLog) ? raw.ussdLog : [],
    ussdPresets: Array.isArray(raw.ussdPresets) ? raw.ussdPresets : [],
    callHistory: Array.isArray(raw.callHistory) ? raw.callHistory : [],
    wavFiles: Array.isArray(raw.wavFiles) ? raw.wavFiles : [],
    scenarioSteps: Array.isArray(raw.scenarioSteps) ? raw.scenarioSteps : [],
    activeScenarioIdx:
      typeof raw.activeScenarioIdx === 'number' ? raw.activeScenarioIdx : 0,
    scenarios:
      Array.isArray(raw.scenarios) && raw.scenarios.length > 0
        ? raw.scenarios
        : fallback.scenarios,
    excelPresets:
      Array.isArray(raw.excelPresets) && raw.excelPresets.length > 0
        ? raw.excelPresets
        : fallback.excelPresets,
    excelCols: Array.isArray(raw.excelCols) ? raw.excelCols : fallback.excelCols,
    excelPresetCols:
      raw.excelPresetCols && typeof raw.excelPresetCols === 'object'
        ? raw.excelPresetCols
        : fallback.excelPresetCols,
    scenarioNames:
      Array.isArray(raw.scenarioNames) && raw.scenarioNames.length > 0
        ? raw.scenarioNames
        : fallback.scenarioNames,
    scenarioRuns: Array.isArray(raw.scenarioRuns) ? raw.scenarioRuns : [],
    contacts: Array.isArray(raw.contacts) ? raw.contacts : [],
    atHistory: Array.isArray(raw.atHistory) ? raw.atHistory : [],
    webdav: { ...fallback.webdav, ...(raw.webdav ?? {}) },
    settings: {
      ...fallback.settings,
      ...rawSettings,
      popupCorner: rawSettings.popupCorner || fallback.settings.popupCorner || 'bottom-right',
      smsPopupTimeoutSec:
        typeof rawSettings.smsPopupTimeoutSec === 'number' && rawSettings.smsPopupTimeoutSec >= 3
          ? rawSettings.smsPopupTimeoutSec
          : 10,
      rememberLastBuilderPreset:
        typeof rawSettings.rememberLastBuilderPreset === 'boolean'
          ? rawSettings.rememberLastBuilderPreset
          : true,
      rememberWindowState:
        typeof rawSettings.rememberWindowState === 'boolean'
          ? rawSettings.rememberWindowState
          : true,
      lastActiveTab: rawSettings.lastActiveTab || fallback.settings.lastActiveTab || 'modem',
      statusBarButtons: Array.isArray(rawSettings.statusBarButtons)
        ? rawSettings.statusBarButtons
        : fallback.settings.statusBarButtons,
      topBarPresetIds: Array.isArray(rawSettings.topBarPresetIds)
        ? rawSettings.topBarPresetIds
        : (fallback.settings.topBarPresetIds ?? []),
      customStepTemplates: Array.isArray(rawSettings.customStepTemplates)
        ? rawSettings.customStepTemplates
        : (fallback.settings.customStepTemplates ?? []),
      vadRmsThreshold:
        typeof rawSettings.vadRmsThreshold === 'number' && rawSettings.vadRmsThreshold >= 80
          ? rawSettings.vadRmsThreshold
          : 380,
      vadMaxWaitSec:
        typeof rawSettings.vadMaxWaitSec === 'number' && rawSettings.vadMaxWaitSec >= 5
          ? rawSettings.vadMaxWaitSec
          : 45,
      muteMicInScenario:
        typeof rawSettings.muteMicInScenario === 'boolean'
          ? rawSettings.muteMicInScenario
          : true,
      delayedBalanceSmsWaitSec:
        typeof rawSettings.delayedBalanceSmsWaitSec === 'number' &&
        rawSettings.delayedBalanceSmsWaitSec >= 0
          ? Math.min(600, Math.round(rawSettings.delayedBalanceSmsWaitSec))
          : 120,
      balanceCusdResetBefore: Boolean(rawSettings.balanceCusdResetBefore),
      balanceUssdRetrySec:
        typeof rawSettings.balanceUssdRetrySec === 'number' && rawSettings.balanceUssdRetrySec >= 0
          ? Math.min(60, Math.round(rawSettings.balanceUssdRetrySec))
          : 0,
      balancePostCallCooldownSec:
        typeof rawSettings.balancePostCallCooldownSec === 'number' &&
        rawSettings.balancePostCallCooldownSec >= 0
          ? Math.min(60, Math.round(rawSettings.balancePostCallCooldownSec))
          : 0,
      autostartNeedsRepair: Boolean(rawSettings.autostartNeedsRepair),
      autostartDetail: rawSettings.autostartDetail || fallback.settings.autostartDetail || '',
      trimMemoryOnMinimize:
        typeof rawSettings.trimMemoryOnMinimize === 'boolean'
          ? rawSettings.trimMemoryOnMinimize
          : true,
      lowGpuMemoryMode: Boolean(rawSettings.lowGpuMemoryMode),
    },
    constructorState: {
      activePreset,
      layout: rawCtor?.layout || 'freeform',
      presets: rawPresets,
      modules: Array.isArray(rawCtor?.modules)
        ? rawCtor.modules
        : (rawPresets[activePreset] ?? ['modem', 'sms']),
      minimized: rawCtor?.minimized ?? {},
      windows: rawCtor?.windows ?? {},
    },
    crashLog: { ...fallback.crashLog, ...(raw.crashLog ?? {}) },
    resources: { ...fallback.resources, ...(raw.resources ?? {}) },
    subsystems: Array.isArray(raw.subsystems) ? raw.subsystems : [],
    readOnlyWarning: raw.readOnlyWarning ?? null,
    taskPresets: raw.taskPresets ?? null,
  };
}
