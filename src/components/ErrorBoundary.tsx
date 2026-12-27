import { Component, type ErrorInfo, type ReactNode } from 'react';
import { activityLogger } from '../api/activityLogger';

interface ErrorBoundaryProps {
  children: ReactNode;
}

interface ErrorBoundaryState {
  hasError: boolean;
  message: string;
  stack: string;
}

export class ErrorBoundary extends Component<ErrorBoundaryProps, ErrorBoundaryState> {
  state: ErrorBoundaryState = {
    hasError: false,
    message: '',
    stack: '',
  };

  static getDerivedStateFromError(error: Error): ErrorBoundaryState {
    return {
      hasError: true,
      message: error?.message || String(error) || 'Неизвестная ошибка интерфейса',
      stack: error?.stack || '',
    };
  }

  componentDidCatch(error: Error, info: ErrorInfo) {
    try {
      const compact = (raw?: string | null, maxLen = 320) =>
        (raw || '').replace(/\s+/g, ' ').trim().slice(0, maxLen);
      const compStack = compact(info?.componentStack, 320);
      const errStack = compact(error?.stack, 240);
      const details = [
        `Сбой отрисовки: ${error?.message || String(error)}`,
        compStack ? `componentStack=[${compStack}]` : '',
        errStack ? `stack=[${errStack}]` : '',
      ]
        .filter(Boolean)
        .join(' | ');
      activityLogger.log('ERR', 'ReactUI', details, { errorCode: 'UI_CRASH' });
      if (info?.componentStack) {
        console.error('React ErrorBoundary:', error, info.componentStack);
      }
    } catch {
      // ignore secondary logging failures
    }
  }

  render() {
    if (!this.state.hasError) {
      return this.props.children;
    }

    return (
      <div
        className="app-shell"
        style={{
          padding: 20,
          justifyContent: 'center',
          alignItems: 'center',
          overflowY: 'auto',
        }}
      >
        <div className="card" style={{ maxWidth: 680, width: '100%', borderColor: 'var(--rose-border)' }}>
          <div className="card-hdr">
            <span className="card-title" style={{ color: 'var(--rose-bright)' }}>
              Ошибка отображения интерфейса (Huawei E173 Studio)
            </span>
            <span className="pill pill-rose mono">UI_CRASH</span>
          </div>
          <div className="card-body" style={{ gap: 10 }}>
            <div className="mono" style={{ fontWeight: 600, color: 'var(--text-primary)', overflowWrap: 'anywhere' }}>
              {this.state.message}
            </div>
            {this.state.stack && (
              <pre
                className="well mono"
                style={{
                  margin: 0,
                  padding: 10,
                  maxHeight: 220,
                  overflowY: 'auto',
                  fontSize: 11,
                  color: 'var(--text-secondary)',
                  whiteSpace: 'pre-wrap',
                  overflowWrap: 'anywhere',
                }}
              >
                {this.state.stack}
              </pre>
            )}
            <div className="row wrap">
              <button
                className="btn btn-primary"
                onClick={() => window.location.reload()}
              >
                Перезагрузить интерфейс
              </button>
              <button
                className="btn"
                onClick={() => this.setState({ hasError: false, message: '', stack: '' })}
              >
                Попробовать восстановить
              </button>
            </div>
          </div>
        </div>
      </div>
    );
  }
}
