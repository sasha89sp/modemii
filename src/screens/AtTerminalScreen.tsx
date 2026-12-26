import { useState } from 'react';

interface AtTerminalScreenProps {
  lines: string[];
  onSend: (cmd: string) => void;
  onClear: () => void;
}

const QUICK_CMDS = ['ATI', 'AT+CPIN?', 'AT+CSQ', 'AT+CREG?', 'AT+COPS?', 'AT^SYSINFO', 'AT^CARDLOCK?'];

export function AtTerminalScreen({ lines, onSend, onClear }: AtTerminalScreenProps) {
  const [cmd, setCmd] = useState('ATI');

  return (
    <div className="card" style={{ flex: 1, minHeight: 420 }}>
      <div className="card-hdr">
        <div className="row wrap">
          {QUICK_CMDS.map((c) => (
            <button
              key={c}
              className="btn btn-xs mono"
              onClick={() => {
                setCmd(c);
                onSend(c);
              }}
            >
              {c}
            </button>
          ))}
        </div>
        <button className="btn btn-xs" onClick={onClear}>Очистить</button>
      </div>

      <div className="card-body" style={{ padding: '8px 12px', borderBottom: '1px solid var(--border-hairline)', flex: 0 }}>
        <div className="row">
          <input
            className="input mono"
            style={{ flex: 1 }}
            value={cmd}
            onChange={(e) => setCmd(e.target.value)}
            onKeyDown={(e) => e.key === 'Enter' && onSend(cmd)}
          />
          <button className="btn btn-primary" onClick={() => onSend(cmd)}>Отправить</button>
        </div>
      </div>

      <div
        className="well mono"
        style={{
          margin: '10px 12px',
          padding: 10,
          flex: 1,
          minHeight: 280,
          overflowY: 'auto',
          whiteSpace: 'pre-wrap',
          color: 'var(--emerald-bright)',
          fontSize: 12,
          lineHeight: 1.55,
        }}
      >
        {lines.join('\n') || 'Терминал очищен. Выберите команду выше или введите AT-команду.'}
      </div>
    </div>
  );
}
