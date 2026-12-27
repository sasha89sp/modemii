import { useState } from 'react';
import type { ModemDto, RasConfigDto } from '../types/models';
import { RadialSignalGauge, Sparkline } from '../components/SvgGauges';
import { SimPinPukModal } from '../components/SimPinPukModal';

interface ModemScreenProps {
  modem: ModemDto;
  netMode: string;
  usbComp: string;
  ras: RasConfigDto;
  onSetNetMode: (mode: string) => void;
  onSetUsbComp: (comp: string) => void;
  onSendNck: (nck: string) => void;
  onUnlockSim?: (pin?: string, puk?: string, newPin?: string) => Promise<void>;
  onPowerAction: (action: 'cfun' | 'reset' | 'usb_reset') => void;
  onScanPorts: () => void;
  onCheckBalance?: () => void;
  onChangeRas: (next: RasConfigDto) => void;
  onToggleRas: () => void;
  onNotify?: (msg: string, variant?: 'cyan' | 'emerald' | 'amber' | 'rose') => void;
}

const NET_MODES = ['Авто 2G/3G CS+PS', 'Приоритет 3G', 'Только 3G', 'Только 2G GSM'];
const NET_MODE_CMD: Record<string, string> = {
  'Авто 2G/3G CS+PS': 'AT^SYSCFG=2,2,3FFFFFFF,2,4',
  'Приоритет 3G': 'AT^SYSCFG=2,2,3FFFFFFF,1,2',
  'Только 3G': 'AT^SYSCFG=14,2,3FFFFFFF,2,4',
  'Только 2G GSM': 'AT^SYSCFG=13,1,3FFFFFFF,2,4',
};
const USB_COMPS = ['Модем (0)', 'Модем+SD (256)', 'Заводской (255)'];

export function ModemScreen({
  modem,
  netMode,
  usbComp,
  ras,
  onSetNetMode,
  onSetUsbComp,
  onSendNck,
  onUnlockSim,
  onPowerAction,
  onScanPorts,
  onCheckBalance,
  onChangeRas,
  onToggleRas,
  onNotify,
}: ModemScreenProps) {
  const [showPass, setShowPass] = useState(false);
  const [nck, setNck] = useState('');
  const [confirmUsbReset, setConfirmUsbReset] = useState(false);
  const [pendingUsbComp, setPendingUsbComp] = useState<string | null>(null);
  const [pinModalOpen, setPinModalOpen] = useState(false);

  const simNeedsUnlock =
    modem.simState.toUpperCase().includes('PIN') ||
    modem.simState.toUpperCase().includes('PUK') ||
    modem.simState.toLowerCase().includes('требуется pin') ||
    modem.simState.toLowerCase().includes('заблокирован');

  const copyField = async (label: string, val: string) => {
    if (!val || val === '—') return;
    try {
      await navigator.clipboard.writeText(val);
      onNotify?.(`${label} скопирован: ${val}`, 'emerald');
    } catch {
      onNotify?.('Буфер обмена недоступен', 'amber');
    }
  };

  const copyPassport = () => {
    const text = [
      `Модем: ${modem.name} (${modem.activePort})`,
      `Оператор: ${modem.operator} (${modem.netType}, ${modem.simState})`,
      `Сигнал: ${modem.signalDbm} dBm (CSQ ${modem.csq}, ${modem.signalPct}%)`,
      `Номер SIM: ${modem.simNum}`,
      `IMEI: ${modem.imei}`,
      `IMSI: ${modem.imsi}`,
      `Прошивка: ${modem.firmware}`,
      `CARDLOCK: ${modem.cardlock}`,
      `Порты: PC UI=${modem.activePort}, Voice=${modem.voicePort}, RAS=${modem.rasPort}`,
    ].join('\n');
    void copyField('Паспорт модема', text);
  };

  return (
    <>
      {simNeedsUnlock && (
        <div
          className="card"
          style={{
            borderLeft: '4px solid var(--amber)',
            background: 'rgba(245, 158, 11, 0.09)',
            marginBottom: 8,
          }}
        >
          <div className="card-body row-between wrap" style={{ gap: 8, padding: '10px 14px' }}>
            <div className="row" style={{ gap: 10 }}>
              <span className="dot amber pulse" style={{ width: 10, height: 10 }} />
              <div>
                <div style={{ fontWeight: 700, color: 'var(--amber)' }}>
                  Требуется разблокировка SIM ({modem.simState})
                </div>
                <div style={{ fontSize: 11.5, color: 'var(--text-muted)' }}>
                  Для доступа к сети и SMS введите PIN-код или 8-значный PUK
                </div>
              </div>
            </div>
            <button
              className="btn btn-primary"
              style={{ background: 'var(--amber)', color: '#071317', fontWeight: 700 }}
              onClick={() => setPinModalOpen(true)}
            >
              🔑 Ввести PIN / PUK
            </button>
          </div>
        </div>
      )}

      <div className="argus-grid grid-4" style={{ alignItems: 'stretch' }}>
        <div className="card">
          <div className="card-body" style={{ justifyContent: 'space-between', gap: 6 }}>
            <div className="row-between">
              <span className="card-sub">Модем / Порт</span>
              <span className={`led ${modem.online ? 'led-emerald' : 'led-rose'}`} />
            </div>
            <div className="mono" style={{ fontSize: 15, fontWeight: 700, overflowWrap: 'anywhere' }}>
              {modem.name} ({modem.activePort})
            </div>
            <div style={{ fontSize: 11, color: modem.id === 'none' ? 'var(--text-muted)' : 'var(--emerald-bright)' }}>
              {modem.id === 'none' ? 'USB-модем не найден' : `${modem.firmware} · USB Hotplug`}
            </div>
          </div>
        </div>

        <div className="card">
          <div className="card-body" style={{ justifyContent: 'space-between', gap: 6 }}>
            <div className="row-between">
              <span className="card-sub">Оператор и сеть</span>
              <button
                className={`btn btn-xs ${simNeedsUnlock ? 'btn-solid-danger' : ''}`}
                onClick={() => setPinModalOpen(true)}
                title="Ввод PIN / PUK кода SIM-карты"
              >
                PIN / PUK
              </button>
            </div>
            <div style={{ fontSize: 15, fontWeight: 700, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
              {modem.operator}
            </div>
            <div style={{ fontSize: 11, color: modem.online ? 'var(--cyan-bright)' : 'var(--rose-bright)' }}>
              {modem.simState} · {modem.netType}
            </div>
          </div>
        </div>

        <div className="card">
          <div className="card-body" style={{ justifyContent: 'space-between', gap: 4 }}>
            <div className="row-between wrap" style={{ gap: 6 }}>
              <div style={{ minWidth: 0 }}>
                <div className="card-sub">Сигнал (AT+CSQ)</div>
                <div className="mono" style={{ fontSize: 13.5, fontWeight: 700, overflowWrap: 'anywhere' }}>
                  {modem.signalDbm} dBm <span className="card-sub">CSQ {modem.csq}</span>
                </div>
              </div>
              <RadialSignalGauge pct={modem.signalPct} online={modem.online} />
            </div>
            <div
              className="row mono"
              style={{ fontSize: 10, color: 'var(--text-muted)', gap: 6 }}
              title="Индикатор сигнала; живой счётчик трафика RAS появится позже"
            >
              <span style={{ color: 'var(--cyan-bright)' }}>Rx —</span>
              <div style={{ flex: 1, minWidth: 0 }}>
                <Sparkline online={modem.online} color="#22d3ee" />
              </div>
              <span style={{ color: 'var(--emerald-bright)' }}>Tx —</span>
            </div>
          </div>
        </div>

        <div className="card">
          <div className="card-body" style={{ justifyContent: 'space-between', gap: 6 }}>
            <div className="row-between">
              <span className="card-sub">Баланс / SIM</span>
              {onCheckBalance && (
                <button
                  className="btn btn-xs mono"
                  disabled={!modem.online}
                  onClick={onCheckBalance}
                  title="Запросить баланс командой *100#"
                >
                  *100#
                </button>
              )}
            </div>
            <div
              className="mono"
              style={{
                fontSize: 15,
                fontWeight: 700,
                color: modem.balance !== '—' ? 'var(--emerald-bright)' : 'var(--text-primary)',
              }}
            >
              {modem.balance}
            </div>
            <div style={{ fontSize: 11, color: 'var(--amber)' }}>{modem.pollNote}</div>
          </div>
        </div>
      </div>

      <div className="argus-grid grid-2" style={{ alignItems: 'stretch' }}>
        <div className="card">
          <div className="card-hdr">
            <span className="card-title">Режим сети (AT^SYSCFG)</span>
            <span className="pill pill-cyan mono">{modem.netType}</span>
          </div>
          <div className="card-body" style={{ justifyContent: 'space-between', gap: 10 }}>
            <div className="net-modes-grid">
              {NET_MODES.map((md) => (
                <button
                  key={md}
                  className={`btn ${netMode === md ? 'btn-active' : ''}`}
                  onClick={() => onSetNetMode(md)}
                >
                  {md}
                </button>
              ))}
            </div>
            <table className="prop-table kv" style={{ borderTop: '1px solid var(--border-hairline)' }}>
              <tbody>
                <tr>
                  <td className="p-label">Команда</td>
                  <td className="p-ctrl mono" style={{ color: 'var(--cyan-bright)' }}>
                    {NET_MODE_CMD[netMode] ?? 'AT^SYSCFG=2,2,3FFFFFFF,2,4'}
                  </td>
                </tr>
                <tr>
                  <td className="p-label">Статус радиомодуля</td>
                  <td className="p-ctrl mono" style={{ color: modem.online ? 'var(--emerald-bright)' : 'var(--text-muted)' }}>
                    {modem.online ? `Активен · ${modem.operator}` : 'Ожидание SIM'}
                  </td>
                </tr>
              </tbody>
            </table>
          </div>
        </div>

        <div className="card">
          <div className="card-hdr">
            <span className="card-title">Мобильный интернет (Windows RAS)</span>
            <span className="card-sub mono">UserData/rasphone.pbk</span>
          </div>
          <div className="card-body flush">
            <table className="prop-table kv-form">
              <tbody>
                <tr>
                  <td className="p-label">APN</td>
                  <td className="p-ctrl">
                    <div className="ctrl-box">
                      <input className="input mono" value={ras.apn} onChange={(e) => onChangeRas({ ...ras, apn: e.target.value })} />
                    </div>
                  </td>
                </tr>
                <tr>
                  <td className="p-label">Номер дозвона</td>
                  <td className="p-ctrl">
                    <div className="ctrl-box">
                      <input className="input mono" value={ras.dial} onChange={(e) => onChangeRas({ ...ras, dial: e.target.value })} />
                    </div>
                  </td>
                </tr>
                <tr>
                  <td className="p-label">Логин RAS</td>
                  <td className="p-ctrl">
                    <div className="ctrl-box">
                      <input className="input" value={ras.user} onChange={(e) => onChangeRas({ ...ras, user: e.target.value })} placeholder="Необязательно" />
                    </div>
                  </td>
                </tr>
                <tr>
                  <td className="p-label">Пароль RAS</td>
                  <td className="p-ctrl">
                    <div className="ctrl-box">
                      <input
                        type={showPass ? 'text' : 'password'}
                        className="input"
                        value={ras.pass}
                        onChange={(e) => onChangeRas({ ...ras, pass: e.target.value })}
                        placeholder="••••••"
                      />
                      <button className="btn btn-xs" onClick={() => setShowPass((v) => !v)}>
                        {showPass ? 'Скр.' : 'Пок.'}
                      </button>
                    </div>
                  </td>
                </tr>
                <tr>
                  <td className="p-label">Статус</td>
                  <td className="p-ctrl">
                    <div className="ctrl-box">
                      <span
                        className="mono"
                        style={{
                          marginRight: 'auto',
                          display: 'inline-flex',
                          alignItems: 'center',
                          gap: 6,
                          whiteSpace: 'nowrap',
                          color: ras.connected ? 'var(--emerald-bright)' : 'var(--text-muted)',
                        }}
                      >
                        <span className={`led ${ras.connected ? 'led-emerald' : 'led-rose'}`} />
                        {ras.connected ? 'Подключено' : 'Отключено'}
                      </span>
                      <button className={`btn btn-xs ${ras.connected ? 'btn-danger' : 'btn-primary'}`} onClick={onToggleRas}>
                        {ras.connected ? 'Отключить RAS' : 'Подключить RAS'}
                      </button>
                    </div>
                  </td>
                </tr>
              </tbody>
            </table>
          </div>
        </div>
      </div>

      <div className="card">
        <div className="card-hdr">
          <div className="row wrap" style={{ gap: 8 }}>
            <span className="card-title">Аппаратная диагностика, USB-композиция и сервис</span>
            <div className="row wrap mono" style={{ gap: 4 }}>
              <span className="pill pill-cyan">PC UI: {modem.activePort}</span>
              <span className="pill pill-cyan">Voice: {modem.voicePort}</span>
              <span className="pill pill-cyan">RAS: {modem.rasPort}</span>
            </div>
          </div>
          <div className="row wrap" style={{ gap: 6 }}>
            <button
              className={`btn btn-xs ${simNeedsUnlock ? 'btn-solid-danger' : ''}`}
              onClick={() => setPinModalOpen(true)}
              title="Разблокировка SIM-карты (AT+CPIN)"
            >
              🔑 PIN/PUK
            </button>
            <button className="btn btn-xs" onClick={copyPassport} disabled={modem.id === 'none'}>
              Копировать паспорт
            </button>
            <button className="btn btn-xs btn-primary" onClick={onScanPorts}>Поиск COM</button>
          </div>
        </div>
        <div className="table-wrap">
          <table className="data-table mono resp-table">
            <thead>
              <tr>
                <th>Номер SIM (клик = копия)</th>
                <th>IMEI (клик = копия)</th>
                <th>IMSI (клик = копия)</th>
                <th>Прошивка</th>
                <th>LAC / Cell ID</th>
                <th>AT^CARDLOCK?</th>
              </tr>
            </thead>
            <tbody>
              <tr>
                <td
                  data-label="Номер SIM"
                  style={{ cursor: modem.simNum !== '—' ? 'pointer' : 'default', color: modem.simNum !== '—' ? 'var(--cyan-bright)' : undefined }}
                  onClick={() => void copyField('Номер SIM', modem.simNum)}
                  title="Нажмите, чтобы скопировать номер SIM"
                >
                  {modem.simNum}
                </td>
                <td
                  data-label="IMEI"
                  style={{ cursor: modem.imei !== '—' ? 'pointer' : 'default' }}
                  onClick={() => void copyField('IMEI', modem.imei)}
                  title="Нажмите, чтобы скопировать IMEI"
                >
                  {modem.imei}
                </td>
                <td
                  data-label="IMSI"
                  style={{ cursor: modem.imsi !== '—' ? 'pointer' : 'default' }}
                  onClick={() => void copyField('IMSI', modem.imsi)}
                  title="Нажмите, чтобы скопировать IMSI"
                >
                  {modem.imsi}
                </td>
                <td data-label="Прошивка">{modem.firmware}</td>
                <td
                  data-label="LAC / Cell ID"
                  style={{ cursor: (modem.lac && modem.lac !== '—') || (modem.cellId && modem.cellId !== '—') ? 'pointer' : 'default' }}
                  onClick={() => void copyField('LAC/CID', `${modem.lac ?? '—'} / ${modem.cellId ?? '—'}`)}
                  title="Нажмите, чтобы скопировать LAC / Cell ID"
                >
                  {modem.lac ?? '—'} / {modem.cellId ?? '—'}
                </td>
                <td data-label="CARDLOCK">{modem.cardlock}</td>
              </tr>
            </tbody>
          </table>
        </div>
        <table className="prop-table" style={{ borderTop: '1px solid var(--border-card)' }}>
          <tbody>
            <tr>
              <td className="p-label">
                USB-композиция (AT^U2DIAG)
                <span className="p-hint">Двойной клик для безопасности — меняет составное USB-устройство</span>
              </td>
              <td className="p-ctrl">
                <div className="seg-group">
                  {USB_COMPS.map((c) => {
                    const isPending = pendingUsbComp === c;
                    return (
                      <button
                        key={c}
                        className={`seg-btn ${isPending ? 'btn-solid-danger' : usbComp === c ? 'active' : ''}`}
                        onClick={() => {
                          if (isPending) {
                            setPendingUsbComp(null);
                            onSetUsbComp(c);
                          } else {
                            setPendingUsbComp(c);
                            onNotify?.(`Нажмите «${c}» ещё раз для подтверждения`, 'amber');
                            window.setTimeout(() => setPendingUsbComp((cur) => (cur === c ? null : cur)), 4000);
                          }
                        }}
                      >
                        {isPending ? `Точно ${c}?` : c}
                      </button>
                    );
                  })}
                </div>
              </td>
            </tr>
            <tr>
              <td className="p-label">
                Разблокировка NCK-кодом
                <span className="p-hint">8-значный код снятия блокировки оператора (маскируется в логах)</span>
              </td>
              <td className="p-ctrl">
                <div className="ctrl-box">
                  <input
                    className="input mono"
                    maxLength={8}
                    value={nck}
                    onChange={(e) => setNck(e.target.value)}
                    placeholder="8 цифр NCK"
                  />
                  <button
                    className="btn btn-xs"
                    onClick={() => {
                      onSendNck(nck);
                      setNck('');
                    }}
                  >
                    NCK
                  </button>
                </div>
              </td>
            </tr>
            <tr>
              <td className="p-label">
                Перезагрузка и USB-сервис
                <span className="p-hint">Для «Сброс USB» требуется подтверждение (нужны права Администратора)</span>
              </td>
              <td className="p-ctrl">
                <div className="seg-group">
                  <button className="seg-btn" onClick={() => onPowerAction('cfun')}>CFUN 0/1</button>
                  <button className="seg-btn" onClick={() => onPowerAction('reset')}>Перезагрузка</button>
                  <button
                    className={`seg-btn ${confirmUsbReset ? 'btn-solid-danger' : ''}`}
                    onClick={() => {
                      if (confirmUsbReset) {
                        setConfirmUsbReset(false);
                        onPowerAction('usb_reset');
                      } else {
                        setConfirmUsbReset(true);
                        onNotify?.('Нажмите «Точно сбросить?» ещё раз для сброса USB (pnputil)', 'amber');
                        window.setTimeout(() => setConfirmUsbReset(false), 4000);
                      }
                    }}
                  >
                    {confirmUsbReset ? 'Точно сбросить?' : 'Сброс USB'}
                  </button>
                </div>
              </td>
            </tr>
          </tbody>
        </table>
      </div>

      {pinModalOpen && onUnlockSim && (
        <SimPinPukModal
          isOpen={pinModalOpen}
          simState={modem.simState}
          activePort={modem.activePort}
          onClose={() => setPinModalOpen(false)}
          onUnlock={async (pin, puk, newPin) => {
            await onUnlockSim(pin, puk, newPin);
          }}
          onNotify={onNotify ?? (() => {})}
        />
      )}
    </>
  );
}
