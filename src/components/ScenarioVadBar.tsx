import { useEffect, useState } from 'react';

interface ScenarioVadBarProps {
  vadRmsThreshold: number;
  vadMaxWaitSec: number;
  muteMicInScenario: boolean;
  onSave: (next: {
    vadRmsThreshold: number;
    vadMaxWaitSec: number;
    muteMicInScenario: boolean;
  }) => void;
}

export function ScenarioVadBar({
  vadRmsThreshold,
  vadMaxWaitSec,
  muteMicInScenario,
  onSave,
}: ScenarioVadBarProps) {
  const [thr, setThr] = useState(String(vadRmsThreshold));
  const [maxWait, setMaxWait] = useState(String(vadMaxWaitSec));

  useEffect(() => {
    setThr(String(vadRmsThreshold));
  }, [vadRmsThreshold]);

  useEffect(() => {
    setMaxWait(String(vadMaxWaitSec));
  }, [vadMaxWaitSec]);

  const commit = (nextMute = muteMicInScenario) => {
    const parsedThr = Math.max(80, Math.min(5000, Math.round(Number(thr) || 380)));
    const parsedWait = Math.max(5, Math.min(300, Math.round(Number(maxWait) || 45)));
    setThr(String(parsedThr));
    setMaxWait(String(parsedWait));
    onSave({
      vadRmsThreshold: parsedThr,
      vadMaxWaitSec: parsedWait,
      muteMicInScenario: nextMute,
    });
  };

  return (
    <div
      className="row wrap"
      style={{
        gap: 8,
        padding: '7px 9px',
        borderRadius: 6,
        background: 'var(--bg-well)',
        border: '1px solid var(--border-hairline)',
        fontSize: 11.2,
      }}
    >
      <span className="card-sub" style={{ fontWeight: 600 }}>VAD и аудио:</span>
      <label className="row" style={{ gap: 5, minWidth: 0 }}>
        <span className="card-sub">Порог RMS</span>
        <input
          type="number"
          min={80}
          max={5000}
          step={20}
          className="input mono"
          style={{ width: 74, padding: '2px 6px' }}
          value={thr}
          title="Порог громкости (80–5000). Реальный пик RMS пишется в Единый журнал после звонка"
          onChange={(e) => setThr(e.target.value)}
          onBlur={() => commit()}
        />
      </label>
      <label className="row" style={{ gap: 5, minWidth: 0 }}>
        <span className="card-sub">Макс. тишина (с)</span>
        <input
          type="number"
          min={5}
          max={300}
          step={5}
          className="input mono"
          style={{ width: 64, padding: '2px 6px' }}
          value={maxWait}
          title="Сколько секунд максимум ждать паузы робота, если не задано в vad:мс:макс:файл.wav"
          onChange={(e) => setMaxWait(e.target.value)}
          onBlur={() => commit()}
        />
      </label>
      <label className="row" style={{ gap: 5, cursor: 'pointer', minWidth: 0 }}>
        <input
          type="checkbox"
          checked={muteMicInScenario}
          onChange={(e) => commit(e.target.checked)}
          style={{ accentColor: 'var(--cyan)' }}
        />
        <span className="card-sub">Глушить микрофон ПК при WAV</span>
      </label>
      <button type="button" className="btn btn-xs" onClick={() => commit()}>
        Сохранить VAD
      </button>
    </div>
  );
}
