export function RadialSignalGauge({ pct, online }: { pct: number; online: boolean }) {
  const r = 18;
  const c = 2 * Math.PI * r;
  const clamped = Math.max(0, Math.min(100, pct));
  const off = c - (clamped / 100) * c;

  return (
    <svg width="46" height="46" viewBox="0 0 46 46" style={{ flexShrink: 0 }} aria-label={`Сигнал ${clamped}%`}>
      <circle cx="23" cy="23" r={r} fill="none" stroke="var(--border-card)" strokeWidth="4" />
      <circle
        cx="23"
        cy="23"
        r={r}
        fill="none"
        stroke={online ? '#10b981' : '#334155'}
        strokeWidth="4"
        strokeDasharray={c.toFixed(1)}
        strokeDashoffset={off.toFixed(1)}
        strokeLinecap="round"
        transform="rotate(-90 23 23)"
      />
      <text
        x="23"
        y="26.5"
        textAnchor="middle"
        fill="var(--text-primary)"
        fontSize="10.5"
        fontWeight="700"
        fontFamily="var(--font-mono)"
      >
        {clamped}%
      </text>
    </svg>
  );
}

export function Sparkline({ online, color }: { online: boolean; color: string }) {
  const pts = online
    ? '0,16 12,13 24,15 36,7 48,11 60,5 72,10 84,6 96,12 108,4 120,9'
    : '0,16 120,16';
  return (
    <svg viewBox="0 0 120 18" style={{ width: '100%', height: 18, display: 'block' }} aria-hidden="true">
      <polyline
        fill="none"
        stroke={online ? color : '#283648'}
        strokeWidth="1.6"
        strokeLinejoin="round"
        points={pts}
      />
    </svg>
  );
}
