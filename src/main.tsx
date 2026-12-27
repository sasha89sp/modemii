import { createRoot } from 'react-dom/client';
import { activityLogger } from './api/activityLogger';
import App from './App.tsx';
import { ErrorBoundary } from './components/ErrorBoundary.tsx';
import { PopupOverlayApp } from './components/PopupOverlayApp.tsx';
import './index.css';

const isPopupOverlay = window.location.hash === '#popup-overlay';

if (!isPopupOverlay) {
  try {
    const cachedTheme = localStorage.getItem('e173_theme');
    if (cachedTheme) {
      const light =
        cachedTheme === 'light' ||
        (cachedTheme === 'system' && window.matchMedia('(prefers-color-scheme: light)').matches);
      document.documentElement.classList.toggle('light', light);
      document.documentElement.classList.toggle('dark', !light);
    }
  } catch {
    // localStorage may be unavailable in restricted sandboxes
  }
}

if (!isPopupOverlay) {
  window.addEventListener('error', (ev) => {
    const loc = ev.filename ? ` @ ${ev.filename}:${ev.lineno || 0}:${ev.colno || 0}` : '';
    const stack =
      ev.error instanceof Error && ev.error.stack
        ? ` | stack=[${ev.error.stack.replace(/\s+/g, ' ').trim().slice(0, 220)}]`
        : '';
    activityLogger.log(
      'ERR',
      'Window',
      `${ev.message || 'Необработанная ошибка окна'}${loc}${stack}`,
      { errorCode: 'WINDOW_ERR' },
    );
  });

  window.addEventListener('unhandledrejection', (ev) => {
    const reason = ev.reason instanceof Error ? ev.reason.message : String(ev.reason);
    const stack =
      ev.reason instanceof Error && ev.reason.stack
        ? ` | stack=[${ev.reason.stack.replace(/\s+/g, ' ').trim().slice(0, 220)}]`
        : '';
    activityLogger.log(
      'ERR',
      'Promise',
      `${reason || 'Необработанный отказ Promise'}${stack}`,
      { errorCode: 'UNHANDLED_REJECTION' },
    );
  });

  // Log clicks ONLY on tabs and buttons (ignores empty space, text, backgrounds, and never reads passwords).
  document.addEventListener(
    'click',
    (ev) => {
      const el = (ev.target as HTMLElement | null)?.closest(
        'button, [role="tab"], .nav-item, .seg-btn',
      ) as HTMLElement | null;
      if (!el) return;
      const aria = el.getAttribute('aria-label') || '';
      const title = el.getAttribute('title') || '';
      const rawText = (el.innerText || el.textContent || '').replace(/\s+/g, ' ').trim();
      const label = (aria || rawText || title || el.tagName.toLowerCase()).slice(0, 60);
      const isTab = el.matches('[role="tab"], .nav-item');
      const tab = document.body.dataset.activeTab || 'unknown';
      activityLogger.log('UI', isTab ? 'Tab' : 'Button', `${isTab ? 'Вкладка' : 'Кнопка'}: "${label}" [экран=${tab}]`);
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
