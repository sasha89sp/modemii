import { useState } from 'react';
import type { ModemDto } from '../types/models';

interface MultimodemScreenProps {
  modems: ModemDto[];
  activeModemId: string;
  multiMode: 'parallel' | 'sequential';
  multiScenario: string;
  scenarioNames?: string[];
  multiRunning: boolean;
  onSetMode: (mode: 'parallel' | 'sequential') => void;
  onSetScenario: (scenario: string) => void;
  onToggleChecked: (id: string) => void;
  onSelectActive: (id: string, openModem?: boolean) => void;
  onRenameActive: (name: string) => void;
  onRunBatch: () => void;
}

export function MultimodemScreen({
  modems,
  activeModemId,
  multiMode,
  multiScenario,
  scenarioNames = [],
  multiRunning,
  onSetMode,
  onSetScenario,
  onToggleChecked,
  onSelectActive,
  onRenameActive,
  onRunBatch,
}: MultimodemScreenProps) {
  const [newName, setNewName] = useState('');
  const active = modems.find((m) => m.id === activeModemId) ?? modems[0];

  return (
    <div className="card">
      <div className="card-hdr">
        <span className="card-title">Центр управления модемами (Multi-Modem)</span>
        <div className="row wrap">
          <div className="seg-group" style={{ width: 'min(210px, 100%)' }}>
            <button className={`seg-btn ${multiMode === 'parallel' ? 'active' : ''}`} onClick={() => onSetMode('parallel')}>
              Параллельно
            </button>
            <button className={`seg-btn ${multiMode === 'sequential' ? 'active' : ''}`} onClick={() => onSetMode('sequential')}>
              По очереди
            </button>
          </div>
          <select
            className="select"
            style={{ flex: '1 1 190px', minWidth: 0, maxWidth: '100%' }}
            value={multiScenario}
            onChange={(e) => onSetScenario(e.target.value)}
          >
            {(scenarioNames.length > 0
              ? scenarioNames
              : ['Проверка номера + Баланс + SMS', 'Голосовой тест IVR + DTMF + Баланс']
            ).map((name) => (
              <option key={name} value={name}>{name}</option>
            ))}
          </select>
          <button className="btn btn-primary" disabled={multiRunning} onClick={onRunBatch}>
            ▶ {multiRunning ? 'Выполнение...' : 'Запустить'}
          </button>
        </div>
      </div>

      <div className="card-body flush">
        <div className="table-wrap">
          <table className="data-table resp-table">
            <thead>
              <tr>
                <th style={{ width: 36 }}>✓</th>
                <th>Модем / Порт</th>
                <th>Статус</th>
                <th>Оператор / Сеть</th>
                <th>Сигнал</th>
                <th>Прогресс / Опрос</th>
                <th className="act">Действие</th>
              </tr>
            </thead>
            <tbody>
              {modems.length ? (
                modems.map((m) => {
                  const isAct = m.id === activeModemId;
                  return (
                    <tr
                      key={m.id}
                      className={isAct ? 'row-active' : ''}
                      style={{ cursor: 'pointer' }}
                      onClick={() => onSelectActive(m.id, false)}
                    >
                      <td className="resp-check-cell" onClick={(e) => e.stopPropagation()}>
                        <input
                          type="checkbox"
                          checked={m.checked}
                          onChange={() => onToggleChecked(m.id)}
                          style={{ accentColor: 'var(--cyan)' }}
                        />
                      </td>
                      <td className="mono resp-title-cell" style={{ fontWeight: 600 }}>
                        {m.name} ({m.activePort})
                        {isAct && (
                          <span className="pill pill-cyan" style={{ marginLeft: 6 }}>
                            Активный
                          </span>
                        )}
                      </td>
                      <td data-label="Статус">
                        <span className={`pill ${m.online ? 'pill-emerald' : 'pill-rose'}`}>
                          {m.online ? 'ОНЛАЙН' : 'НЕТ SIM'}
                        </span>
                      </td>
                      <td data-label="Оператор / Сеть">
                        {m.operator} <span className="card-sub">· {m.netType}</span>
                      </td>
                      <td data-label="Сигнал" className="mono">
                        {m.signalPct}% ({m.signalDbm} dBm)
                      </td>
                      <td data-label="Прогресс / Опрос" className="mono card-sub resp-stack" style={{ minWidth: 160 }}>
                        <div>{m.progressPct > 0 || (m.progressNote && m.progressNote !== 'Ожидание') ? m.progressNote : m.pollNote}</div>
                        {(m.progressPct > 0 || multiRunning) && (
                          <div style={{ marginTop: 4, height: 5, background: 'var(--bg-input)', borderRadius: 99, overflow: 'hidden' }}>
                            <div style={{ width: `${m.progressPct}%`, height: '100%', background: 'var(--cyan)', transition: 'width 0.2s ease' }} />
                          </div>
                        )}
                      </td>
                      <td className="act" onClick={(e) => e.stopPropagation()}>
                        <button className="btn btn-xs" onClick={() => onSelectActive(m.id, true)}>
                          Открыть
                        </button>
                      </td>
                    </tr>
                  );
                })
              ) : (
                <tr>
                  <td colSpan={7} style={{ textAlign: 'center', padding: 22, color: 'var(--text-muted)' }}>
                    USB-модемы не обнаружены. Подключите модем и нажмите «Поиск COM» на вкладке «Модем и сеть».
                  </td>
                </tr>
              )}
            </tbody>
          </table>
        </div>

        <table className="prop-table" style={{ borderTop: '1px solid var(--border-card)' }}>
          <tbody>
            <tr>
              <td className="p-label">
                Переименовать активный модем ({active ? `${active.name} / ${active.activePort}` : 'нет'})
              </td>
              <td className="p-ctrl">
                <div className="ctrl-box">
                  <input
                    className="input"
                    value={newName}
                    disabled={!active}
                    onChange={(e) => setNewName(e.target.value)}
                    placeholder="Новое имя (напр. МТС-1)"
                  />
                  <button
                    className="btn"
                    disabled={!active}
                    onClick={() => {
                      onRenameActive(newName);
                      setNewName('');
                    }}
                  >
                    Переименовать
                  </button>
                </div>
              </td>
            </tr>
          </tbody>
        </table>
      </div>
    </div>
  );
}
