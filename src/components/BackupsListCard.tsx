import { useEffect, useState } from 'react';
import { tauriBridge } from '../api/tauriBridge';
import type { BackupEntryDto } from '../types/models';

interface BackupsListCardProps {
  onNotify: (msg: string, variant?: 'cyan' | 'emerald' | 'amber' | 'rose') => void;
}

export function BackupsListCard({ onNotify }: BackupsListCardProps) {
  const [items, setItems] = useState<BackupEntryDto[]>([]);
  const [confirmName, setConfirmName] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const load = async () => {
    try {
      const res = await tauriBridge.backupList();
      setItems(Array.isArray(res.data) ? res.data : []);
    } catch {
      setItems([]);
    }
  };

  useEffect(() => {
    void load();
  }, []);

  const fmtSize = (bytes: number) => {
    if (bytes < 1024) return `${bytes} Б`;
    if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} КБ`;
    return `${(bytes / (1024 * 1024)).toFixed(2)} МБ`;
  };

  const handleRestore = async (name: string) => {
    if (confirmName !== name) {
      setConfirmName(name);
      onNotify(`Нажмите «Точно?» ещё раз для восстановления «${name}»`, 'amber');
      window.setTimeout(() => setConfirmName((cur) => (cur === name ? null : cur)), 5000);
      return;
    }
    setBusy(true);
    setConfirmName(null);
    try {
      const res = await tauriBridge.backupRestore(name);
      onNotify(res.message, 'emerald');
    } catch (err) {
      onNotify(err instanceof Error ? err.message : 'Ошибка восстановления бэкапа', 'rose');
    } finally {
      setBusy(false);
    }
  };

  return (
    <div style={{ borderTop: '1px solid var(--border-card)', padding: '10px 12px' }}>
      <div className="row-between" style={{ marginBottom: 6 }}>
        <span style={{ fontSize: 12, fontWeight: 600 }}>
          Архив резервных копий (UserData/Backups/)
        </span>
        <button className="btn btn-xs" onClick={() => void load()} disabled={busy}>
          Обновить список
        </button>
      </div>
      {items.length ? (
        <div className="table-wrap" style={{ maxHeight: 190, overflowY: 'auto' }}>
          <table className="data-table mono resp-table" style={{ fontSize: 11.5 }}>
            <thead>
              <tr>
                <th>Имя копии</th>
                <th style={{ width: 64 }}>Тип</th>
                <th style={{ width: 88 }}>Размер</th>
                <th style={{ width: 145 }}>Дата</th>
                <th className="act" style={{ width: 118 }}>Действие</th>
              </tr>
            </thead>
            <tbody>
              {items.map((b) => (
                <tr key={b.name}>
                  <td className="resp-title-cell" style={{ overflowWrap: 'anywhere', fontWeight: 600 }}>{b.name}</td>
                  <td data-label="Тип"><span className="pill pill-cyan">{b.kind.toUpperCase()}</span></td>
                  <td data-label="Размер">{fmtSize(b.sizeBytes)}</td>
                  <td data-label="Дата" className="card-sub">{b.modified}</td>
                  <td className="act">
                    <button
                      className={`btn btn-xs ${confirmName === b.name ? 'btn-solid-danger' : ''}`}
                      disabled={busy}
                      onClick={() => void handleRestore(b.name)}
                    >
                      {confirmName === b.name ? 'Точно?' : 'Восстановить'}
                    </button>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      ) : (
        <div className="card-sub" style={{ fontSize: 11.5 }}>
          Резервных копий пока нет — нажмите «Бэкап сейчас» выше.
        </div>
      )}
    </div>
  );
}
