import { useState } from 'react';
import type {
  CallHistoryDto,
  ConstructorStateDto,
  ModemDto,
  NavTabId,
  SmsMessageDto,
  UssdLogDto,
} from '../types/models';

interface ConstructorScreenProps {
  state: ConstructorStateDto;
  activeModem: ModemDto;
  ussdLog: UssdLogDto[];
  smsMessages: SmsMessageDto[];
  callNumber: string;
  callActive: boolean;
  callHistory: CallHistoryDto[];
  onChangeState: (next: ConstructorStateDto) => void;
  onSendUssd: (code: string) => void;
  onChangeCallNumber: (num: string) => void;
  onToggleCall: () => void;
  onOpenTab: (tab: NavTabId) => void;
  onNotify: (msg: string, variant?: 'cyan' | 'emerald' | 'amber') => void;
}

const WIDGET_META: Record<string, string> = {
  ussd: 'USSD',
  sms: 'SMS',
  calls: 'Звонки',
  modem: 'Модем и сеть',
};

export function ConstructorScreen({
  state,
  activeModem,
  ussdLog,
  smsMessages,
  callNumber,
  callActive,
  callHistory,
  onChangeState,
  onSendUssd,
  onChangeCallNumber,
  onToggleCall,
  onOpenTab,
  onNotify,
}: ConstructorScreenProps) {
  const [popover, setPopover] = useState(false);
  const [newPresetName, setNewPresetName] = useState('');
  const [ussdDraft, setUssdDraft] = useState('*100#');

  const gridCls = state.layout === 'strip4x1' ? 'grid-4' : 'grid-2';

  const toggleModule = (k: string) => {
    const modules = state.modules.includes(k)
      ? state.modules.filter((x) => x !== k)
      : [...state.modules, k];
    onChangeState({ ...state, modules });
  };

  const toggleMin = (k: string) => {
    onChangeState({
      ...state,
      minimized: { ...state.minimized, [k]: !state.minimized[k] },
    });
  };

  const renderWidget = (k: string) => {
    if (k === 'ussd') {
      return (
        <table className="prop-table narrow">
          <tbody>
            <tr>
              <td className="p-label">Запрос</td>
              <td className="p-ctrl">
                <div className="ctrl-box">
                  <input className="input mono" value={ussdDraft} onChange={(e) => setUssdDraft(e.target.value)} />
                  <button className="btn btn-xs btn-primary" onClick={() => onSendUssd(ussdDraft)}>Отпр.</button>
                </div>
              </td>
            </tr>
            {ussdLog.slice(0, 2).map((r, i) => (
              <tr key={`${r.ts}-${i}`}>
                <td className="p-label mono card-sub">[{r.ts}] {r.cmd}</td>
                <td className="p-ctrl mono" style={{ color: 'var(--emerald-bright)' }}>{r.resp}</td>
              </tr>
            ))}
          </tbody>
        </table>
      );
    }
    if (k === 'sms') {
      const latest = smsMessages[0];
      return (
        <table className="prop-table narrow">
          <tbody>
            <tr>
              <td className="p-label">Память</td>
              <td className="p-ctrl mono" style={{ color: 'var(--cyan-bright)' }}>
                SIM: 0/5 · БД: {smsMessages.length}
              </td>
            </tr>
            <tr>
              <td className="p-label">{latest?.sender ?? 'Нет SMS'}</td>
              <td className="p-ctrl card-sub" style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                {latest?.text ?? '—'}
              </td>
            </tr>
            <tr>
              <td className="p-label">Быстрое действие</td>
              <td className="p-ctrl">
                <button className="btn btn-xs" onClick={() => onOpenTab('sms')}>Открыть SMS</button>
              </td>
            </tr>
          </tbody>
        </table>
      );
    }
    if (k === 'calls') {
      return (
        <table className="prop-table narrow">
          <tbody>
            <tr>
              <td className="p-label">Линия</td>
              <td className="p-ctrl mono" style={{ color: 'var(--cyan-bright)' }}>
                {callActive ? 'Активный' : 'Ожидание'}
              </td>
            </tr>
            <tr>
              <td className="p-label">Номер</td>
              <td className="p-ctrl">
                <div className="ctrl-box">
                  <input className="input mono" value={callNumber} onChange={(e) => onChangeCallNumber(e.target.value)} />
                  <button className="btn btn-xs btn-primary" onClick={onToggleCall}>
                    {callActive ? 'Стоп' : 'Звон.'}
                  </button>
                </div>
              </td>
            </tr>
            <tr>
              <td className="p-label">Последний</td>
              <td className="p-ctrl mono card-sub">{callHistory[0]?.number ?? '—'}</td>
            </tr>
          </tbody>
        </table>
      );
    }
    return (
      <table className="prop-table narrow">
        <tbody>
          <tr>
            <td className="p-label">Порт / Модем</td>
            <td className="p-ctrl mono" style={{ fontWeight: 600 }}>
              {activeModem.name} ({activeModem.activePort})
            </td>
          </tr>
          <tr>
            <td className="p-label">Оператор / Сеть</td>
            <td className="p-ctrl">{activeModem.operator} · {activeModem.netType}</td>
          </tr>
          <tr>
            <td className="p-label">Сигнал / Баланс</td>
            <td className="p-ctrl mono" style={{ color: activeModem.online ? 'var(--emerald-bright)' : 'var(--text-muted)' }}>
              {activeModem.signalDbm} dBm · {activeModem.balance}
            </td>
          </tr>
        </tbody>
      </table>
    );
  };

  return (
    <>
      <div className="card">
        <div className="card-hdr">
          <div className="row wrap">
            <span className="card-sub">Пресеты:</span>
            <div className="seg-group">
              {Object.keys(state.presets).map((p) => (
                <button
                  key={p}
                  className={`seg-btn ${state.activePreset === p ? 'active' : ''}`}
                  onClick={() => onChangeState({ ...state, activePreset: p, modules: [...state.presets[p]] })}
                >
                  {p}
                </button>
              ))}
            </div>
          </div>
          <div className="row wrap">
            <div className="seg-group">
              <button className={`seg-btn ${state.layout === 'grid2x2' ? 'active' : ''}`} onClick={() => onChangeState({ ...state, layout: 'grid2x2' })}>
                Сетка 2×2
              </button>
              <button className={`seg-btn ${state.layout === 'strip4x1' ? 'active' : ''}`} onClick={() => onChangeState({ ...state, layout: 'strip4x1' })}>
                Полоса 4×1
              </button>
              <button className={`seg-btn ${state.layout === 'cols2' ? 'active' : ''}`} onClick={() => onChangeState({ ...state, layout: 'cols2' })}>
                2 колонки
              </button>
            </div>
            <input
              className="input"
              style={{ width: 110, padding: '3px 7px' }}
              value={newPresetName}
              onChange={(e) => setNewPresetName(e.target.value)}
              placeholder="Имя пресета..."
            />
            <button
              className="btn btn-xs btn-primary"
              onClick={() => {
                const v = newPresetName.trim();
                if (!v) return;
                onChangeState({
                  ...state,
                  activePreset: v,
                  presets: { ...state.presets, [v]: [...state.modules] },
                });
                setNewPresetName('');
                onNotify(`Пресет «${v}» сохранён`, 'emerald');
              }}
            >
              Сохранить
            </button>
            <button className="btn btn-xs" onClick={() => setPopover((v) => !v)}>⚙ Модули</button>
            <button
              className="btn btn-xs"
              onClick={() => {
                onChangeState({ ...state, layout: 'grid2x2', minimized: {} });
                onNotify('Авто-сетка применена');
              }}
            >
              ⊞ Авто-сетка
            </button>
          </div>
        </div>
        {popover && (
          <div className="card-body" style={{ padding: '8px 12px', borderTop: '1px solid var(--border-hairline)' }}>
            <div className="row wrap" style={{ gap: 14 }}>
              {Object.entries(WIDGET_META).map(([k, label]) => (
                <label key={k} className="row" style={{ cursor: 'pointer' }}>
                  <input
                    type="checkbox"
                    checked={state.modules.includes(k)}
                    onChange={() => toggleModule(k)}
                    style={{ accentColor: 'var(--cyan)' }}
                  />
                  <span>{label}</span>
                </label>
              ))}
            </div>
          </div>
        )}
      </div>

      <div className={`argus-grid ${gridCls}`} style={{ alignItems: 'stretch' }}>
        {state.modules.map((k) => (
          <div key={k} className="card">
            <div className="card-hdr">
              <span className="card-title">⋮ {WIDGET_META[k] ?? k}</span>
              <div className="row" style={{ gap: 4 }}>
                <button className="btn btn-xs" onClick={() => toggleMin(k)}>−</button>
                <button className="btn btn-xs" onClick={() => toggleModule(k)}>×</button>
              </div>
            </div>
            {!state.minimized[k] && <div className="card-body flush">{renderWidget(k)}</div>}
          </div>
        ))}
      </div>
    </>
  );
}
