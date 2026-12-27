import { useEffect, useState } from 'react';

interface SimPinPukModalProps {
  isOpen: boolean;
  simState: string;
  activePort: string;
  onClose: () => void;
  onUnlock: (pin?: string, puk?: string, newPin?: string) => Promise<void>;
  onNotify: (msg: string, variant?: 'cyan' | 'emerald' | 'amber' | 'rose') => void;
}

export function SimPinPukModal({
  isOpen,
  simState,
  activePort,
  onClose,
  onUnlock,
  onNotify,
}: SimPinPukModalProps) {
  const isPukModeDefault = simState.toUpperCase().includes('PUK') || simState.toLowerCase().includes('заблокирован');
  const [mode, setMode] = useState<'pin' | 'puk'>(isPukModeDefault ? 'puk' : 'pin');
  const [pin, setPin] = useState('');
  const [puk, setPuk] = useState('');
  const [newPin, setNewPin] = useState('');
  const [newPinConfirm, setNewPinConfirm] = useState('');
  const [showPassword, setShowPassword] = useState(false);
  const [isBusy, setIsBusy] = useState(false);

  useEffect(() => {
    if (isOpen) {
      setMode(isPukModeDefault ? 'puk' : 'pin');
      setPin('');
      setPuk('');
      setNewPin('');
      setNewPinConfirm('');
      setIsBusy(false);
    }
  }, [isOpen, isPukModeDefault]);

  if (!isOpen) return null;

  const handleSubmit = async () => {
    if (isBusy) return;
    if (mode === 'pin') {
      const cleanPin = pin.trim();
      if (!cleanPin || cleanPin.length < 4 || cleanPin.length > 8 || !/^\d+$/.test(cleanPin)) {
        onNotify('PIN должен содержать от 4 до 8 цифр', 'amber');
        return;
      }
      setIsBusy(true);
      try {
        await onUnlock(cleanPin, undefined, undefined);
        onClose();
      } catch {
        // notification is handled in caller
      } finally {
        setIsBusy(false);
      }
    } else {
      const cleanPuk = puk.trim();
      const cleanNewPin = newPin.trim();
      const cleanConfirm = newPinConfirm.trim();

      if (!cleanPuk || cleanPuk.length !== 8 || !/^\d+$/.test(cleanPuk)) {
        onNotify('PUK-код должен содержать ровно 8 цифр', 'amber');
        return;
      }
      if (!cleanNewPin || cleanNewPin.length < 4 || cleanNewPin.length > 8 || !/^\d+$/.test(cleanNewPin)) {
        onNotify('Новый PIN должен содержать от 4 до 8 цифр', 'amber');
        return;
      }
      if (cleanNewPin !== cleanConfirm) {
        onNotify('Новый PIN и подтверждение не совпадают', 'rose');
        return;
      }
      setIsBusy(true);
      try {
        await onUnlock(undefined, cleanPuk, cleanNewPin);
        onClose();
      } catch {
        // notification is handled in caller
      } finally {
        setIsBusy(false);
      }
    }
  };

  return (
    <div
      className="drawer-backdrop"
      style={{ display: 'flex', alignItems: 'center', justifyContent: 'center', padding: 12, zIndex: 120 }}
      onClick={(e) => {
        if (e.target === e.currentTarget && !isBusy) onClose();
      }}
    >
      <div
        className="card"
        style={{
          width: '100%',
          maxWidth: 420,
          boxShadow: '0 16px 40px rgba(0, 0, 0, 0.7)',
          border: '1px solid var(--border-card-hover)',
        }}
        onClick={(e) => e.stopPropagation()}
      >
        <div className="card-hdr">
          <div className="row" style={{ gap: 8 }}>
            <span className="card-title">Разблокировка SIM-карты</span>
            <span className="pill pill-cyan mono">{activePort || 'COM'}</span>
          </div>
          <button className="btn btn-xs" onClick={onClose} disabled={isBusy}>
            ✕
          </button>
        </div>

        <div className="card-body" style={{ display: 'flex', flexDirection: 'column', gap: 12, padding: 14 }}>
          <div className="seg-group seg-wrap">
            <button
              className={`seg-btn ${mode === 'pin' ? 'active' : ''}`}
              onClick={() => setMode('pin')}
              disabled={isBusy}
            >
              Ввод PIN
            </button>
            <button
              className={`seg-btn ${mode === 'puk' ? 'active' : ''}`}
              onClick={() => setMode('puk')}
              disabled={isBusy}
            >
              Разблокировка PUK
            </button>
          </div>

          <div
            style={{
              padding: '6px 10px',
              borderRadius: 4,
              fontSize: 11,
              background: mode === 'pin' ? 'rgba(34, 211, 238, 0.08)' : 'rgba(245, 158, 11, 0.1)',
              border: `1px solid ${mode === 'pin' ? 'var(--cyan-border)' : 'var(--amber-border)'}`,
              color: mode === 'pin' ? 'var(--cyan-bright)' : 'var(--amber)',
            }}
          >
            {mode === 'pin'
              ? 'Введите PIN-код SIM (4–8 цифр). При 3 неверных попытках потребуется PUK.'
              : 'Введите 8-значный PUK-код с упаковки SIM и задайте новый PIN (4–8 цифр).'}
          </div>

          {mode === 'pin' ? (
            <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
              <label style={{ fontSize: 11, fontWeight: 600, color: 'var(--text-secondary)' }}>
                PIN-код SIM-карты:
              </label>
              <div className="row" style={{ gap: 6 }}>
                <input
                  type={showPassword ? 'text' : 'password'}
                  inputMode="numeric"
                  className="input mono"
                  style={{ flex: 1, fontSize: 15, letterSpacing: '2px' }}
                  maxLength={8}
                  placeholder="••••"
                  value={pin}
                  onChange={(e) => setPin(e.target.value.replace(/\D/g, ''))}
                  onKeyDown={(e) => e.key === 'Enter' && void handleSubmit()}
                  autoFocus
                  disabled={isBusy}
                />
                <button
                  className="btn btn-xs"
                  type="button"
                  onClick={() => setShowPassword((v) => !v)}
                  title={showPassword ? 'Скрыть код' : 'Показать код'}
                >
                  {showPassword ? 'Скрыть' : 'Показ'}
                </button>
              </div>
            </div>
          ) : (
            <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
              <div>
                <label style={{ fontSize: 11, fontWeight: 600, color: 'var(--text-secondary)' }}>
                  PUK-код (8 цифр):
                </label>
                <input
                  type={showPassword ? 'text' : 'password'}
                  inputMode="numeric"
                  className="input mono"
                  style={{ width: '100%', fontSize: 14, letterSpacing: '2px', marginTop: 3 }}
                  maxLength={8}
                  placeholder="12345678"
                  value={puk}
                  onChange={(e) => setPuk(e.target.value.replace(/\D/g, ''))}
                  autoFocus
                  disabled={isBusy}
                />
              </div>
              <div className="argus-grid grid-2" style={{ gap: 6 }}>
                <div>
                  <label style={{ fontSize: 11, fontWeight: 600, color: 'var(--text-secondary)' }}>
                    Новый PIN:
                  </label>
                  <input
                    type={showPassword ? 'text' : 'password'}
                    inputMode="numeric"
                    className="input mono"
                    style={{ width: '100%', fontSize: 14, letterSpacing: '2px', marginTop: 3 }}
                    maxLength={8}
                    placeholder="••••"
                    value={newPin}
                    onChange={(e) => setNewPin(e.target.value.replace(/\D/g, ''))}
                    disabled={isBusy}
                  />
                </div>
                <div>
                  <label style={{ fontSize: 11, fontWeight: 600, color: 'var(--text-secondary)' }}>
                    Повтор нового PIN:
                  </label>
                  <input
                    type={showPassword ? 'text' : 'password'}
                    inputMode="numeric"
                    className="input mono"
                    style={{ width: '100%', fontSize: 14, letterSpacing: '2px', marginTop: 3 }}
                    maxLength={8}
                    placeholder="••••"
                    value={newPinConfirm}
                    onChange={(e) => setNewPinConfirm(e.target.value.replace(/\D/g, ''))}
                    onKeyDown={(e) => e.key === 'Enter' && void handleSubmit()}
                    disabled={isBusy}
                  />
                </div>
              </div>
              <div className="row-between">
                <button
                  className="btn btn-xs"
                  type="button"
                  onClick={() => setShowPassword((v) => !v)}
                >
                  {showPassword ? 'Скрыть символы' : 'Показать символы'}
                </button>
              </div>
            </div>
          )}

          <div className="btn-pair-grid" style={{ marginTop: 6 }}>
            <button className="btn" onClick={onClose} disabled={isBusy}>
              Отмена
            </button>
            <button
              className="btn btn-primary"
              onClick={() => void handleSubmit()}
              disabled={isBusy || (mode === 'pin' ? pin.length < 4 : puk.length !== 8 || newPin.length < 4)}
            >
              {isBusy ? 'Отправка...' : mode === 'pin' ? 'Разблокировать (PIN)' : 'Разблокировать (PUK)'}
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
