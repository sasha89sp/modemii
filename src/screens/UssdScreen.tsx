import { useState } from 'react';
import type { UssdLogDto, UssdPresetDto } from '../types/models';

interface UssdScreenProps {
  ussdMode: string;
  ussdDcs: string;
  ussdLog: UssdLogDto[];
  presets: UssdPresetDto[];
  onSetMode: (mode: string) => void;
  onSetDcs: (dcs: string) => void;
  onClearLog: () => void;
  onSend: (code: string) => void;
  onTogglePreset: (id: string) => void;
  onAddPreset: (title: string, code: string) => void;
  onDeletePreset: (id: string) => void;
  onRunBatch: (pauseSec: number, repeats: number) => void;
}

export function UssdScreen({
  ussdMode,
  ussdDcs,
  ussdLog,
  presets,
  onSetMode,
  onSetDcs,
  onClearLog,
  onSend,
  onTogglePreset,
  onAddPreset,
  onDeletePreset,
  onRunBatch,
}: UssdScreenProps) {
  const [input, setInput] = useState('*100#');
  const [title, setTitle] = useState('');
  const [code, setCode] = useState('');
  const [pauseSec, setPauseSec] = useState(3);
  const [repeats, setRepeats] = useState(1);

  return (
    <>
      <div className="card">
        <div className="card-hdr">
          <span className="card-title">USSD-запросы (DCS 15 GSM-7 / DCS 72 UCS-2)</span>
          <div className="row wrap">
            <div className="seg-group" style={{ width: 'min(190px, 100%)' }}>
              {['Авто CS+PS', 'Только 2G'].map((m) => (
                <button key={m} className={`seg-btn ${ussdMode === m ? 'active' : ''}`} onClick={() => onSetMode(m)}>
                  {m}
                </button>
              ))}
            </div>
            <div className="seg-group" style={{ width: 'min(200px, 100%)' }}>
              {['DCS 15', 'DCS 72', 'CUSD=2'].map((d) => (
                <button key={d} className={`seg-btn ${ussdDcs === d ? 'active' : ''}`} onClick={() => onSetDcs(d)}>
                  {d}
                </button>
              ))}
            </div>
            <button className="btn btn-xs" onClick={onClearLog}>Очистить</button>
          </div>
        </div>

        <div className="card-body" style={{ padding: '8px 12px', borderBottom: '1px solid var(--border-hairline)' }}>
          <div className="row">
            <input
              className="input mono"
              style={{ flex: 1 }}
              value={input}
              onChange={(e) => setInput(e.target.value)}
              onKeyDown={(e) => e.key === 'Enter' && onSend(input)}
              placeholder="*100#"
            />
            <button className="btn btn-primary" onClick={() => onSend(input)}>
              Отправить
            </button>
          </div>
        </div>

        <div className="table-wrap" style={{ maxHeight: 220, overflowY: 'auto' }}>
          <table className="data-table mono">
            <thead>
              <tr>
                <th style={{ width: 86 }}>Время</th>
                <th style={{ width: 120 }}>Команда</th>
                <th style={{ width: 76 }}>DCS</th>
                <th>Ответ сети</th>
              </tr>
            </thead>
            <tbody>
              {ussdLog.length ? (
                ussdLog.map((r, i) => (
                  <tr key={`${r.ts}-${i}`}>
                    <td className="card-sub">{r.ts}</td>
                    <td style={{ color: 'var(--cyan-bright)' }}>{r.cmd}</td>
                    <td className="card-sub">{r.dcs}</td>
                    <td style={{ color: 'var(--emerald-bright)' }}>{r.resp}</td>
                  </tr>
                ))
              ) : (
                <tr>
                  <td colSpan={4} style={{ textAlign: 'center', padding: 18, color: 'var(--text-muted)' }}>
                    Журнал USSD пуст
                  </td>
                </tr>
              )}
            </tbody>
          </table>
        </div>
      </div>

      <div className="card">
        <div className="card-hdr">
          <span className="card-title">Сохранённые USSD и пакетный запуск</span>
          <div className="row wrap">
            <span className="card-sub">Пауза (с):</span>
            <input
              type="number"
              min={1}
              max={60}
              className="input mono"
              style={{ width: 58, padding: '3px 6px' }}
              value={pauseSec}
              onChange={(e) => setPauseSec(Number(e.target.value) || 1)}
            />
            <span className="card-sub">Повторы:</span>
            <input
              type="number"
              min={1}
              max={10}
              className="input mono"
              style={{ width: 52, padding: '3px 6px' }}
              value={repeats}
              onChange={(e) => setRepeats(Number(e.target.value) || 1)}
            />
            <button className="btn btn-xs btn-primary" onClick={() => onRunBatch(pauseSec, repeats)}>
              ▶ Пакетный запуск
            </button>
          </div>
        </div>

        <div className="card-body" style={{ padding: '8px 12px', borderBottom: '1px solid var(--border-hairline)' }}>
          <div className="row wrap">
            <input
              className="input"
              style={{ flex: 1, minWidth: 120 }}
              value={title}
              onChange={(e) => setTitle(e.target.value)}
              placeholder="Название"
            />
            <input
              className="input mono"
              style={{ width: 'min(160px, 100%)' }}
              value={code}
              onChange={(e) => setCode(e.target.value)}
              placeholder="Код (*100#)"
            />
            <button
              className="btn"
              onClick={() => {
                onAddPreset(title, code);
                setTitle('');
                setCode('');
              }}
            >
              + Добавить
            </button>
          </div>
        </div>

        <div className="table-wrap">
          <table className="data-table">
            <thead>
              <tr>
                <th style={{ width: 36 }}>✓</th>
                <th style={{ width: 130 }}>Код</th>
                <th>Название</th>
                <th style={{ width: 80 }}>DCS</th>
                <th className="act">Действия</th>
              </tr>
            </thead>
            <tbody>
              {presets.map((p) => (
                <tr key={p.id}>
                  <td>
                    <input
                      type="checkbox"
                      checked={p.checked}
                      onChange={() => onTogglePreset(p.id)}
                      style={{ accentColor: 'var(--cyan)' }}
                    />
                  </td>
                  <td className="mono" style={{ color: 'var(--cyan-bright)', fontWeight: 600 }}>{p.code}</td>
                  <td>{p.title}</td>
                  <td className="mono card-sub">{p.dcs}</td>
                  <td className="act">
                    <div className="row" style={{ justifyContent: 'flex-end' }}>
                      <button className="btn btn-xs btn-primary" onClick={() => onSend(p.code)}>▶</button>
                      <button className="btn btn-xs btn-solid-danger" onClick={() => onDeletePreset(p.id)}>×</button>
                    </div>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </div>
    </>
  );
}
