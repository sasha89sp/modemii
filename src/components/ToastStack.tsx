import type { ToastItem } from '../types/models';

export function ToastStack({ items }: { items: ToastItem[] }) {
  if (!items.length) return null;
  return (
    <div className="toast-box" role="status" aria-live="polite">
      {items.map((t) => (
        <div key={t.id} className={`toast ${t.variant === 'cyan' ? '' : t.variant}`}>
          {t.message}
        </div>
      ))}
    </div>
  );
}
