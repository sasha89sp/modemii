import { createRoot } from 'react-dom/client';
import { activityLogger } from './api/activityLogger';
import App from './App.tsx';
import { ErrorBoundary } from './components/ErrorBoundary.tsx';
import './index.css';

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

createRoot(document.getElementById('root')!).render(
  <ErrorBoundary>
    <App />
  </ErrorBoundary>,
);
