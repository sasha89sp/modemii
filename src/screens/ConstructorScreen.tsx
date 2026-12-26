import { type ReactNode, useEffect, useMemo, useRef, useState } from 'react';
import type {
  ConstructorStateDto,
  ConstructorWindowRectDto,
  NavTabId,
} from '../types/models';

export type ConstructorModuleId = Exclude<NavTabId, 'constructor'>;

interface ConstructorScreenProps {
  state: ConstructorStateDto;
  renderModule: (modId: ConstructorModuleId) => ReactNode;
  onChangeState: (next: ConstructorStateDto) => void;
  onOpenTab: (tab: NavTabId) => void;
  onNotify: (msg: string, variant?: 'cyan' | 'emerald' | 'amber') => void;
}

const MODULE_META: Array<{ id: ConstructorModuleId; label: string }> = [
  { id: 'modem', label: 'Модем и сеть' },
  { id: 'ussd', label: 'USSD' },
  { id: 'sms', label: 'SMS' },
  { id: 'calls', label: 'Звонки' },
  { id: 'multimodem', label: 'Мультимодем' },
  { id: 'scenarios', label: 'Сценарии и Excel' },
  { id: 'tasks', label: 'Пресеты задач' },
  { id: 'contacts', label: 'Контакты' },
  { id: 'at', label: 'AT-терминал' },
  { id: 'debug', label: 'Отладка' },
  { id: 'webdav', label: 'WebDAV' },
  { id: 'settings', label: 'Настройки' },
];

const MODULE_LABEL: Record<string, string> = Object.fromEntries(
  MODULE_META.map((m) => [m.id, m.label]),
);

const snap16 = (v: number, min: number) => Math.max(min, Math.round(v / 16) * 16);

function defaultRect(idx: number): ConstructorWindowRectDto {
  return {
    x: (idx % 2) * 536 + 16,
    y: Math.floor(idx / 2) * 416 + 16,
    w: 520,
    h: 400,
    z: idx + 1,
  };
}

type DragMode = 'move' | 'resize-e' | 'resize-s' | 'resize-se';

interface ActiveInteraction {
  id: string;
  mode: DragMode;
  startX: number;
  startY: number;
  orig: ConstructorWindowRectDto;
  cur: ConstructorWindowRectDto;
}

export function ConstructorScreen({
  state,
  renderModule,
  onChangeState,
  onOpenTab,
  onNotify,
}: ConstructorScreenProps) {
  const [popover, setPopover] = useState(false);
  const [newPresetName, setNewPresetName] = useState('');
  const [interaction, setInteraction] = useState<ActiveInteraction | null>(null);
  const [isMobile, setIsMobile] = useState(false);
  const rootRef = useRef<HTMLDivElement | null>(null);
  const canvasRef = useRef<HTMLDivElement | null>(null);
  const stateRef = useRef(state);
  stateRef.current = state;

  useEffect(() => {
    const el = rootRef.current;
    if (!el || typeof ResizeObserver === 'undefined') {
      const mq = window.matchMedia('(max-width: 767px)');
      const update = () => setIsMobile(mq.matches);
      update();
      mq.addEventListener('change', update);
      return () => mq.removeEventListener('change', update);
    }
    const ro = new ResizeObserver((entries) => {
      for (const entry of entries) {
        setIsMobile(entry.contentRect.width < 680);
      }
    });
    ro.observe(el);
    setIsMobile(el.getBoundingClientRect().width < 680);
    return () => ro.disconnect();
  }, []);

  const modulesList = Array.isArray(state?.modules) ? state.modules : [];
  const presetsMap = state?.presets ?? { Оператор: ['modem', 'sms'] };
  const minimizedMap = state?.minimized ?? {};

  const resolvedRects = useMemo(() => {
    const map: Record<string, ConstructorWindowRectDto> = {};
    modulesList.forEach((id, idx) => {
      const saved = state.windows?.[id];
      const base = saved
        ? {
            x: Math.max(8, saved.x),
            y: Math.max(8, saved.y),
            w: Math.max(320, saved.w),
            h: Math.max(220, saved.h),
            z: Math.max(1, saved.z),
          }
        : defaultRect(idx);
      map[id] = interaction && interaction.id === id ? interaction.cur : base;
    });
    return map;
  }, [modulesList, state.windows, interaction]);

  const maxZ = useMemo(
    () => Math.max(1, ...Object.values(resolvedRects).map((r) => r.z)),
    [resolvedRects],
  );

  useEffect(() => {
    if (!interaction) return;
    let rafId: number | null = null;
    let latestCur: ConstructorWindowRectDto = interaction.cur;
    let pending: ConstructorWindowRectDto | null = null;
    const { orig, mode, startX, startY, id } = interaction;

    const onMove = (ev: PointerEvent) => {
      const dx = ev.clientX - startX;
      const dy = ev.clientY - startY;
      const next: ConstructorWindowRectDto = { ...orig };
      if (mode === 'move') {
        next.x = Math.max(8, orig.x + dx);
        next.y = Math.max(8, orig.y + dy);
      } else if (mode === 'resize-e') {
        next.w = Math.max(320, orig.w + dx);
      } else if (mode === 'resize-s') {
        next.h = Math.max(220, orig.h + dy);
      } else if (mode === 'resize-se') {
        next.w = Math.max(320, orig.w + dx);
        next.h = Math.max(220, orig.h + dy);
      }
      latestCur = next;
      pending = next;
      if (rafId === null) {
        rafId = window.requestAnimationFrame(() => {
          rafId = null;
          const snapRect = pending;
          if (snapRect) {
            setInteraction((prev) => (prev ? { ...prev, cur: snapRect } : null));
          }
        });
      }
    };

    const onUp = () => {
      if (rafId !== null) {
        window.cancelAnimationFrame(rafId);
        rafId = null;
      }
      const snapped: ConstructorWindowRectDto = {
        x: mode === 'move' ? Math.max(8, snap16(latestCur.x, 8)) : latestCur.x,
        y: mode === 'move' ? Math.max(8, snap16(latestCur.y, 8)) : latestCur.y,
        w: mode.startsWith('resize') ? snap16(latestCur.w, 320) : latestCur.w,
        h: mode.startsWith('resize') ? snap16(latestCur.h, 220) : latestCur.h,
        z: maxZ + 1,
      };
      const curState = stateRef.current;
      const mergedWindows: Record<string, ConstructorWindowRectDto> = {
        ...(curState.windows ?? {}),
        [id]: snapped,
      };
      setInteraction(null);
      onChangeState({
        ...curState,
        layout: 'freeform',
        windows: mergedWindows,
      });
    };

    window.addEventListener('pointermove', onMove);
    window.addEventListener('pointerup', onUp);
    window.addEventListener('pointercancel', onUp);
    return () => {
      if (rafId !== null) window.cancelAnimationFrame(rafId);
      window.removeEventListener('pointermove', onMove);
      window.removeEventListener('pointerup', onUp);
      window.removeEventListener('pointercancel', onUp);
    };
  }, [interaction !== null, maxZ, onChangeState]);

  const bringToFront = (id: string) => {
    const r = resolvedRects[id];
    if (!r || r.z >= maxZ) return;
    onChangeState({
      ...state,
      windows: {
        ...resolvedRects,
        [id]: { ...r, z: maxZ + 1 },
      },
    });
  };

  const startInteraction = (id: string, mode: DragMode, ev: React.PointerEvent) => {
    if (ev.button !== 0) return;
    ev.preventDefault();
    ev.stopPropagation();
    const r = resolvedRects[id] ?? defaultRect(0);
    const raised = { ...r, z: maxZ + 1 };
    setInteraction({
      id,
      mode,
      startX: ev.clientX,
      startY: ev.clientY,
      orig: raised,
      cur: raised,
    });
  };

  const toggleModule = (k: ConstructorModuleId) => {
    const exists = modulesList.includes(k);
    const modules = exists
      ? modulesList.filter((x) => x !== k)
      : [...modulesList, k];
    const nextWindows = { ...resolvedRects };
    if (!exists && !nextWindows[k]) {
      nextWindows[k] = { ...defaultRect(modules.length - 1), z: maxZ + 1 };
    }
    const nextPresets = {
      ...presetsMap,
      [state.activePreset]: modules,
    };
    onChangeState({ ...state, modules, presets: nextPresets, windows: nextWindows });
  };

  const toggleMin = (k: string) => {
    onChangeState({
      ...state,
      minimized: { ...minimizedMap, [k]: !minimizedMap[k] },
    });
  };

  const autoTile = () => {
    const availW = canvasRef.current?.clientWidth || 1080;
    const cols = availW >= 740 ? 2 : 1;
    const gap = 16;
    const cellW = Math.max(320, Math.floor((availW - gap * (cols + 1)) / cols));
    const cellH = 400;
    const nextWindows: Record<string, ConstructorWindowRectDto> = {};
    modulesList.forEach((id, idx) => {
      const col = idx % cols;
      const row = Math.floor(idx / cols);
      nextWindows[id] = {
        x: gap + col * (cellW + gap),
        y: gap + row * (cellH + gap),
        w: cellW,
        h: cellH,
        z: idx + 1,
      };
    });
    onChangeState({
      ...state,
      layout: 'freeform',
      minimized: {},
      windows: nextWindows,
    });
    onNotify('Окна выровнены по сетке', 'emerald');
  };

  const selectPreset = (presetName: string) => {
    const mods = presetsMap[presetName] ?? ['modem', 'sms'];
    const nextWindows: Record<string, ConstructorWindowRectDto> = {};
    mods.forEach((id, idx) => {
      nextWindows[id] = state.windows?.[id] ?? defaultRect(idx);
    });
    onChangeState({
      ...state,
      activePreset: presetName,
      modules: [...mods],
      minimized: {},
      windows: nextWindows,
    });
  };

  const deleteActivePreset = () => {
    const keys = Object.keys(presetsMap);
    if (keys.length <= 1) {
      onNotify('Нельзя удалить последний пресет', 'amber');
      return;
    }
    const rest = { ...presetsMap };
    delete rest[state.activePreset];
    const nextActive = Object.keys(rest)[0];
    const nextMods = rest[nextActive] ?? ['modem', 'sms'];
    onChangeState({
      ...state,
      activePreset: nextActive,
      presets: rest,
      modules: [...nextMods],
    });
    onNotify(`Пресет «${state.activePreset}» удалён`);
  };

  const canvasHeight = useMemo(() => {
    let bottom = 580;
    modulesList.forEach((id) => {
      const r = resolvedRects[id];
      if (!r) return;
      const h = minimizedMap[id] ? 38 : r.h;
      bottom = Math.max(bottom, r.y + h + 32);
    });
    return bottom;
  }, [modulesList, minimizedMap, resolvedRects]);

  return (
    <div ref={rootRef} className="col-stack" style={{ gap: 12 }}>
      <div className="card">
        <div className="card-hdr">
          <div className="row wrap">
            <span className="card-sub">Пресеты:</span>
            <div className="seg-group seg-wrap">
              {Object.keys(presetsMap).map((p) => (
                <button
                  key={p}
                  className={`seg-btn ${state.activePreset === p ? 'active' : ''}`}
                  onClick={() => selectPreset(p)}
                >
                  {p}
                </button>
              ))}
            </div>
          </div>
          <div className="row wrap">
            <input
              className="input"
              style={{ flex: '1 1 120px', minWidth: 0, padding: '3px 7px' }}
              value={newPresetName}
              onChange={(e) => setNewPresetName(e.target.value)}
              placeholder="Имя пресета..."
            />
            <button
              className="btn btn-xs btn-primary"
              onClick={() => {
                const v = newPresetName.trim();
                if (!v) return;
                onChangeState({
                  ...state,
                  activePreset: v,
                  presets: { ...presetsMap, [v]: [...modulesList] },
                  windows: resolvedRects,
                });
                setNewPresetName('');
                onNotify(`Пресет «${v}» сохранён`, 'emerald');
              }}
            >
              Сохранить
            </button>
            <button
              className="btn btn-xs btn-danger"
              disabled={Object.keys(presetsMap).length <= 1}
              onClick={deleteActivePreset}
            >
              Удалить
            </button>
            <button
              className={`btn btn-xs ${popover ? 'btn-active' : ''}`}
              onClick={() => setPopover((v) => !v)}
            >
              ⚙ Модули ({modulesList.length})
            </button>
            <button className="btn btn-xs" onClick={autoTile}>
              ⊞ Авто-сетка
            </button>
          </div>
        </div>
        {popover && (
          <div className="card-body" style={{ padding: '8px 12px', borderTop: '1px solid var(--border-hairline)' }}>
            <div className="card-sub" style={{ marginBottom: 4 }}>
              Перетаскивайте окна за заголовок и тяните правый / нижний край или угол ◢ для изменения размера:
            </div>
            <div className="row wrap" style={{ gap: 14 }}>
              {MODULE_META.map((m) => (
                <label key={m.id} className="row" style={{ cursor: 'pointer' }}>
                  <input
                    type="checkbox"
                    checked={modulesList.includes(m.id)}
                    onChange={() => toggleModule(m.id)}
                    style={{ accentColor: 'var(--cyan)' }}
                  />
                  <span>{m.label}</span>
                </label>
              ))}
            </div>
          </div>
        )}
      </div>

      {isMobile ? (
        <div className="col-stack">
          {modulesList.map((k) => (
            <div key={k} className="card">
              <div className="card-hdr">
                <span className="card-title">{MODULE_LABEL[k] ?? k}</span>
                <div className="row" style={{ gap: 4 }}>
                  <button className="btn btn-xs" onClick={() => onOpenTab(k as NavTabId)} title="Открыть во весь экран">
                    ↗
                  </button>
                  <button className="btn btn-xs" onClick={() => toggleMin(k)}>
                    {minimizedMap[k] ? '□' : '—'}
                  </button>
                  <button className="btn btn-xs" onClick={() => toggleModule(k as ConstructorModuleId)}>
                    ×
                  </button>
                </div>
              </div>
              {!minimizedMap[k] && (
                <div className="mini-win-body">{renderModule(k as ConstructorModuleId)}</div>
              )}
            </div>
          ))}
        </div>
      ) : (
        <div ref={canvasRef} className="constructor-canvas" style={{ height: canvasHeight }}>
          {modulesList.map((k, idx) => {
            const rect = resolvedRects[k] ?? defaultRect(idx);
            const isMin = Boolean(minimizedMap[k]);
            const isActiveDrag = interaction?.id === k;
            return (
              <div
                key={k}
                className={`mini-win ${isActiveDrag ? 'active-interaction' : ''}`}
                style={{
                  left: rect.x,
                  top: rect.y,
                  width: rect.w,
                  height: isMin ? 38 : rect.h,
                  zIndex: isActiveDrag ? maxZ + 2 : rect.z,
                }}
                onPointerDownCapture={() => bringToFront(k)}
              >
                <div
                  className="mini-win-hdr"
                  onPointerDown={(e) => startInteraction(k, 'move', e)}
                >
                  <div className="row" style={{ minWidth: 0 }}>
                    <span style={{ color: 'var(--text-muted)' }}>⋮⋮</span>
                    <span className="card-title" style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                      {MODULE_LABEL[k] ?? k}
                    </span>
                    <span className="mono card-sub" style={{ fontSize: 10 }}>
                      {rect.w}×{isMin ? 38 : rect.h}
                    </span>
                  </div>
                  <div className="row" style={{ gap: 4 }} onPointerDown={(e) => e.stopPropagation()}>
                    <button
                      className="btn btn-xs"
                      onClick={() => onOpenTab(k as NavTabId)}
                      title="Открыть вкладку полностью"
                    >
                      ↗
                    </button>
                    <button className="btn btn-xs" onClick={() => toggleMin(k)} title={isMin ? 'Развернуть' : 'Свернуть'}>
                      {isMin ? '□' : '—'}
                    </button>
                    <button
                      className="btn btn-xs"
                      onClick={() => toggleModule(k as ConstructorModuleId)}
                      title="Скрыть модуль"
                    >
                      ×
                    </button>
                  </div>
                </div>

                {!isMin && (
                  <>
                    <div className="mini-win-body">
                      {renderModule(k as ConstructorModuleId)}
                    </div>
                    <div
                      className="mini-resize-e"
                      onPointerDown={(e) => startInteraction(k, 'resize-e', e)}
                      title="Изменить ширину"
                    />
                    <div
                      className="mini-resize-s"
                      onPointerDown={(e) => startInteraction(k, 'resize-s', e)}
                      title="Изменить высоту"
                    />
                    <div
                      className="mini-resize-se"
                      onPointerDown={(e) => startInteraction(k, 'resize-se', e)}
                      title="Изменить размер"
                    >
                      ◢
                    </div>
                  </>
                )}
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}
