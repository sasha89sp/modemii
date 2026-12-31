import { useState } from 'react';
import type { PopupAlert, PopupCorner } from '../types/models';
import { copyTextReliable, extractLastSixDigits } from '../utils/clipboard';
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
  const [copiedKey, setCopiedKey] = useState<string | null>(null);
  if (!popups.length) return null;

  const handleCopy = (key: string, value: string) => {
    void copyTextReliable(value).then((ok) => {
      if (!ok) return;
      setCopiedKey(key);
      window.setTimeout(() => setCopiedKey((cur) => (cur === key ? null : cur)), 1800);
    });
  };

  return (
    <div className={`popup-box popup-corner-${corner}`}>
      {popups.map((p) => {
        const last6 = p.kind === 'call' ? extractLastSixDigits(p.phone || p.subtitle) : null;
        const otp = p.kind === 'sms' ? extractOtpCode(p.body) : null;
        const fullPhone = p.phone || p.subtitle.replace(/\s*\([^)]*\)\s*$/, '').trim();
        return (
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
              {p.kind === 'call' && fullPhone ? (
                <button
                  type="button"
                  className="mono"
                  onClick={() => handleCopy(`${p.id}:phone`, fullPhone)}
                  title="Нажмите, чтобы скопировать весь номер"
                  style={{
                    background: 'transparent',
                    border: 'none',
                    padding: 0,
                    margin: 0,
                    textAlign: 'left',
                    color: copiedKey === `${p.id}:phone` ? 'var(--emerald-bright)' : 'inherit',
                    fontWeight: 700,
                    fontSize: 14,
                    cursor: 'pointer',
                  }}
                >
                  {copiedKey === `${p.id}:phone` ? `Скопировано: ${fullPhone}` : p.subtitle}
                </button>
              ) : (
                <div className={p.kind === 'call' ? 'mono' : ''} style={{ fontWeight: 700, fontSize: p.kind === 'call' ? 14 : 12.5 }}>
                  {p.subtitle}
                </div>
              )}
              {p.body && <div className="card-sub">{p.body}</div>}
              {p.kind === 'sms' && (otp || p.body) && (
                <div className="row wrap" style={{ gap: 6 }}>
                  {otp && (
                    <button
                      className={`btn btn-xs ${copiedKey === `${p.id}:otp` ? 'btn-active' : 'btn-primary'}`}
                      onClick={() => handleCopy(`${p.id}:otp`, otp)}
                    >
                      {copiedKey === `${p.id}:otp` ? `Скопировано: ${otp}` : `Копир. код: ${otp}`}
                    </button>
                  )}
                  {p.body && (
                    <button
                      className={`btn btn-xs ${copiedKey === `${p.id}:body` ? 'btn-active' : ''}`}
                      onClick={() => handleCopy(`${p.id}:body`, p.body)}
                    >
                      {copiedKey === `${p.id}:body` ? 'Текст скопирован' : 'Копир. текст'}
                    </button>
                  )}
                </div>
              )}
              {p.kind === 'call' && (
                <div style={{ display: 'flex', flexDirection: 'column', gap: 5, marginTop: 2 }}>
                  {last6 && (
                    <button
                      type="button"
                      className={`btn btn-xs ${copiedKey === `${p.id}:last6` ? 'btn-active' : ''}`}
                      onClick={() => handleCopy(`${p.id}:last6`, last6)}
                      title={`Скопировать последние 6 цифр номера: ${last6}`}
                    >
                      {copiedKey === `${p.id}:last6` ? `Скопировано: ${last6}` : `Копир. 6 цифр: ${last6}`}
                    </button>
                  )}
                  <div className="argus-grid grid-2" style={{ gap: 6 }}>
                    <button className="btn btn-xs btn-primary" onClick={() => onAcceptCall(p)}>
                      Ответить
                    </button>
                    <button className="btn btn-xs btn-solid-danger" onClick={() => onRejectCall(p)}>
                      Сбросить
                    </button>
                  </div>
                </div>
              )}
            </div>
          </div>
        );
      })}
    </div>
  );
}
