import { useMemo, useRef, useState } from 'react';
import type { ContactDto } from '../types/models';
import { sanitizePhoneNumber } from '../utils/sanitize';

interface ContactExtraFields {
  workPhone: string;
  homePhone: string;
  email: string;
  notes: string;
}

interface ContactsScreenProps {
  contacts: ContactDto[];
  onAdd: (name: string, phone: string, target: 'sqlite' | 'sim', extra: ContactExtraFields) => void | Promise<void>;
  onUpdate: (id: string, name: string, phone: string, extra: ContactExtraFields) => void;
  onDelete: (id: string) => void;
  onCall: (phone: string) => void;
  onSms: (phone: string) => void;
  onNotify?: (msg: string, variant?: 'cyan' | 'emerald' | 'amber') => void;
}

function escapeCsv(v: string): string {
  const s = (v ?? '').replace(/"/g, '""');
  return /[;"\n\r,]/.test(s) ? `"${s}"` : s;
}

function parseCsvLine(line: string): string[] {
  const out: string[] = [];
  let cur = '';
  let inQ = false;
  for (let i = 0; i < line.length; i += 1) {
    const ch = line[i];
    if (ch === '"') {
      if (inQ && line[i + 1] === '"') {
        cur += '"';
        i += 1;
      } else {
        inQ = !inQ;
      }
    } else if ((ch === ';' || ch === ',') && !inQ) {
      out.push(cur.trim());
      cur = '';
    } else {
      cur += ch;
    }
  }
  out.push(cur.trim());
  return out;
}

export function ContactsScreen({ contacts, onAdd, onUpdate, onDelete, onCall, onSms, onNotify }: ContactsScreenProps) {
  const [filter, setFilter] = useState<'all' | 'sim' | 'sqlite'>('all');
  const [target, setTarget] = useState<'sqlite' | 'sim'>('sqlite');
  const [search, setSearch] = useState('');
  const [editingId, setEditingId] = useState<string | null>(null);
  const [showExtra, setShowExtra] = useState(false);

  const [name, setName] = useState('');
  const [phone, setPhone] = useState('');
  const [workPhone, setWorkPhone] = useState('');
  const [homePhone, setHomePhone] = useState('');
  const [email, setEmail] = useState('');
  const [notes, setNotes] = useState('');
  const fileRef = useRef<HTMLInputElement | null>(null);

  const simCount = useMemo(() => contacts.filter((c) => c.source === 'SIM').length, [contacts]);
  const sqliteCount = useMemo(() => contacts.filter((c) => c.source === 'SQLite').length, [contacts]);

  const filtered = useMemo(
    () =>
      contacts.filter((c) => {
        if (filter === 'sim' && c.source !== 'SIM') return false;
        if (filter === 'sqlite' && c.source !== 'SQLite') return false;
        const q = search.trim().toLowerCase();
        if (!q) return true;
        return (
          c.name.toLowerCase().includes(q) ||
          c.phone.toLowerCase().includes(q) ||
          (c.workPhone ?? '').toLowerCase().includes(q) ||
          (c.homePhone ?? '').toLowerCase().includes(q) ||
          (c.email ?? '').toLowerCase().includes(q) ||
          (c.notes ?? '').toLowerCase().includes(q)
        );
      }),
    [contacts, filter, search],
  );

  const resetForm = () => {
    setEditingId(null);
    setName('');
    setPhone('');
    setWorkPhone('');
    setHomePhone('');
    setEmail('');
    setNotes('');
  };

  const handleSubmit = () => {
    const extra = { workPhone, homePhone, email, notes };
    if (editingId) {
      onUpdate(editingId, name, phone, extra);
    } else {
      onAdd(name, phone, target, extra);
    }
    resetForm();
  };

  const handlePaste = async () => {
    try {
      const clip = await navigator.clipboard.readText();
      const cleaned = sanitizePhoneNumber(clip);
      if (cleaned) setPhone(cleaned);
    } catch {
      onNotify?.('Нет доступа к буферу обмена', 'amber');
    }
  };

  const handleExportCsv = () => {
    const header = 'name;phone;work_phone;home_phone;email;notes;source';
    const lines = contacts.map((c) =>
      [c.name, c.phone, c.workPhone ?? '', c.homePhone ?? '', c.email ?? '', c.notes ?? '', c.source]
        .map(escapeCsv)
        .join(';'),
    );
    const csv = `\uFEFF${[header, ...lines].join('\r\n')}`;
    const blob = new Blob([csv], { type: 'text/csv;charset=utf-8' });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = `contacts_${new Date().toISOString().slice(0, 10)}.csv`;
    a.click();
    URL.revokeObjectURL(url);
    onNotify?.(`Экспортировано контактов: ${contacts.length}`, 'emerald');
  };

  const handleImportCsv = async (file: File) => {
    const text = await file.text();
    const lines = text.split(/\r?\n/).map((l) => l.trim()).filter(Boolean);
    let imported = 0;
    for (let i = 0; i < lines.length; i += 1) {
      const cols = parseCsvLine(lines[i]);
      if (i === 0 && cols[0]?.toLowerCase() === 'name') continue;
      if (!cols[0] || !cols[1]) continue;
      await onAdd(cols[0], sanitizePhoneNumber(cols[1]), 'sqlite', {
        workPhone: cols[2] ?? '',
        homePhone: cols[3] ?? '',
        email: cols[4] ?? '',
        notes: cols[5] ?? '',
      });
      imported += 1;
    }
    onNotify?.(`Импортировано контактов из CSV: ${imported}`, imported ? 'emerald' : 'amber');
  };

  return (
    <div className="card">
      <div className="card-hdr">
        <div className="row wrap" style={{ gap: 8 }}>
          <span className="mono" style={{ color: 'var(--cyan-bright)', fontSize: 11.5 }}>
            SIM/USIM: {simCount} · Локальные (SQLite): {sqliteCount}
          </span>
          <button className="btn btn-xs" onClick={handleExportCsv}>Экспорт CSV</button>
          <button className="btn btn-xs" onClick={() => fileRef.current?.click()}>Импорт CSV</button>
          <input
            ref={fileRef}
            type="file"
            accept=".csv,text/csv"
            style={{ display: 'none' }}
            onChange={(e) => {
              const f = e.target.files?.[0];
              if (f) void handleImportCsv(f);
              e.target.value = '';
            }}
          />
        </div>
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
            style={{ flex: '1 1 130px', minWidth: 0 }}
            value={name}
            onChange={(e) => setName(e.target.value)}
            placeholder="Имя контакта"
          />
          <input
            className="input mono"
            style={{ flex: '1 1 130px', minWidth: 0 }}
            value={phone}
            onChange={(e) => setPhone(sanitizePhoneNumber(e.target.value))}
            placeholder="Мобильный (+7...)"
          />
          <button className="btn btn-xs" onClick={() => void handlePaste()} title="Вставить номер из буфера">
            Вст.
          </button>
          <button className="btn btn-xs" onClick={() => setShowExtra((v) => !v)}>
            {showExtra ? 'Скрыть поля' : '+ Поля'}
          </button>
          {!editingId && (
            <button className="btn btn-xs" onClick={() => setTarget((t) => (t === 'sqlite' ? 'sim' : 'sqlite'))}>
              {target === 'sqlite' ? 'В SQLite' : 'На SIM'}
            </button>
          )}
          <button className="btn btn-xs btn-primary" onClick={handleSubmit}>
            {editingId ? 'Сохранить' : '+ Добавить'}
          </button>
          {editingId && (
            <button className="btn btn-xs" onClick={resetForm}>Отмена</button>
          )}
        </div>
        {showExtra && (
          <div className="argus-grid grid-4" style={{ gap: 6 }}>
            <input
              className="input mono"
              value={workPhone}
              onChange={(e) => setWorkPhone(sanitizePhoneNumber(e.target.value))}
              placeholder="Рабочий"
            />
            <input
              className="input mono"
              value={homePhone}
              onChange={(e) => setHomePhone(sanitizePhoneNumber(e.target.value))}
              placeholder="Домашний"
            />
            <input
              className="input"
              value={email}
              onChange={(e) => setEmail(e.target.value)}
              placeholder="E-mail"
            />
            <input
              className="input"
              value={notes}
              onChange={(e) => setNotes(e.target.value)}
              placeholder="Примечания"
            />
          </div>
        )}
        <input
          className="input"
          value={search}
          onChange={(e) => setSearch(e.target.value)}
          placeholder="Поиск контактов по имени, номеру, e-mail или примечанию..."
        />
      </div>

      <div className="table-wrap" style={{ maxHeight: 420, overflowY: 'auto' }}>
        <table className="data-table resp-table">
          <thead>
            <tr>
              <th style={{ width: 92 }}>Источник</th>
              <th>Имя контакта</th>
              <th>Мобильный</th>
              <th>Рабочий / Домашний</th>
              <th>E-mail / Примечание</th>
              <th className="act">Действия</th>
            </tr>
          </thead>
          <tbody>
            {filtered.length ? (
              filtered.map((c) => (
                <tr key={c.id}>
                  <td className="resp-check-cell">
                    <span className={`pill ${c.source === 'SIM' ? 'pill-cyan' : 'pill-emerald'} mono`}>
                      {c.slot}
                    </span>
                  </td>
                  <td className="resp-title-cell" style={{ fontWeight: 600 }}>{c.name}</td>
                  <td data-label="Мобильный" className="mono" style={{ color: 'var(--text-secondary)' }}>{c.phone}</td>
                  <td data-label="Раб. / Дом." className="mono card-sub" style={{ fontSize: 11 }}>
                    {[c.workPhone, c.homePhone].filter(Boolean).join(' · ') || '—'}
                  </td>
                  <td data-label="E-mail / Прим." className="card-sub" style={{ fontSize: 11, maxWidth: 200, overflowWrap: 'anywhere' }}>
                    {[c.email, c.notes].filter(Boolean).join(' · ') || '—'}
                  </td>
                  <td className="act" style={{ whiteSpace: 'normal' }}>
                    <div className="row-actions-inline">
                      <button
                        className="btn btn-xs"
                        onClick={() => {
                          setEditingId(c.id);
                          setName(c.name);
                          setPhone(c.phone);
                          setWorkPhone(c.workPhone ?? '');
                          setHomePhone(c.homePhone ?? '');
                          setEmail(c.email ?? '');
                          setNotes(c.notes ?? '');
                          setShowExtra(true);
                        }}
                      >
                        Ред.
                      </button>
                      <button className="btn btn-xs" onClick={() => onCall(c.phone)}>Вызов</button>
                      <button className="btn btn-xs" onClick={() => onSms(c.phone)}>SMS</button>
                      <button className="btn btn-xs btn-danger" onClick={() => onDelete(c.id)}>
                        Удалить
                      </button>
                    </div>
                  </td>
                </tr>
              ))
            ) : (
              <tr>
                <td colSpan={6} className="table-empty-cell">
                  Контакты не найдены
                </td>
              </tr>
            )}
          </tbody>
        </table>
      </div>
    </div>
  );
}
