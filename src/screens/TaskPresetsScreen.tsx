import { useMemo, useRef, useState } from 'react';
import type {
  TaskPresetColumn,
  TaskPresetKind,
  TaskPresetProfile,
  TaskPresetRow,
  TaskPresetsStore,
  WavFileDto,
} from '../types/models';

interface TaskPresetsScreenProps {
  store: TaskPresetsStore;
  activePort: string;
  wavFiles?: WavFileDto[];
  onSaveStore: (next: TaskPresetsStore) => void;
  onExecuteRow: (kind: TaskPresetKind, row: TaskPresetRow) => Promise<string>;
  onNotify: (msg: string, variant?: 'cyan' | 'emerald' | 'amber' | 'rose') => void;
}

const KIND_LABELS: Record<TaskPresetKind, string> = {
  calls: 'Звонки',
  ussd: 'USSD',
  sms: 'SMS',
  contacts: 'Контакты',
};

const FIELD_META: Record<
  TaskPresetKind,
  { targetLabel: string; targetPh: string; aLabel: string; aPh: string; bLabel: string; bPh: string }
> = {
  calls: {
    targetLabel: 'Номер телефона',
    targetPh: '0890',
    aLabel: 'Длит. (с, ≤1800)',
    aPh: '90',
    bLabel: 'DTMF / WAV / VAD',
    bPh: '12:mob.wav,28:da.wav или vad:da.wav',
  },
  ussd: {
    targetLabel: 'USSD-код',
    targetPh: '*100#',
    aLabel: 'DCS',
    aPh: 'DCS 15',
    bLabel: 'Название',
    bPh: 'Проверка баланса',
  },
  sms: {
    targetLabel: 'Получатель',
    targetPh: '+79001234567',
    aLabel: 'Текст SMS',
    aPh: 'Тестовое сообщение',
    bLabel: 'Кодировка',
    bPh: 'UCS-2',
  },
  contacts: {
    targetLabel: 'Имя контакта',
    targetPh: 'Иван МТС',
    aLabel: 'Номер',
    aPh: '+79001234567',
    bLabel: 'Хранилище',
    bPh: 'SIM',
  },
};

function defaultColumnsFor(kind: TaskPresetKind): TaskPresetColumn[] {
  const f = FIELD_META[kind];
  return [
    { key: 'target', title: f.targetLabel, visible: true },
    { key: 'paramA', title: f.aLabel, visible: true },
    { key: 'paramB', title: f.bLabel, visible: true },
    { key: 'delaySec', title: 'Пауза (с)', visible: true },
    { key: 'note', title: 'Примечание', visible: true },
    { key: 'status', title: 'Статус', visible: true },
    { key: 'lastResult', title: 'Результат', visible: true },
  ];
}

export function createDefaultTaskPresetsStore(): TaskPresetsStore {
  return {
    activePresetId: 'preset_calls',
    profiles: [
      {
        id: 'preset_calls',
        name: 'Звонки',
        kind: 'calls',
        builtin: true,
        columns: defaultColumnsFor('calls'),
        rows: [
          {
            id: 'row_c1',
            checked: true,
            target: '+78002500890',
            paramA: '15',
            paramB: '1',
            delaySec: 3,
            note: 'Контакт-центр МТС',
            status: 'idle',
            lastResult: '',
          },
          {
            id: 'row_c2',
            checked: false,
            target: '0890',
            paramA: '10',
            paramB: '',
            delaySec: 2,
            note: 'Автоинформатор',
            status: 'idle',
            lastResult: '',
          },
        ],
      },
      {
        id: 'preset_ussd',
        name: 'USSD',
        kind: 'ussd',
        builtin: true,
        columns: defaultColumnsFor('ussd'),
        rows: [
          {
            id: 'row_u1',
            checked: true,
            target: '*100#',
            paramA: 'DCS 15',
            paramB: 'Баланс',
            delaySec: 2,
            note: 'Основной счёт',
            status: 'idle',
            lastResult: '',
          },
          {
            id: 'row_u2',
            checked: true,
            target: '*111*0887#',
            paramA: 'DCS 15',
            paramB: 'Мой номер',
            delaySec: 2,
            note: 'Определение номера МТС',
            status: 'idle',
            lastResult: '',
          },
          {
            id: 'row_u3',
            checked: false,
            target: '*102#',
            paramA: 'DCS 15',
            paramB: 'Пакеты',
            delaySec: 2,
            note: 'Остатки минут и ГБ',
            status: 'idle',
            lastResult: '',
          },
        ],
      },
      {
        id: 'preset_sms',
        name: 'SMS',
        kind: 'sms',
        builtin: true,
        columns: defaultColumnsFor('sms'),
        rows: [
          {
            id: 'row_s1',
            checked: true,
            target: '+79000000000',
            paramA: 'Проверка доставки SMS с модема Huawei E173',
            paramB: 'UCS-2',
            delaySec: 3,
            note: 'Тест +CDS',
            status: 'idle',
            lastResult: '',
          },
        ],
      },
      {
        id: 'preset_contacts',
        name: 'Контакты',
        kind: 'contacts',
        builtin: true,
        columns: defaultColumnsFor('contacts'),
        rows: [
          {
            id: 'row_k1',
            checked: true,
            target: 'Оператор МТС',
            paramA: '0890',
            paramB: 'SIM',
            delaySec: 1,
            note: 'Запись на SIM-карту',
            status: 'idle',
            lastResult: '',
          },
          {
            id: 'row_k2',
            checked: false,
            target: 'Резервный контакт',
            paramA: '+79001234567',
            paramB: 'SQLite',
            delaySec: 1,
            note: 'Локальная база SQLite',
            status: 'idle',
            lastResult: '',
          },
        ],
      },
    ],
  };
}

export function normalizeTaskPresetsStore(raw: unknown): TaskPresetsStore {
  const def = createDefaultTaskPresetsStore();
  if (!raw || typeof raw !== 'object') return def;
  const r = raw as Partial<TaskPresetsStore>;
  if (!Array.isArray(r.profiles) || r.profiles.length === 0) return def;
  const profiles = r.profiles.map((p) => ({
    ...p,
    columns: Array.isArray(p.columns) && p.columns.length > 0 ? p.columns : defaultColumnsFor(p.kind),
    rows: Array.isArray(p.rows) ? p.rows : [],
  }));
  const activePresetId =
    typeof r.activePresetId === 'string' && profiles.some((p) => p.id === r.activePresetId)
      ? r.activePresetId
      : profiles[0].id;
  return { activePresetId, profiles };
}

export function TaskPresetsScreen({
  store,
  activePort,
  wavFiles = [],
  onSaveStore,
  onExecuteRow,
  onNotify,
}: TaskPresetsScreenProps) {
  const [filter, setFilter] = useState('');
  const [showCols, setShowCols] = useState(false);
  const [newPresetName, setNewPresetName] = useState('');
  const [newPresetKind, setNewPresetKind] = useState<TaskPresetKind>('ussd');
  const [runningBatch, setRunningBatch] = useState(false);
  const stopRef = useRef(false);

  const activeProfile = useMemo<TaskPresetProfile>(
    () => store.profiles.find((p) => p.id === store.activePresetId) ?? store.profiles[0],
    [store],
  );

  const meta = FIELD_META[activeProfile.kind];
  const [draftTarget, setDraftTarget] = useState('');
  const [draftA, setDraftA] = useState('');
  const [draftB, setDraftB] = useState('');
  const [draftDelay, setDraftDelay] = useState(2);
  const [draftNote, setDraftNote] = useState('');
  const csvFileRef = useRef<HTMLInputElement | null>(null);

  const updateProfile = (updater: (p: TaskPresetProfile) => TaskPresetProfile) => {
    const next: TaskPresetsStore = {
      ...store,
      profiles: store.profiles.map((p) => (p.id === activeProfile.id ? updater(p) : p)),
    };
    onSaveStore(next);
  };

  const filteredRows = useMemo(() => {
    const q = filter.trim().toLowerCase();
    if (!q) return activeProfile.rows;
    return activeProfile.rows.filter(
      (r) =>
        r.target.toLowerCase().includes(q) ||
        r.paramA.toLowerCase().includes(q) ||
        r.paramB.toLowerCase().includes(q) ||
        r.note.toLowerCase().includes(q) ||
        (r.lastResult ?? '').toLowerCase().includes(q),
    );
  }, [activeProfile.rows, filter]);

  const selectedCount = activeProfile.rows.filter((r) => r.checked).length;

  const handleAddRow = () => {
    const t = draftTarget.trim();
    if (!t) {
      onNotify(`Заполните поле «${meta.targetLabel}»`, 'amber');
      return;
    }
    const row: TaskPresetRow = {
      id: `tr_${Date.now()}_${Math.random().toString(36).slice(2, 6)}`,
      checked: true,
      target: t,
      paramA: draftA.trim() || (activeProfile.kind === 'ussd' ? 'DCS 15' : activeProfile.kind === 'calls' ? '15' : ''),
      paramB: draftB.trim() || (activeProfile.kind === 'contacts' ? 'SIM' : activeProfile.kind === 'sms' ? 'UCS-2' : ''),
      delaySec: Math.max(0, Number(draftDelay) || 0),
      note: draftNote.trim(),
      status: 'idle',
      lastResult: '',
    };
    updateProfile((p) => ({ ...p, rows: [...p.rows, row] }));
    setDraftTarget('');
    setDraftA('');
    setDraftB('');
    setDraftNote('');
    onNotify('Строка добавлена в пресет', 'emerald');
  };

  const updateRowField = (rowId: string, patch: Partial<TaskPresetRow>) => {
    updateProfile((p) => ({
      ...p,
      rows: p.rows.map((r) => (r.id === rowId ? { ...r, ...patch } : r)),
    }));
  };

  const runRows = async (rowsToRun: TaskPresetRow[]) => {
    if (!rowsToRun.length) {
      onNotify('Отметьте хотя бы одну строку для выполнения', 'amber');
      return;
    }
    stopRef.current = false;
    setRunningBatch(true);
    let okCount = 0;
    let errCount = 0;
    try {
      for (let i = 0; i < rowsToRun.length; i++) {
        if (stopRef.current) break;
        const row = rowsToRun[i];
        updateRowField(row.id, { status: 'running', lastResult: 'Выполняется...' });
        try {
          const reply = await onExecuteRow(activeProfile.kind, row);
          okCount += 1;
          updateRowField(row.id, { status: 'ok', lastResult: reply });
        } catch (err) {
          errCount += 1;
          const msg = err instanceof Error ? err.message : String(err);
          updateRowField(row.id, { status: 'error', lastResult: msg });
        }
        if (i + 1 < rowsToRun.length && row.delaySec > 0 && !stopRef.current) {
          await new Promise((res) => window.setTimeout(res, Math.min(row.delaySec, 30) * 1000));
        }
      }
      onNotify(
        `Пресет «${activeProfile.name}»: выполнено ${okCount}, ошибок ${errCount}`,
        errCount > 0 ? 'amber' : 'emerald',
      );
    } finally {
      setRunningBatch(false);
    }
  };

  const exportCsv = () => {
    const visibleCols = activeProfile.columns.filter((c) => c.visible);
    const header = visibleCols.map((c) => `"${c.title.replace(/"/g, '""')}"`).join(';');
    const lines = filteredRows.map((r) =>
      visibleCols
        .map((c) => {
          const val = String((r as unknown as Record<string, unknown>)[c.key] ?? '');
          return `"${val.replace(/"/g, '""')}"`;
        })
        .join(';'),
    );
    const csv = '\uFEFF' + [header, ...lines].join('\n');
    const blob = new Blob([csv], { type: 'text/csv;charset=utf-8' });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = `preset_${activeProfile.kind}_${activeProfile.id}.csv`;
    a.click();
    URL.revokeObjectURL(url);
    onNotify('Экспорт CSV выполнен', 'emerald');
  };

  const parseCsvLine = (line: string): string[] => {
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
  };

  const importCsv = async (file: File) => {
    try {
      const raw = await file.text();
      const text = raw.replace(/^\uFEFF/, '');
      const lines = text.split(/\r?\n/).map((l) => l.trim()).filter(Boolean);
      const imported: TaskPresetRow[] = [];
      for (let i = 0; i < lines.length; i += 1) {
        const cols = parseCsvLine(lines[i]);
        if (i === 0) {
          const head = (cols[0] ?? '').toLowerCase();
          if (
            head.includes('номер') ||
            head.includes('ussd') ||
            head.includes('получ') ||
            head.includes('имя') ||
            head === 'target'
          ) {
            continue;
          }
        }
        const target = (cols[0] ?? '').trim();
        if (!target) continue;
        const parsedDelay = cols[3] !== undefined && cols[3].trim() !== '' ? Number(cols[3]) : NaN;
        imported.push({
          id: `tr_${Date.now()}_${i}_${Math.random().toString(36).slice(2, 6)}`,
          checked: true,
          target,
          paramA: (cols[1] ?? '').trim(),
          paramB: (cols[2] ?? '').trim(),
          delaySec: Number.isFinite(parsedDelay) ? Math.max(0, parsedDelay) : 2,
          note: (cols[4] ?? '').trim(),
          status: 'idle',
          lastResult: '',
        });
      }
      if (!imported.length) {
        onNotify('В CSV не найдено подходящих строк для импорта', 'amber');
        return;
      }
      updateProfile((p) => ({ ...p, rows: [...p.rows, ...imported] }));
      onNotify(`Импортировано строк из CSV: ${imported.length}`, 'emerald');
    } catch (err) {
      onNotify(err instanceof Error ? err.message : 'Ошибка импорта CSV', 'rose');
    }
  };

  const resetStatuses = () => {
    updateProfile((p) => ({
      ...p,
      rows: p.rows.map((r) => ({ ...r, status: 'idle', lastResult: '' })),
    }));
    onNotify('Статусы строк сброшены');
  };

  const visibleCols = activeProfile.columns.filter((c) => c.visible);

  return (
    <>
      <div className="card">
        <div className="card-hdr">
          <div className="row wrap">
            <span className="card-title">Таблица пресетов задач</span>
            <div className="seg-group seg-wrap">
              {store.profiles.map((p) => (
                <button
                  key={p.id}
                  className={`seg-btn ${p.id === activeProfile.id ? 'active' : ''}`}
                  onClick={() => {
                    onSaveStore({ ...store, activePresetId: p.id });
                    setDraftTarget('');
                    setDraftA('');
                    setDraftB('');
                    setDraftNote('');
                  }}
                >
                  {p.name} <span className="mono" style={{ opacity: 0.7 }}>({p.rows.length})</span>
                </button>
              ))}
            </div>
          </div>
          <div className="row wrap">
            <span className="mono card-sub">Порт: {activePort || '—'}</span>
            {runningBatch ? (
              <button
                className="btn btn-xs btn-solid-danger"
                onClick={() => {
                  stopRef.current = true;
                }}
              >
                ■ Стоп
              </button>
            ) : (
              <button
                className="btn btn-xs btn-primary"
                onClick={() => void runRows(activeProfile.rows.filter((r) => r.checked))}
              >
                ▶ Выполнить выбранные ({selectedCount})
              </button>
            )}
            <button
              className={`btn btn-xs ${showCols ? 'btn-active' : ''}`}
              onClick={() => setShowCols((v) => !v)}
            >
              ⚙ Колонки
            </button>
            <button className="btn btn-xs" onClick={resetStatuses} title="Сбросить статусы выполнения">
              Сброс статусов
            </button>
            <button className="btn btn-xs" onClick={() => csvFileRef.current?.click()}>
              Импорт CSV
            </button>
            <input
              ref={csvFileRef}
              type="file"
              accept=".csv,text/csv"
              style={{ display: 'none' }}
              onChange={(e) => {
                const f = e.target.files?.[0];
                if (f) void importCsv(f);
                e.target.value = '';
              }}
            />
            <button className="btn btn-xs" onClick={exportCsv}>
              Экспорт CSV
            </button>
          </div>
        </div>

        <div className="card-body" style={{ padding: '8px 12px', borderBottom: '1px solid var(--border-hairline)' }}>
          <div className="row wrap" style={{ justifyContent: 'space-between', gap: 8 }}>
            <div className="row wrap" style={{ flex: '1 1 280px', minWidth: 0 }}>
              <input
                className="input"
                style={{ flex: '1 1 130px', minWidth: 0, padding: '3px 7px' }}
                value={newPresetName}
                onChange={(e) => setNewPresetName(e.target.value)}
                placeholder="Новый пресет..."
              />
              <select
                className="select"
                style={{ flex: '0 1 140px', minWidth: 0, padding: '3px 7px' }}
                value={newPresetKind}
                onChange={(e) => setNewPresetKind(e.target.value as TaskPresetKind)}
              >
                <option value="calls">Тип: Звонки</option>
                <option value="ussd">Тип: USSD</option>
                <option value="sms">Тип: SMS</option>
                <option value="contacts">Тип: Контакты</option>
              </select>
              <button
                className="btn btn-xs"
                onClick={() => {
                  const name = newPresetName.trim();
                  if (!name) return onNotify('Введите название нового пресета', 'amber');
                  const id = `preset_${Date.now()}`;
                  const created: TaskPresetProfile = {
                    id,
                    name,
                    kind: newPresetKind,
                    builtin: false,
                    columns: defaultColumnsFor(newPresetKind),
                    rows: [],
                  };
                  onSaveStore({
                    activePresetId: id,
                    profiles: [...store.profiles, created],
                  });
                  setNewPresetName('');
                  onNotify(`Создан пресет «${name}» (${KIND_LABELS[newPresetKind]})`, 'emerald');
                }}
              >
                + Создать пресет
              </button>
              {!activeProfile.builtin && (
                <button
                  className="btn btn-xs btn-danger"
                  onClick={() => {
                    const rest = store.profiles.filter((p) => p.id !== activeProfile.id);
                    onSaveStore({ activePresetId: rest[0]?.id ?? 'preset_calls', profiles: rest });
                    onNotify(`Пресет «${activeProfile.name}» удалён`);
                  }}
                >
                  Удалить пресет
                </button>
              )}
            </div>

            <div className="row wrap" style={{ flex: '1 1 180px', minWidth: 0 }}>
              <input
                className="input"
                style={{ width: '100%', padding: '3px 8px' }}
                value={filter}
                onChange={(e) => setFilter(e.target.value)}
                placeholder="Поиск в таблице..."
              />
            </div>
          </div>

          {showCols && (
            <div className="row wrap" style={{ marginTop: 8, paddingTop: 8, borderTop: '1px solid var(--border-hairline)', gap: 12 }}>
              <span className="card-sub">Колонки ({KIND_LABELS[activeProfile.kind]}):</span>
              {activeProfile.columns.map((col) => (
                <label key={col.key} className="row" style={{ cursor: 'pointer' }}>
                  <input
                    type="checkbox"
                    checked={col.visible}
                    onChange={() =>
                      updateProfile((p) => ({
                        ...p,
                        columns: p.columns.map((c) => (c.key === col.key ? { ...c, visible: !c.visible } : c)),
                      }))
                    }
                    style={{ accentColor: 'var(--cyan)' }}
                  />
                  <span>{col.title}</span>
                </label>
              ))}
            </div>
          )}
        </div>

        <div className="card-body" style={{ padding: '8px 12px', borderBottom: '1px solid var(--border-hairline)' }}>
          <div className="row wrap" style={{ gap: 6 }}>
            <input
              className="input"
              style={{ flex: '1 1 140px', minWidth: 0 }}
              value={draftTarget}
              onChange={(e) => setDraftTarget(e.target.value)}
              placeholder={`${meta.targetLabel} (${meta.targetPh})`}
            />
            <input
              className="input"
              style={{ flex: '1 1 120px', minWidth: 0 }}
              value={draftA}
              onChange={(e) => setDraftA(e.target.value)}
              placeholder={`${meta.aLabel} (${meta.aPh})`}
            />
            <input
              className="input"
              style={{ flex: '1 1 110px', minWidth: 0 }}
              value={draftB}
              onChange={(e) => setDraftB(e.target.value)}
              placeholder={`${meta.bLabel} (${meta.bPh})`}
            />
            <input
              className="input mono"
              type="number"
              min={0}
              max={60}
              style={{ width: 68 }}
              value={draftDelay}
              onChange={(e) => setDraftDelay(Number(e.target.value))}
              title="Пауза перед следующей задачей (сек)"
            />
            <input
              className="input"
              style={{ flex: '1 1 120px', minWidth: 0 }}
              value={draftNote}
              onChange={(e) => setDraftNote(e.target.value)}
              placeholder="Примечание..."
            />
            <button className="btn btn-xs btn-primary" onClick={handleAddRow}>
              + Добавить строку
            </button>
          </div>
          {activeProfile.kind === 'calls' && (
            <div className="row wrap" style={{ gap: 6, marginTop: 8, fontSize: 11 }}>
              <span className="card-sub">Шаблоны 0890:</span>
              <button
                type="button"
                className="btn btn-xs"
                onClick={() => {
                  setDraftTarget('0890');
                  setDraftA('90');
                  setDraftB('vad:da.wav');
                  setDraftNote('0890: 1 шаг (VAD)');
                }}
              >
                1 шаг (по тишине)
              </button>
              <button
                type="button"
                className="btn btn-xs"
                onClick={() => {
                  setDraftTarget('0890');
                  setDraftA('120');
                  setDraftB('vad:mob.wav,vad:da.wav');
                  setDraftNote('0890: 2 шага (VAD)');
                }}
              >
                2 шага (по тишине)
              </button>
              <button
                type="button"
                className="btn btn-xs"
                onClick={() => {
                  setDraftTarget('0890');
                  setDraftA('120');
                  setDraftB('vad:da.wav || sms:35 | vad:mob.wav,vad:da.wav');
                  setDraftNote('0890: ветка 1 → SMS → ветка 2');
                }}
              >
                Авто (1 → SMS → 2)
              </button>
              {wavFiles.length > 0 && (
                <>
                  <span className="card-sub">WAV:</span>
                  {wavFiles.slice(0, 8).map((wf) => (
                    <button
                      key={wf.name}
                      type="button"
                      className="btn btn-xs mono"
                      title={`Добавить vad:${wf.name}`}
                      onClick={() => {
                        const tok = `vad:${wf.name}`;
                        setDraftB((prev) => (prev.trim() ? `${prev.trim()},${tok}` : tok));
                      }}
                    >
                      +{wf.name}
                    </button>
                  ))}
                </>
              )}
              <span className="card-sub" style={{ flexBasis: '100%' }}>
                До 1800 с (30 мин) с контролем отбоя. Тайминги: <span className="mono">12:mob.wav,28:da.wav</span> · после тишины бота: <span className="mono">vad:da.wav</span> · автоповтор без SMS: <span className="mono">|| sms:35 | ...</span>
              </span>
            </div>
          )}
        </div>

        <div className="table-wrap" style={{ maxHeight: 420, overflowY: 'auto' }}>
          <table className="data-table resp-table" style={{ fontSize: 12 }}>
            <thead>
              <tr>
                <th style={{ width: 32, textAlign: 'center' }}>
                  <input
                    type="checkbox"
                    checked={filteredRows.length > 0 && filteredRows.every((r) => r.checked)}
                    onChange={(e) => {
                      const check = e.target.checked;
                      updateProfile((p) => ({
                        ...p,
                        rows: p.rows.map((r) => ({ ...r, checked: check })),
                      }));
                    }}
                    style={{ accentColor: 'var(--cyan)' }}
                  />
                </th>
                <th style={{ width: 40 }} className="mono">#</th>
                {visibleCols.map((c) => (
                  <th key={c.key}>{c.title}</th>
                ))}
                <th style={{ width: 78, textAlign: 'right' }}>Действия</th>
              </tr>
            </thead>
            <tbody>
              {filteredRows.length ? (
                filteredRows.map((row, idx) => (
                  <tr key={row.id}>
                    <td className="resp-check-cell" style={{ textAlign: 'center' }}>
                      <input
                        type="checkbox"
                        checked={row.checked}
                        onChange={() => updateRowField(row.id, { checked: !row.checked })}
                        style={{ accentColor: 'var(--cyan)' }}
                      />
                    </td>
                    <td className="mono card-sub resp-check-cell">#{idx + 1}</td>
                    {visibleCols.map((c) => {
                      if (c.key === 'status') {
                        const st = row.status ?? 'idle';
                        const cls =
                          st === 'ok'
                            ? 'pill-emerald'
                            : st === 'error'
                              ? 'pill-rose'
                              : st === 'running'
                                ? 'pill-cyan'
                                : 'pill-amber';
                        const lbl =
                          st === 'ok'
                            ? 'Готово'
                            : st === 'error'
                              ? 'Ошибка'
                              : st === 'running'
                                ? 'В работе'
                                : 'Ожидание';
                        return (
                          <td key={c.key} className="resp-title-cell">
                            <span className={`pill mono ${cls}`}>{lbl}</span>
                          </td>
                        );
                      }
                      if (c.key === 'lastResult') {
                        return (
                          <td key={c.key} data-label={c.title} className="mono card-sub resp-stack" style={{ overflowWrap: 'anywhere', fontSize: 11 }}>
                            {row.lastResult || '—'}
                          </td>
                        );
                      }
                      if (c.key === 'delaySec') {
                        return (
                          <td key={c.key} data-label={c.title} style={{ width: 72 }}>
                            <input
                              className="input mono"
                              type="number"
                              min={0}
                              max={60}
                              style={{ width: 64, padding: '2px 5px', fontSize: 11.5 }}
                              value={row.delaySec}
                              onChange={(e) => updateRowField(row.id, { delaySec: Number(e.target.value) || 0 })}
                            />
                          </td>
                        );
                      }
                      const fieldKey = c.key as 'target' | 'paramA' | 'paramB' | 'note';
                      return (
                        <td key={c.key} data-label={c.title} className="resp-stack">
                          <input
                            className="input"
                            style={{ width: '100%', padding: '2px 6px', fontSize: 11.8 }}
                            value={row[fieldKey] ?? ''}
                            onChange={(e) => updateRowField(row.id, { [fieldKey]: e.target.value })}
                          />
                        </td>
                      );
                    })}
                    <td className="act" style={{ textAlign: 'right', whiteSpace: 'nowrap' }}>
                      <div className="row-actions-inline">
                        <button
                          className="btn btn-xs"
                          disabled={runningBatch}
                          onClick={() => void runRows([row])}
                          title="Выполнить только эту строку"
                        >
                          ▶
                        </button>
                        <button
                          className="btn btn-xs btn-solid-danger"
                          disabled={runningBatch}
                          onClick={() =>
                            updateProfile((p) => ({
                              ...p,
                              rows: p.rows.filter((x) => x.id !== row.id),
                            }))
                          }
                          title="Удалить строку"
                        >
                          ×
                        </button>
                      </div>
                    </td>
                  </tr>
                ))
              ) : (
                <tr>
                  <td colSpan={visibleCols.length + 3} className="table-empty-cell">
                    Нет строк в пресете — добавьте задачу выше
                  </td>
                </tr>
              )}
            </tbody>
          </table>
        </div>
      </div>
    </>
  );
}
