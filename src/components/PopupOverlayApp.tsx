import { useEffect, useRef, useState } from 'react';
import { listenPopupSync, tauriBridge } from '../api/tauriBridge';
import type { PopupAlert } from '../types/models';
import { extractOtpCode } from '../utils/otp';

export function PopupOverlayApp() {
  const [popups, setPopups] = useState<PopupAlert[]>([]);
  const [copiedId, setCopiedId] = useState<string | null>(null);
  const rootRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    document.documentElement.classList.add('popup-overlay-mode');
    document.body.classList.add('popup-overlay-mode');

    void tauriBridge.popupGetTheme().then((res) => {
      const mode = res?.data;
      const light =
        mode === 'light' ||
        (mode === 'system' && window.matchMedia('(prefers-color-scheme: light)').matches);
      document.documentElement.classList.toggle('light', light);
      document.documentElement.classList.toggle('dark', !light);
    }).catch(() => {
      document.documentElement.classList.add('dark');
    });

    void tauriBridge.popupGetAll().then((res) => {
      if (Array.isArray(res.data)) setPopups(res.data);
    });

    let unsub: (() => void) | null = null;
    void listenPopupSync((list) => {
      if (Array.isArray(list)) setPopups(list);
    }).then((fn) => {
      unsub = fn;
    });

    return () => {
      document.documentElement.classList.remove('popup-overlay-mode');
      document.body.classList.remove('popup-overlay-mode');
      if (unsub) unsub();
    };
  }, []);

  useEffect(() => {
    if (!popups.length) return;
    const raf = window.requestAnimationFrame(() => {
      const h = rootRef.current?.scrollHeight;
      if (typeof h === 'number' && h > 0) {
        void tauriBridge.popupResize(Math.ceil(h + 6));
      }
    });
    return () => window.cancelAnimationFrame(raf);
  }, [popups]);

  if (!popups.length) return null;

  return (
    <div ref={rootRef} className="popup-overlay-root">
      {popups.map((p) => (
        <div
          key={p.id}
          className="card popup-overlay-card"
          style={{
            borderColor: p.kind === 'sms' ? 'var(--cyan-bright)' : 'var(--emerald-bright)',
          }}
        >
          <div className="card-hdr">
            <span
              className="card-title"
              style={{
                color: p.kind === 'sms' ? 'var(--cyan-bright)' : 'var(--emerald-bright)',
                overflow: 'hidden',
                textOverflow: 'ellipsis',
                whiteSpace: 'nowrap',
              }}
            >
              {p.title}
            </span>
            <button
              className="btn btn-xs"
              style={{ flexShrink: 0 }}
              onClick={() => void tauriBridge.popupDismiss(p.id)}
              aria-label="Закрыть"
            >
              ×
            </button>
          </div>
          <div className="card-body" style={{ gap: 6 }}>
            <div
              className={p.kind === 'call' ? 'mono' : ''}
              style={{ fontWeight: 700, fontSize: p.kind === 'call' ? 14 : 12.5, overflowWrap: 'anywhere' }}
            >
              {p.subtitle}
            </div>
            {p.body && (
              <div
                className="card-sub"
                style={{ maxHeight: 92, overflowY: 'auto', overflowWrap: 'anywhere', lineHeight: 1.4 }}
              >
                {p.body}
              </div>
            )}
            {p.kind === 'call' ? (
              <div className="argus-grid grid-2" style={{ gap: 6, marginTop: 2 }}>
                <button
                  className="btn btn-xs btn-primary"
                  onClick={() => void tauriBridge.popupAction(p.id, 'accept')}
                >
                  Ответить
                </button>
                <button
                  className="btn btn-xs btn-solid-danger"
                  onClick={() => void tauriBridge.popupAction(p.id, 'reject')}
                >
                  Сбросить
                </button>
              </div>
            ) : (
              <div className="row wrap" style={{ gap: 6, marginTop: 2 }}>
                <button
                  className="btn btn-xs"
                  onClick={() => void tauriBridge.popupAction(p.id, 'open')}
                >
                  Открыть SMS
                </button>
                {(() => {
                  const otp = extractOtpCode(p.body);
                  if (!otp) return null;
                  const done = copiedId === p.id;
                  return (
                    <button
                      className={`btn btn-xs ${done ? 'btn-active' : 'btn-primary'}`}
                      onClick={() => {
                        void navigator.clipboard?.writeText(otp).then(() => {
                          setCopiedId(p.id);
                          window.setTimeout(() => setCopiedId((cur) => (cur === p.id ? null : cur)), 1800);
                        });
                      }}
                    >
                      {done ? `Скопировано: ${otp}` : `Копир. код: ${otp}`}
                    </button>
                  );
                })()}
              </div>
            )}
          </div>
        </div>
      ))}
    </div>
  );
}
