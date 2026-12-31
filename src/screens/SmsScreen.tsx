import { useMemo, useState } from 'react';
import type { SmsCountersDto, SmsMessageDto } from '../types/models';
import { copyTextReliable } from '../utils/clipboard';
import { extractOtpCode } from '../utils/otp';
import { sanitizePhoneNumber } from '../utils/sanitize';

interface SmsScreenProps {
  messages: SmsMessageDto[];
  counters: SmsCountersDto;
  autoOffload: boolean;
  draftTo: string;
  draftText: string;
  onChangeDraftTo: (val: string) => void;
  onChangeDraftText: (val: string) => void;
  onToggleAutoOffload: () => void;
  onCheckSim: () => void;
  onSyncAll: () => void;
  onClearSim: () => void;
  onToggleSelect: (id: string) => void;
  onSelectAll: (folder: string) => void;
  onDeleteSelected: (folder: string) => void;
  onMarkRead: (id: string) => void;
  onMoveTrash: (id: string) => void;
  onSaveDraft: () => void;
  onCallSender: (phone: string) => void;
  onSendSms: () => void;
}

export function SmsScreen({
  messages,
  counters,
  autoOffload,
  draftTo,
  draftText,
  onChangeDraftTo,
  onChangeDraftText,
  onToggleAutoOffload,
  onCheckSim,
  onSyncAll,
  onClearSim,
  onToggleSelect,
  onSelectAll,
  onDeleteSelected,
  onMarkRead,
  onMoveTrash,
  onSaveDraft,
  onCallSender,
  onSendSms,
}: SmsScreenProps) {
  const [folder, setFolder] = useState<'inbox' | 'sent' | 'drafts' | 'trash'>('inbox');
  const [search, setSearch] = useState('');
  const [modemFilter, setModemFilter] = useState('all');
  const [dateFrom, setDateFrom] = useState('');
  const [dateTo, setDateTo] = useState('');
  const [copiedKey, setCopiedKey] = useState<string | null>(null);

  const handleCopy = (key: string, value: string) => {
    void copyTextReliable(value).then((ok) => {
      if (!ok) return;
      setCopiedKey(key);
      window.setTimeout(() => setCopiedKey((cur) => (cur === key ? null : cur)), 1800);
    });
  };

  const folderCounts = useMemo(() => {
    const counts = { inbox: 0, sent: 0, drafts: 0, trash: 0 };
    messages.forEach((m) => {
      if (m.folder === 'inbox') counts.inbox += 1;
      else if (m.folder === 'sent') counts.sent += 1;
      else if (m.folder === 'drafts') counts.drafts += 1;
      else if (m.folder === 'trash') counts.trash += 1;
    });
    return counts;
  }, [messages]);

  const sourcePorts = useMemo(() => {
    const set = new Set<string>();
    messages.forEach((m) => {
      if (m.sourcePort) set.add(m.sourcePort);
    });
    return Array.from(set);
  }, [messages]);

  const filtered = useMemo(
    () =>
      messages.filter((m) => {
        if (m.folder !== folder) return false;
        if (modemFilter !== 'all' && m.sourcePort !== modemFilter) return false;
        const msgDate = (m.date || '').slice(0, 10);
        if (dateFrom && msgDate && msgDate < dateFrom) return false;
        if (dateTo && msgDate && msgDate > dateTo) return false;
        const q = search.trim().toLowerCase();
        if (!q) return true;
        return m.sender.toLowerCase().includes(q) || m.text.toLowerCase().includes(q);
      }),
    [messages, folder, modemFilter, search, dateFrom, dateTo],
  );

  const exportSms = (fmt: 'csv' | 'txt') => {
    if (!filtered.length) return;
    let content = '';
    if (fmt === 'csv') {
      const esc = (v: string) => `"${(v ?? '').replace(/"/g, '""')}"`;
      const header = ['Дата', 'Папка', 'Отправитель', 'Модем', 'Порт', 'Текст'].map(esc).join(';');
      const rows = filtered.map((m) =>
        [m.date, m.folder, m.sender, m.cachedLabel, m.sourcePort, m.text.replace(/\r?\n/g, ' ')].map(esc).join(';'),
      );
      content = '\uFEFF' + [header, ...rows].join('\r\n');
    } else {
      content = filtered
        .map((m) => `[${m.date}] ${m.sender} (${m.cachedLabel} ${m.sourcePort})\r\n${m.text}\r\n`)
        .join('\r\n---\r\n');
    }
    const blob = new Blob([content], { type: fmt === 'csv' ? 'text/csv;charset=utf-8' : 'text/plain;charset=utf-8' });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = `sms_${folder}_${new Date().toISOString().slice(0, 10)}.${fmt}`;
    a.click();
    URL.revokeObjectURL(url);
  };

  const len = draftText.length;
  const parts = len === 0 ? 0 : len <= 70 ? 1 : Math.ceil(len / 67);
  const simPct = counters.simTotal > 0 ? Math.round((counters.simUsed / counters.simTotal) * 100) : 0;

  return (
    <>
      <div className="card">
        <div className="card-hdr">
          <div className="mono" style={{ color: simPct >= 80 ? 'var(--amber)' : 'var(--cyan-bright)', fontSize: 11.5 }}>
            На SIM: {counters.simUsed} из {counters.simTotal} · В модеме: {counters.modemUsed} из {counters.modemTotal} · В базе (SQLite): {counters.dbTotal}
          </div>
          <div className="row wrap">
            <button className="btn btn-xs" onClick={onCheckSim}>Проверить SIM</button>
            <button className="btn btn-xs" onClick={onSyncAll}>Синхр. SIM+Модем</button>
          </div>
        </div>
      </div>

      <div className="argus-grid grid-sms" style={{ alignItems: 'start' }}>
        <div className="card">
          <div className="card-hdr">
            <div className="seg-group" style={{ width: 'min(420px, 100%)' }}>
              {([
                ['inbox', `Входящие (${folderCounts.inbox})`],
                ['sent', `Отправленные (${folderCounts.sent})`],
                ['drafts', `Черновики (${folderCounts.drafts})`],
                ['trash', `Корзина (${folderCounts.trash})`],
              ] as const).map(([k, l]) => (
                <button key={k} className={`seg-btn ${folder === k ? 'active' : ''}`} onClick={() => setFolder(k)}>
                  {l}
                </button>
              ))}
            </div>
            <div className="row wrap">
              <button className="btn btn-xs" onClick={() => onSelectAll(folder)}>Выбрать все</button>
              <button className="btn btn-xs btn-solid-danger" onClick={() => onDeleteSelected(folder)}>
                Удалить выбранные
              </button>
            </div>
          </div>

          <div className="card-body" style={{ padding: '8px 10px', borderBottom: '1px solid var(--border-hairline)' }}>
            <div className="row wrap">
              <input
                className="input"
                style={{ flex: '1 1 180px', minWidth: 0 }}
                value={search}
                onChange={(e) => setSearch(e.target.value)}
                placeholder="Живой поиск по отправителю или тексту..."
              />
              <select
                className="select"
                style={{ flex: '1 1 120px', minWidth: 0 }}
                value={modemFilter}
                onChange={(e) => setModemFilter(e.target.value)}
              >
                <option value="all">Все модемы</option>
                {sourcePorts.map((p) => (
                  <option key={p} value={p}>{p}</option>
                ))}
              </select>
              <input
                type="date"
                className="input mono"
                value={dateFrom}
                onChange={(e) => setDateFrom(e.target.value)}
                title="Дата с"
                style={{ flex: '1 1 124px', minWidth: 0 }}
              />
              <input
                type="date"
                className="input mono"
                value={dateTo}
                onChange={(e) => setDateTo(e.target.value)}
                title="Дата по"
                style={{ flex: '1 1 124px', minWidth: 0 }}
              />
              <button className="btn btn-xs" disabled={!filtered.length} onClick={() => exportSms('csv')} title="Экспорт отфильтрованных SMS в CSV (Excel UTF-8)">
                CSV
              </button>
              <button className="btn btn-xs" disabled={!filtered.length} onClick={() => exportSms('txt')} title="Экспорт отфильтрованных SMS в TXT">
                TXT
              </button>
            </div>
          </div>

          <div className="table-wrap" style={{ maxHeight: 460, overflowY: 'auto' }}>
            <table className="data-table sms-table">
              <thead>
                <tr>
                  <th style={{ width: 34, textAlign: 'center' }}>✓</th>
                  <th style={{ width: 178 }}>Отправитель и порт</th>
                  <th>Текст сообщения</th>
                  <th className="act" style={{ width: 252 }}>Действия</th>
                </tr>
              </thead>
              <tbody>
                {filtered.length ? (
                  filtered.map((s) => {
                    const otp = extractOtpCode(s.text);
                    return (
                    <tr key={s.id}>
                      <td className="sms-check-cell" style={{ verticalAlign: 'top', textAlign: 'center', paddingTop: 9 }}>
                        <input
                          type="checkbox"
                          checked={s.selected}
                          onChange={() => onToggleSelect(s.id)}
                          style={{ accentColor: 'var(--cyan)' }}
                        />
                      </td>
                      <td style={{ verticalAlign: 'top' }}>
                        <div style={{ fontWeight: s.unread ? 600 : 500, overflowWrap: 'break-word' }}>
                          {s.unread && <span style={{ color: 'var(--cyan-bright)' }}>• </span>}
                          {s.sender}
                        </div>
                        <div className="row wrap mono" style={{ gap: 4, marginTop: 4, fontSize: 10.5 }}>
                          <span className="pill pill-cyan">{s.cachedLabel}</span>
                          {s.sourcePort && <span className="card-sub">{s.sourcePort}</span>}
                        </div>
                        <div className="card-sub mono" style={{ fontSize: 10.5, marginTop: 3 }}>
                          {s.date}
                        </div>
                      </td>
                      <td style={{ overflowWrap: 'anywhere', lineHeight: 1.48, verticalAlign: 'top' }}>
                        <div>{s.text}</div>
                        <div className="row wrap" style={{ gap: 5, marginTop: 5 }}>
                          {otp && (
                            <button
                              type="button"
                              className={`btn btn-xs ${copiedKey === `${s.id}:otp` ? 'btn-active' : 'btn-primary'}`}
                              onClick={() => handleCopy(`${s.id}:otp`, otp)}
                              title={`Быстро скопировать код подтверждения ${otp}`}
                            >
                              {copiedKey === `${s.id}:otp` ? `Скопировано: ${otp}` : `Копир. код: ${otp}`}
                            </button>
                          )}
                          <button
                            type="button"
                            className={`btn btn-xs ${copiedKey === `${s.id}:text` ? 'btn-active' : ''}`}
                            onClick={() => handleCopy(`${s.id}:text`, s.text)}
                            title="Скопировать весь текст SMS"
                          >
                            {copiedKey === `${s.id}:text` ? 'Скопировано' : 'Копир. текст'}
                          </button>
                        </div>
                      </td>
                      <td className="act" style={{ verticalAlign: 'top', whiteSpace: 'normal' }}>
                        <div className="row-actions-grid">
                          {s.folder === 'drafts' ? (
                            <button
                              className="btn btn-xs btn-primary"
                              style={{ gridColumn: '1 / -1' }}
                              onClick={() => {
                                onChangeDraftTo(s.sender === 'Без адресата' ? '' : s.sender);
                                onChangeDraftText(s.text);
                              }}
                            >
                              Редактировать черновик
                            </button>
                          ) : (
                            <>
                              <button
                                className="btn btn-xs"
                                onClick={() => onChangeDraftTo(sanitizePhoneNumber(s.sender.replace(/.*\((.*)\)/, '$1')))}
                              >
                                Ответить
                              </button>
                              <button
                                className="btn btn-xs"
                                onClick={() => onChangeDraftText(s.text)}
                                title="Переслать текст сообщения"
                              >
                                Переслать
                              </button>
                              <button
                                className="btn btn-xs"
                                onClick={() => onCallSender(sanitizePhoneNumber(s.sender.replace(/.*\((.*)\)/, '$1')))}
                                title="Позвонить отправителю"
                              >
                                Позвонить
                              </button>
                            </>
                          )}
                          {s.unread && (
                            <button
                              className="btn btn-xs"
                              style={s.folder === 'trash' ? { gridColumn: '1 / -1' } : undefined}
                              onClick={() => onMarkRead(s.id)}
                            >
                              Прочитано
                            </button>
                          )}
                          {s.folder !== 'trash' && s.folder !== 'drafts' && (
                            <button
                              className={`btn btn-xs ${s.unread ? 'btn-span-2' : ''}`}
                              style={!s.unread ? { gridColumn: '1 / -1' } : undefined}
                              onClick={() => onMoveTrash(s.id)}
                            >
                              В корзину
                            </button>
                          )}
                        </div>
                      </td>
                    </tr>
                  );
                  })
                ) : (
                  <tr>
                    <td colSpan={4} className="table-empty-cell">
                      Сообщений нет
                    </td>
                  </tr>
                )}
              </tbody>
            </table>
          </div>
        </div>

        <div className="col-stack">
          <div className="card">
            <div className="card-hdr">
              <span className="card-title">Отправить SMS (UCS-2 +CDS)</span>
              <span className="card-sub mono">{len} симв. · {parts} ч.</span>
            </div>
            <div className="card-body flush">
              <table className="prop-table kv-form">
                <tbody>
                  <tr>
                    <td className="p-label">Получатель</td>
                    <td className="p-ctrl">
                      <div className="ctrl-box">
                        <input
                          className="input mono"
                          value={draftTo}
                          onChange={(e) => onChangeDraftTo(e.target.value)}
                          placeholder="+7..."
                        />
                        <button
                          className="btn btn-xs"
                          onClick={async () => {
                            try {
                              const clip = await navigator.clipboard.readText();
                              const cleaned = sanitizePhoneNumber(clip);
                              if (cleaned) onChangeDraftTo(cleaned);
                            } catch {
                              // ignore clipboard permission errors
                            }
                          }}
                          title="Вставить номер из буфера обмена"
                        >
                          Вст.
                        </button>
                      </div>
                    </td>
                  </tr>
                  <tr>
                    <td className="p-label" style={{ verticalAlign: 'top', paddingTop: 10 }}>Текст SMS</td>
                    <td className="p-ctrl">
                      <textarea
                        rows={4}
                        className="textarea"
                        style={{ width: '100%' }}
                        value={draftText}
                        onChange={(e) => onChangeDraftText(e.target.value)}
                        placeholder=">70 симв. режется на UDH (67 симв./ч.)"
                      />
                    </td>
                  </tr>
                  <tr>
                    <td colSpan={2} style={{ padding: '8px 12px' }}>
                      <div className="btn-pair-grid">
                        <button className="btn" onClick={onSaveDraft} title="Сохранить в папку Черновики">
                          В черновики
                        </button>
                        <button className="btn btn-primary" onClick={onSendSms}>
                          Отправить SMS
                        </button>
                      </div>
                      {counters.lastOffloadSummary && (
                        <div className="card-sub mono" style={{ marginTop: 7, fontSize: 10.5, overflowWrap: 'anywhere' }}>
                          {counters.lastOffloadSummary}
                        </div>
                      )}
                    </td>
                  </tr>
                </tbody>
              </table>
            </div>
          </div>

          <div className="card">
            <div className="card-hdr">
              <span className="card-title">Память SIM и диагностика</span>
              <button className="btn btn-xs mono" onClick={onCheckSim}>CNMI/CPMS</button>
            </div>
            <div className="card-body flush">
              <table className="prop-table kv">
                <tbody>
                  <tr>
                    <td className="p-label">+CNMI</td>
                    <td className="p-ctrl mono">{counters.cnmi}</td>
                  </tr>
                  <tr>
                    <td className="p-label">+CPMS</td>
                    <td className="p-ctrl mono" style={{ fontSize: 10.5, overflowWrap: 'anywhere' }}>{counters.cpms}</td>
                  </tr>
                  <tr>
                    <td className="p-label">Отчёты +CDS</td>
                    <td className="p-ctrl mono" style={{ color: 'var(--cyan-bright)' }}>{counters.cdsStatus}</td>
                  </tr>
                  <tr>
                    <td className="p-label">+CMTI / tombstones</td>
                    <td className="p-ctrl mono">{counters.cmtiCount} · {counters.tombstonesCount}</td>
                  </tr>
                  <tr>
                    <td className="p-label">Автовыгрузка в SQLite</td>
                    <td className="p-ctrl">
                      <button
                        className={`switch ${autoOffload ? 'on' : ''}`}
                        onClick={onToggleAutoOffload}
                        aria-label="Автовыгрузка в SQLite"
                      />
                    </td>
                  </tr>
                  <tr>
                    <td colSpan={2} style={{ padding: '8px 12px' }}>
                      <div className="btn-pair-grid">
                        <button className="btn" onClick={onSyncAll}>Загрузить с SIM</button>
                        <button className="btn btn-solid-danger" onClick={onClearSim}>Очистить SIM</button>
                      </div>
                    </td>
                  </tr>
                </tbody>
              </table>
            </div>
          </div>
        </div>
      </div>
    </>
  );
}
