import { useMemo, useState } from 'react';
import type { ContactDto } from '../types/models';
import { sanitizePhoneNumber } from '../utils/sanitize';

interface ContactsScreenProps {
  contacts: ContactDto[];
  onAdd: (name: string, phone: string, target: 'sqlite' | 'sim') => void;
  onDelete: (id: string) => void;
  onCall: (phone: string) => void;
  onSms: (phone: string) => void;
}

export function ContactsScreen({ contacts, onAdd, onDelete, onCall, onSms }: ContactsScreenProps) {
  const [filter, setFilter] = useState<'all' | 'sim' | 'sqlite'>('all');
  const [target, setTarget] = useState<'sqlite' | 'sim'>('sqlite');
  const [search, setSearch] = useState('');
  const [name, setName] = useState('');
  const [phone, setPhone] = useState('');

  const simCount = useMemo(() => contacts.filter((c) => c.source === 'SIM').length, [contacts]);
  const sqliteCount = useMemo(() => contacts.filter((c) => c.source === 'SQLite').length, [contacts]);

  const filtered = useMemo(
    () =>
      contacts.filter((c) => {
        if (filter === 'sim' && c.source !== 'SIM') return false;
        if (filter === 'sqlite' && c.source !== 'SQLite') return false;
        const q = search.trim().toLowerCase();
        if (!q) return true;
        return c.name.toLowerCase().includes(q) || c.phone.toLowerCase().includes(q);
      }),
    [contacts, filter, search],
  );

  return (
    <div className="card">
      <div className="card-hdr">
        <span className="mono" style={{ color: 'var(--cyan-bright)', fontSize: 11.5 }}>
          SIM-кэш: {simCount} · Локально (SQLite): {sqliteCount}
        </span>
        <div className="seg-group" style={{ width: 'min(260px, 100%)' }}>
          {([['all', 'Все'], ['sim', 'Только SIM'], ['sqlite', 'Только SQLite']] as const).map(([k, l]) => (
            <button key={k} className={`seg-btn ${filter === k ? 'active' : ''}`} onClick={() => setFilter(k)}>
              {l}
            </button>
          ))}
        </div>
      </div>

      <div className="card-body" style={{ gap: 8, borderBottom: '1px solid var(--border-card)' }}>
        <div className="row wrap">
          <input
            className="input"
            style={{ flex: 1, minWidth: 120 }}
            value={name}
            onChange={(e) => setName(e.target.value)}
            placeholder="Имя контакта"
          />
          <input
            className="input mono"
            style={{ flex: 1, minWidth: 120 }}
            value={phone}
            onChange={(e) => setPhone(sanitizePhoneNumber(e.target.value))}
            placeholder="+79180000000"
          />
          <button className="btn btn-xs" onClick={() => setPhone('+79180000000')}>Вст.</button>
          <button className="btn btn-xs" onClick={() => setTarget((t) => (t === 'sqlite' ? 'sim' : 'sqlite'))}>
            {target === 'sqlite' ? 'В SQLite' : 'На SIM'}
          </button>
          <button
            className="btn btn-xs btn-primary"
            onClick={() => {
              onAdd(name, phone, target);
              setName('');
              setPhone('');
            }}
          >
            + Добавить
          </button>
        </div>
        <input
          className="input"
          value={search}
          onChange={(e) => setSearch(e.target.value)}
          placeholder="Поиск контактов по имени или номеру..."
        />
      </div>

      <div className="table-wrap" style={{ maxHeight: 420, overflowY: 'auto' }}>
        <table className="data-table">
          <thead>
            <tr>
              <th style={{ width: 96 }}>Источник</th>
              <th>Имя контакта</th>
              <th>Номер / Код</th>
              <th className="act">Действия</th>
            </tr>
          </thead>
          <tbody>
            {filtered.map((c) => (
              <tr key={c.id}>
                <td>
                  <span className={`pill ${c.source === 'SIM' ? 'pill-cyan' : 'pill-emerald'} mono`}>
                    {c.slot}
                  </span>
                </td>
                <td style={{ fontWeight: 500 }}>{c.name}</td>
                <td className="mono" style={{ color: 'var(--text-secondary)' }}>{c.phone}</td>
                <td className="act" style={{ whiteSpace: 'normal' }}>
                  <div className="row wrap" style={{ justifyContent: 'flex-end', gap: 4 }}>
                    <button className="btn btn-xs" onClick={() => onCall(c.phone)}>Вызов</button>
                    <button className="btn btn-xs" onClick={() => onSms(c.phone)}>SMS</button>
                    <button className="btn btn-xs btn-danger" onClick={() => onDelete(c.id)}>
                      Удалить (SIM+БД)
                    </button>
                  </div>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </div>
  );
}
