import { createRoot } from 'react-dom/client';
import { activityLogger } from './api/activityLogger';
import App from './App.tsx';
import { ErrorBoundary } from './components/ErrorBoundary.tsx';
import { PopupOverlayApp } from './components/PopupOverlayApp.tsx';
import './index.css';

const isPopupOverlay = window.location.hash === '#popup-overlay';

if (!isPopupOverlay) {
  window.addEventListener('error', (ev) => {
    activityLogger.log('ERR', 'Window', ev.message || 'Необработанная ошибка окна', {
      errorCode: 'WINDOW_ERR',
    });
  });

  window.addEventListener('unhandledrejection', (ev) => {
    const reason = ev.reason instanceof Error ? ev.reason.message : String(ev.reason);
    activityLogger.log('ERR', 'Promise', reason || 'Необработанный отказ Promise', {
      errorCode: 'UNHANDLED_REJECTION',
    });
  });

  // Global UI click tracer: logs every button/tab/switch click (sanitized, never reads password values).
  document.addEventListener(
    'click',
    (ev) => {
      const el = (ev.target as HTMLElement | null)?.closest(
        'button, [role="tab"], [role="button"], .nav-item, .seg-btn, input[type="checkbox"], input[type="radio"]',
      ) as HTMLElement | null;
      if (!el) return;
      const aria = el.getAttribute('aria-label') || el.getAttribute('title') || '';
      const rawText = el instanceof HTMLInputElement
        ? (el.checked ? 'check:on' : 'check:off')
        : (el.innerText || el.textContent || '').replace(/\s+/g, ' ').trim();
      const label = (aria || rawText || el.tagName.toLowerCase()).slice(0, 60);
      const tab = document.body.dataset.activeTab || 'unknown';
      activityLogger.log('UI', 'Click', `Клик: "${label}" [вкладка=${tab}]`);
    },
    true,
  );
}

createRoot(document.getElementById('root')!).render(
  isPopupOverlay ? (
    <PopupOverlayApp />
  ) : (
    <ErrorBoundary>
      <App />
    </ErrorBoundary>
  ),
);
