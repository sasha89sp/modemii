import { useState } from 'react';
import type { PopupAlert, PopupCorner } from '../types/models';
import { extractOtpCode } from '../utils/otp';

interface PopupStackProps {
  popups: PopupAlert[];
  corner?: PopupCorner;
  onDismiss: (id: string) => void;
  onAcceptCall: (popup: PopupAlert) => void;
  onRejectCall: (popup: PopupAlert) => void;
}

export function PopupStack({
  popups,
  corner = 'bottom-right',
  onDismiss,
  onAcceptCall,
  onRejectCall,
}: PopupStackProps) {
  const [copiedId, setCopiedId] = useState<string | null>(null);
  if (!popups.length) return null;
  return (
    <div className={`popup-box popup-corner-${corner}`}>
      {popups.map((p) => (
        <div
          key={p.id}
          className="card"
          style={{ borderColor: p.kind === 'sms' ? 'var(--cyan-bright)' : 'var(--emerald-bright)' }}
        >
          <div className="card-hdr">
            <span
              className="card-title"
              style={{ color: p.kind === 'sms' ? 'var(--cyan-bright)' : 'var(--emerald-bright)' }}
            >
              {p.title}
            </span>
            <button className="btn btn-xs" onClick={() => onDismiss(p.id)} aria-label="Закрыть">
              ×
            </button>
          </div>
          <div className="card-body" style={{ gap: 6 }}>
            <div className={p.kind === 'call' ? 'mono' : ''} style={{ fontWeight: 700, fontSize: p.kind === 'call' ? 14 : 12.5 }}>
              {p.subtitle}
            </div>
            {p.body && <div className="card-sub">{p.body}</div>}
            {p.kind === 'sms' && (() => {
              const otp = extractOtpCode(p.body);
              if (!otp) return null;
              const done = copiedId === p.id;
              return (
                <button
                  className={`btn btn-xs ${done ? 'btn-active' : 'btn-primary'}`}
                  style={{ alignSelf: 'flex-start' }}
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
            {p.kind === 'call' && (
              <div className="argus-grid grid-2" style={{ gap: 6, marginTop: 2 }}>
                <button className="btn btn-xs btn-primary" onClick={() => onAcceptCall(p)}>
                  Ответить
                </button>
                <button className="btn btn-xs btn-solid-danger" onClick={() => onRejectCall(p)}>
                  Сбросить
                </button>
              </div>
            )}
          </div>
        </div>
      ))}
    </div>
  );
}
