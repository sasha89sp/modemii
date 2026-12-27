import { useCallback, useRef, useState } from 'react';
import type { ScenarioItemDto } from '../types/models';

interface ScenarioTabStripProps {
  items: ScenarioItemDto[];
  activeIndex: number;
  onSelect: (index: number) => void;
  onMove: (fromIndex: number, toIndex: number) => void;
  onRenameRequest: (index: number) => void;
}

export function ScenarioTabStrip({
  items,
  activeIndex,
  onSelect,
  onMove,
  onRenameRequest,
}: ScenarioTabStripProps) {
  const [dragState, setDragState] = useState<{ from: number; over: number } | null>(null);
  const stateRef = useRef<{ from: number; over: number } | null>(null);
  const suppressClickRef = useRef(false);
  const onMoveRef = useRef(onMove);
  onMoveRef.current = onMove;
  const countRef = useRef(items.length);
  countRef.current = items.length;

  const findTargetIndex = useCallback((clientX: number, clientY: number, fallback: number) => {
    const btns = Array.from(document.querySelectorAll<HTMLElement>('button[data-sc-tab-idx]'));
    if (btns.length === 0) return fallback;
    // First match exact row vertically, then horizontal midpoint (wrap-safe for narrow screens).
    let bestIdx = fallback;
    let bestDist = Number.POSITIVE_INFINITY;
    for (let i = 0; i < btns.length; i += 1) {
      const r = btns[i].getBoundingClientRect();
      const insideY = clientY >= r.top - 4 && clientY <= r.bottom + 4;
      const cx = r.left + r.width / 2;
      const cy = r.top + r.height / 2;
      const dist = insideY
        ? Math.abs(clientX - cx)
        : Math.abs(clientY - cy) * 1000 + Math.abs(clientX - cx);
      if (dist < bestDist) {
        bestDist = dist;
        bestIdx = i;
      }
    }
    return bestIdx;
  }, []);

  const handlePointerDown = useCallback(
    (from: number, e: React.PointerEvent<HTMLButtonElement>) => {
      if (e.pointerType === 'mouse' && e.button !== 0) return;
      if (countRef.current <= 1) return;

      const startX = e.clientX;
      const startY = e.clientY;
      let started = false;

      const onMoveEv = (ev: PointerEvent) => {
        if (!started) {
          if (Math.hypot(ev.clientX - startX, ev.clientY - startY) < 6) return;
          started = true;
          const init = { from, over: from };
          stateRef.current = init;
          setDragState(init);
          document.body.style.userSelect = 'none';
        }
        const cur = stateRef.current;
        if (!cur) return;
        const over = findTargetIndex(ev.clientX, ev.clientY, cur.over);
        if (over !== cur.over) {
          const next = { from: cur.from, over };
          stateRef.current = next;
          setDragState(next);
        }
      };

      const finish = () => {
        window.removeEventListener('pointermove', onMoveEv);
        window.removeEventListener('pointerup', finish);
        window.removeEventListener('pointercancel', finish);
        document.body.style.userSelect = '';
        const cur = stateRef.current;
        stateRef.current = null;
        setDragState(null);
        if (started) {
          suppressClickRef.current = true;
          window.setTimeout(() => {
            suppressClickRef.current = false;
          }, 80);
          if (cur && cur.from !== cur.over) {
            onMoveRef.current(cur.from, cur.over);
          }
        }
      };

      window.addEventListener('pointermove', onMoveEv);
      window.addEventListener('pointerup', finish);
      window.addEventListener('pointercancel', finish);
    },
    [findTargetIndex],
  );

  return (
    <div className="seg-group seg-wrap">
      {items.map((sc, idx) => {
        const isDragging = dragState?.from === idx;
        const isDropTarget = dragState !== null && dragState.over === idx && dragState.from !== idx;
        return (
          <button
            key={sc.id}
            type="button"
            data-sc-tab-idx={idx}
            className={`seg-btn ${idx === activeIndex ? 'active' : ''}`}
            title="Перетащите мышкой для смены порядка · двойной клик — переименовать"
            style={{
              cursor: dragState ? 'grabbing' : items.length > 1 ? 'grab' : 'pointer',
              opacity: isDragging ? 0.45 : 1,
              boxShadow: isDropTarget
                ? dragState && dragState.from < idx
                  ? 'inset -2px 0 0 var(--cyan-bright)'
                  : 'inset 2px 0 0 var(--cyan-bright)'
                : undefined,
              touchAction: items.length > 1 ? 'none' : undefined,
            }}
            onPointerDown={(e) => handlePointerDown(idx, e)}
            onClick={() => {
              if (suppressClickRef.current) return;
              onSelect(idx);
            }}
            onDoubleClick={() => onRenameRequest(idx)}
          >
            {sc.name || `Сценарий #${idx + 1}`}
          </button>
        );
      })}
    </div>
  );
}
