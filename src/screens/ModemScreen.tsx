import { useState } from 'react';
import type { ModemDto, RasConfigDto } from '../types/models';
import { RadialSignalGauge, Sparkline } from '../components/SvgGauges';

interface ModemScreenProps {
  modem: ModemDto;
  netMode: string;
  usbComp: string;
  ras: RasConfigDto;
  onSetNetMode: (mode: string) => void;
  onSetUsbComp: (comp: string) => void;
  onSendNck: (nck: string) => void;
  onPowerAction: (action: 'cfun' | 'reset' | 'usb_reset') => void;
  onScanPorts: () => void;
  onChangeRas: (next: RasConfigDto) => void;
  onToggleRas: () => void;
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
  onPowerAction,
  onScanPorts,
  onChangeRas,
  onToggleRas,
}: ModemScreenProps) {
  const [showPass, setShowPass] = useState(false);
  const [nck, setNck] = useState('');

  return (
    <>
      <div className="argus-grid grid-4">
        <div className="card">
          <div className="card-body" style={{ justifyContent: 'space-between', gap: 4 }}>
            <div className="row-between">
              <span className="card-sub">Модем / Порт</span>
              <span className={`led ${modem.online ? 'led-emerald' : 'led-rose'}`} />
            </div>
            <div className="mono" style={{ fontSize: 15, fontWeight: 700 }}>
              {modem.name} ({modem.activePort})
            </div>
            <div style={{ fontSize: 11, color: modem.id === 'none' ? 'var(--text-muted)' : 'var(--emerald-bright)' }}>
              {modem.id === 'none' ? 'USB-модем не найден' : `${modem.firmware} · USB Hotplug`}
            </div>
          </div>
        </div>

        <div className="card">
          <div className="card-body" style={{ justifyContent: 'space-between', gap: 4 }}>
            <span className="card-sub">Оператор и сеть</span>
            <div style={{ fontSize: 15, fontWeight: 700, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
              {modem.operator}
            </div>
            <div style={{ fontSize: 11, color: modem.online ? 'var(--cyan-bright)' : 'var(--rose-bright)' }}>
              {modem.simState} · {modem.netType}
            </div>
          </div>
        </div>

        <div className="card">
          <div className="card-body" style={{ gap: 4 }}>
            <div className="row-between">
              <div>
                <div className="card-sub">Сигнал (AT+CSQ)</div>
                <div className="mono" style={{ fontSize: 14, fontWeight: 700 }}>
                  {modem.signalDbm} dBm <span className="card-sub">CSQ {modem.csq}</span>
                </div>
              </div>
              <RadialSignalGauge pct={modem.signalPct} online={modem.online} />
            </div>
            <div className="row mono" style={{ fontSize: 10, color: 'var(--text-muted)', gap: 6 }}>
              <span style={{ color: 'var(--cyan-bright)' }}>Rx {modem.rxKbps}k</span>
              <div style={{ flex: 1, minWidth: 0 }}>
                <Sparkline online={modem.online} color="#22d3ee" />
              </div>
              <span style={{ color: 'var(--emerald-bright)' }}>Tx {modem.txKbps}k</span>
            </div>
          </div>
        </div>

        <div className="card">
          <div className="card-body" style={{ justifyContent: 'space-between', gap: 4 }}>
            <span className="card-sub">Баланс / SIM</span>
            <div className="mono" style={{ fontSize: 15, fontWeight: 700, color: modem.online ? 'var(--emerald-bright)' : 'var(--text-primary)' }}>
              {modem.balance}
            </div>
            <div style={{ fontSize: 11, color: 'var(--amber)' }}>{modem.pollNote}</div>
          </div>
        </div>
      </div>

      <div className="argus-grid grid-2">
        <div className="card">
          <div className="card-hdr">
            <span className="card-title">Режим сети (AT^SYSCFG)</span>
            <span className="pill pill-cyan mono">{modem.netType}</span>
          </div>
          <div className="card-body" style={{ justifyContent: 'space-between' }}>
            <div className="argus-grid grid-2" style={{ gap: 8 }}>
              {NET_MODES.map((md) => (
                <button
                  key={md}
                  className={`btn ${netMode === md ? 'btn-active' : ''}`}
                  style={{ padding: '9px 8px' }}
                  onClick={() => onSetNetMode(md)}
                >
                  {md}
                </button>
              ))}
            </div>
            <table className="prop-table compact" style={{ borderTop: '1px solid var(--border-hairline)' }}>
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
            <table className="prop-table compact">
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
                  <td className="p-label">Логин RAS (опц.)</td>
                  <td className="p-ctrl">
                    <div className="ctrl-box">
                      <input className="input" value={ras.user} onChange={(e) => onChangeRas({ ...ras, user: e.target.value })} placeholder="Пусто" />
                    </div>
                  </td>
                </tr>
                <tr>
                  <td className="p-label">Пароль RAS (опц.)</td>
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
                  <td className="p-label">Статус соединения</td>
                  <td className="p-ctrl">
                    <div className="ctrl-box">
                      <span className="mono" style={{ marginRight: 'auto', color: ras.connected ? 'var(--emerald-bright)' : 'var(--text-muted)' }}>
                        • {ras.connected ? 'Подключено' : 'Отключено'}
                      </span>
                      <button className={`btn ${ras.connected ? 'btn-danger' : 'btn-primary'}`} onClick={onToggleRas}>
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
          <div className="row wrap">
            <span className="card-title">Аппаратная диагностика, USB-композиция и сервис</span>
            <span className="card-sub mono">
              PC UI: {modem.activePort} · Voice: {modem.voicePort} · RAS: {modem.rasPort}
            </span>
          </div>
          <button className="btn btn-xs" onClick={onScanPorts}>Поиск COM</button>
        </div>
        <div className="table-wrap">
          <table className="data-table mono">
            <thead>
              <tr>
                <th>Номер SIM</th>
                <th>IMEI</th>
                <th>IMSI</th>
                <th>Прошивка</th>
                <th>AT^CARDLOCK?</th>
              </tr>
            </thead>
            <tbody>
              <tr>
                <td>{modem.simNum}</td>
                <td>{modem.imei}</td>
                <td>{modem.imsi}</td>
                <td>{modem.firmware}</td>
                <td>{modem.cardlock}</td>
              </tr>
            </tbody>
          </table>
        </div>
        <table className="prop-table" style={{ borderTop: '1px solid var(--border-card)' }}>
          <tbody>
            <tr>
              <td className="p-label">
                USB-композиция (AT^U2DIAG)
                <span className="p-hint">Режим составного USB-устройства модема</span>
              </td>
              <td className="p-ctrl">
                <div className="seg-group">
                  {USB_COMPS.map((c) => (
                    <button key={c} className={`seg-btn ${usbComp === c ? 'active' : ''}`} onClick={() => onSetUsbComp(c)}>
                      {c}
                    </button>
                  ))}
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
                    className="btn"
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
              <td className="p-label">Перезагрузка и USB-сервис</td>
              <td className="p-ctrl">
                <div className="seg-group">
                  <button className="seg-btn" onClick={() => onPowerAction('cfun')}>CFUN 0/1</button>
                  <button className="seg-btn" onClick={() => onPowerAction('reset')}>Перезагрузка</button>
                  <button className="seg-btn" onClick={() => onPowerAction('usb_reset')}>Сброс USB</button>
                </div>
              </td>
            </tr>
          </tbody>
        </table>
      </div>
    </>
  );
}
