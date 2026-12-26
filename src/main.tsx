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
