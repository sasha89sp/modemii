import { useMemo, useState } from 'react';
import type { UssdLogDto, UssdPresetDto } from '../types/models';

const OPERATOR_USSD_CATALOG: Array<{ title: string; code: string; checked: boolean }> = [
  { title: 'Баланс МТС / МегаФон', code: '*100#', checked: true },
  { title: 'Проверка номера (МТС)', code: '*111*0887#', checked: true },
  { title: 'Остатки пакетов', code: '*102#', checked: true },
  { title: 'МТС: Номер проверка (краткая)', code: '*887#', checked: false },
  { title: 'МТС: Лёгкий платёж', code: '*115#', checked: false },
  { title: 'МТС: Б Spotify', code: '*123#', checked: false },
  { title: 'МТС: Вам звонили (откл.)', code: '*111*38#', checked: false },
  { title: 'МТС: Тариф', code: '*111*59#', checked: false },
  { title: 'МТС: Обещанный платёж', code: '*111*123#', checked: false },
  { title: 'МТС: Запрет контента (откл.)', code: '*985#', checked: false },
  { title: 'МТС: Запрет контента (подкл.)', code: '*984#', checked: false },
  { title: 'МТС: Гудок (откл.)', code: '*111*29#', checked: false },
  { title: 'МТС: Супер МТС', code: '*111*8888*1#', checked: false },
  { title: 'МТС: Посекундный', code: '*111*881#', checked: false },
  { title: 'МТС: На полном доверии', code: '*111*32#', checked: false },
  { title: 'МТС: Интернет-помощник', code: '*111*23#', checked: false },
  { title: 'МТС: Добровольная блокировка', code: '*111*157#', checked: false },
  { title: 'МТС: Антивирус (2р)', code: '*111*1118*1#', checked: false },
  { title: 'МТС: Везде как дома (5,2+5,2)', code: '*111*528#', checked: false },
  { title: 'МТС: Все сети (4,2+4,2)', code: '*345#', checked: false },
  { title: 'МТС: АнтиАОН (17р)', code: '*111*46#', checked: false },
  { title: 'МТС: Твоя страна', code: '*111*182*1#', checked: false },
  { title: 'МТС: Ред Энерджи', code: '*111*727*1#', checked: false },
  { title: 'МТС: Music (169р)', code: '*111*959#', checked: false },
  { title: 'МТС: Всё супер (откл.)', code: '*111*249#', checked: false },
  { title: 'МТС: Премиум', code: '*111*3751#', checked: false },
  { title: 'МТС: Ультра', code: '*777#', checked: false },
  { title: 'МегаФон: Переходи на ноль', code: '*926*9*9*2*1*1*1#', checked: false },
  { title: 'МегаФон: Переходи на ноль 2', code: '*105*3*2*9*9*2*1*1*1#', checked: false },
  { title: 'МегаФон: Переходи на ноль (кор.)', code: '*105*0048#', checked: false },
  { title: 'МегаФон: Пароль', code: '*105*00#', checked: false },
  { title: 'МегаФон: Проверка номера', code: '*205#', checked: false },
];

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
  onAddPreset: (title: string, code: string, checked?: boolean) => void | Promise<void>;
  onDeletePreset: (id: string) => void;
  onRunBatch: (pauseSec: number, repeats: number) => void;
  busy?: boolean;
  onNotify?: (msg: string, variant?: 'cyan' | 'emerald' | 'amber' | 'rose') => void;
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
  busy = false,
  onNotify,
}: UssdScreenProps) {
  const [input, setInput] = useState('*100#');
  const [title, setTitle] = useState('');
  const [code, setCode] = useState('');
  const [pauseSec, setPauseSec] = useState(3);
  const [repeats, setRepeats] = useState(1);
  const [opFilter, setOpFilter] = useState<'all' | 'common' | 'mts' | 'megafon'>('all');
  const [loadingCatalog, setLoadingCatalog] = useState(false);

  const filteredPresets = useMemo(
    () =>
      presets.filter((p) => {
        const t = p.title.toLowerCase();
        if (opFilter === 'mts') return t.includes('мтс') && !t.includes('мегафон');
        if (opFilter === 'megafon') return t.includes('мегафон');
        if (opFilter === 'common') return !t.includes('мтс:') && !t.includes('мегафон:');
        return true;
      }),
    [presets, opFilter],
  );

  const handleLoadCatalog = async () => {
    if (loadingCatalog) return;
    setLoadingCatalog(true);
    let added = 0;
    try {
      const existing = new Set(presets.map((p) => p.code.trim()));
      for (const item of OPERATOR_USSD_CATALOG) {
        if (!existing.has(item.code)) {
          await onAddPreset(item.title, item.code, false);
          existing.add(item.code);
          added += 1;
        }
      }
      onNotify?.(
        added > 0
          ? `Добавлено из каталога: ${added} команд (со снятой галочкой)`
          : 'Все команды каталога уже добавлены',
        added > 0 ? 'emerald' : 'cyan',
      );
    } finally {
      setLoadingCatalog(false);
    }
  };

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
              onKeyDown={(e) => {
                if (e.key === 'Enter' && !busy) onSend(input);
              }}
              disabled={busy}
              placeholder="*100#"
            />
            <button className="btn btn-primary" disabled={busy} onClick={() => onSend(input)}>
              {busy ? 'Отправка...' : 'Отправить'}
            </button>
          </div>
        </div>

        <div className="table-wrap" style={{ maxHeight: 220, overflowY: 'auto' }}>
          <table className="data-table mono resp-table">
            <thead>
              <tr>
                <th style={{ width: 142 }}>Время</th>
                <th style={{ width: 120 }}>Команда</th>
                <th style={{ width: 76 }}>DCS</th>
                <th>Ответ сети</th>
              </tr>
            </thead>
            <tbody>
              {ussdLog.length ? (
                ussdLog.map((r, i) => (
                  <tr key={`${r.ts}-${i}`}>
                    <td data-label="Время" className="card-sub">{r.ts}</td>
                    <td data-label="Команда" style={{ color: 'var(--cyan-bright)' }}>{r.cmd}</td>
                    <td data-label="DCS" className="card-sub">{r.dcs}</td>
                    <td data-label="Ответ сети" className="resp-stack" style={{ color: 'var(--emerald-bright)' }}>{r.resp}</td>
                  </tr>
                ))
              ) : (
                <tr>
                  <td colSpan={4} className="table-empty-cell">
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
              style={{ flex: '1 1 150px', minWidth: 0 }}
              value={title}
              onChange={(e) => setTitle(e.target.value)}
              placeholder="Название"
            />
            <input
              className="input mono"
              style={{ flex: '1 1 110px', minWidth: 0 }}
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
            <button
              className="btn btn-xs"
              disabled={loadingCatalog}
              onClick={() => void handleLoadCatalog()}
              title="Добавить недостающие команды из каталога МТС и МегаФон (со снятой галочкой)"
            >
              {loadingCatalog ? 'Добавление...' : '+ Каталог МТС/МегаФон'}
            </button>
          </div>
          <div className="seg-group" style={{ width: 'min(340px, 100%)', marginTop: 8 }}>
            {([
              ['all', `Все (${presets.length})`],
              ['common', 'Общие'],
              ['mts', 'МТС'],
              ['megafon', 'МегаФон'],
            ] as const).map(([k, l]) => (
              <button key={k} className={`seg-btn ${opFilter === k ? 'active' : ''}`} onClick={() => setOpFilter(k)}>
                {l}
              </button>
            ))}
          </div>
        </div>

        <div className="table-wrap" style={{ maxHeight: 380, overflowY: 'auto' }}>
          <table className="data-table resp-table">
            <thead>
              <tr>
                <th style={{ width: 36 }}>✓</th>
                <th style={{ width: 170 }}>Код</th>
                <th>Название</th>
                <th style={{ width: 80 }}>DCS</th>
                <th style={{ width: 138 }}>Дата / время</th>
                <th className="act">Действия</th>
              </tr>
            </thead>
            <tbody>
              {filteredPresets.map((p) => (
                <tr key={p.id}>
                  <td className="resp-check-cell">
                    <input
                      type="checkbox"
                      checked={p.checked}
                      onChange={() => onTogglePreset(p.id)}
                      style={{ accentColor: 'var(--cyan)' }}
                    />
                  </td>
                  <td className="mono resp-title-cell" style={{ color: 'var(--cyan-bright)', fontWeight: 600 }}>{p.code}</td>
                  <td data-label="Название" className="resp-stack">{p.title}</td>
                  <td data-label="DCS" className="mono card-sub">{p.dcs}</td>
                  <td data-label="Дата / время" className="mono card-sub" style={{ fontSize: 11 }}>{p.lastRunAt || '—'}</td>
                  <td className="act">
                    <div className="row" style={{ justifyContent: 'flex-end' }}>
                      <button className="btn btn-xs btn-primary" disabled={busy} onClick={() => onSend(p.code)}>▶</button>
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
