import { useRef, useState } from 'react';
import type { StepColumnPrefs } from '../utils/scenarioHelpers';

interface ScenarioStepToolbarProps {
  totalSteps: number;
  enabledSteps: number;
  search: string;
  onSearchChange: (val: string) => void;
  columns: StepColumnPrefs;
  onToggleColumn: (key: keyof StepColumnPrefs) => void;
  onToggleAllEnabled: (enabled: boolean) => void;
  onImportCsv: (text: string) => void;
  onExportCsv: () => void;
  onAddBalanceCallTemplate: () => void;
  onAddUnlockTemplate?: () => void;
}

const COL_LABELS: Array<{ key: keyof StepColumnPrefs; label: string }> = [
  { key: 'note', label: 'Заметка / название' },
  { key: 'param2', label: 'Параметр 2' },
  { key: 'param3', label: 'Параметр 3' },
  { key: 'result', label: 'Статус / результат' },
];

export function ScenarioStepToolbar({
  totalSteps,
  enabledSteps,
  search,
  onSearchChange,
  columns,
  onToggleColumn,
  onToggleAllEnabled,
  onImportCsv,
  onExportCsv,
  onAddBalanceCallTemplate,
  onAddUnlockTemplate,
}: ScenarioStepToolbarProps) {
  const [colsOpen, setColsOpen] = useState(false);
  const fileRef = useRef<HTMLInputElement | null>(null);

  return (
    <div
      className="card-body"
      style={{ borderBottom: '1px solid var(--border-card)', padding: '8px 12px', gap: 8 }}
    >
      <div className="row-between wrap" style={{ gap: 8 }}>
        <div className="row wrap" style={{ gap: 6, flex: '1 1 220px', minWidth: 0 }}>
          <input
            className="input"
            style={{ flex: '1 1 180px', minWidth: 0, maxWidth: 280 }}
            value={search}
            onChange={(e) => onSearchChange(e.target.value)}
            placeholder={`Поиск шагов (${enabledSteps}/${totalSteps} вкл.)...`}
          />
          <button
            type="button"
            className="btn btn-xs"
            onClick={() => onToggleAllEnabled(enabledSteps < totalSteps)}
            title="Включить или выключить все шаги"
          >
            {enabledSteps < totalSteps ? '✓ Все' : 'Снять все'}
          </button>
        </div>

        <div className="row wrap" style={{ gap: 6, position: 'relative' }}>
          <button
            type="button"
            className="btn btn-xs"
            title="Добавить цепочку: Баланс *100# (SMS до 20 с) → Пауза 2 с → Звонок 15 с → Пауза 3 с → Баланс *100# (SMS до 20 с)"
            onClick={onAddBalanceCallTemplate}
          >
            + Шаблон: Баланс → Звонок → Баланс
          </button>
          {onAddUnlockTemplate && (
            <button
              type="button"
              className="btn btn-xs"
              title="Добавить шаг 0890: ветка 1 (da.wav) → ожидание SMS 35 с → ветка 2 (mob.wav → da.wav)"
              onClick={onAddUnlockTemplate}
            >
              + Шаблон: 0890 Разблок
            </button>
          )}
          <button
            type="button"
            className={`btn btn-xs ${colsOpen ? 'btn-active' : ''}`}
            onClick={() => setColsOpen((v) => !v)}
          >
            Колонки
          </button>
          {colsOpen && (
            <div
              className="qb-popover"
              style={{ top: 'calc(100% + 4px)', right: 0, minWidth: 200 }}
            >
              <div className="row-between" style={{ marginBottom: 6 }}>
                <span style={{ fontWeight: 600, fontSize: 11.5 }}>Видимые колонки</span>
                <button type="button" className="btn btn-xs" onClick={() => setColsOpen(false)}>×</button>
              </div>
              <div style={{ display: 'flex', flexDirection: 'column', gap: 5 }}>
                {COL_LABELS.map((c) => (
                  <label key={c.key} className="row" style={{ cursor: 'pointer', fontSize: 11.5, gap: 6 }}>
                    <input
                      type="checkbox"
                      checked={columns[c.key]}
                      onChange={() => onToggleColumn(c.key)}
                      style={{ accentColor: 'var(--cyan)' }}
                    />
                    <span>{c.label}</span>
                  </label>
                ))}
              </div>
            </div>
          )}
          <input
            ref={fileRef}
            type="file"
            accept=".csv,text/csv"
            style={{ display: 'none' }}
            onChange={(e) => {
              const file = e.target.files?.[0];
              if (!file) return;
              const reader = new FileReader();
              reader.onload = () => {
                onImportCsv(String(reader.result ?? ''));
                e.target.value = '';
              };
              reader.readAsText(file, 'utf-8');
            }}
          />
          <button type="button" className="btn btn-xs" onClick={() => fileRef.current?.click()}>
            Импорт CSV
          </button>
          <button type="button" className="btn btn-xs" onClick={onExportCsv} disabled={totalSteps === 0}>
            Экспорт CSV
          </button>
        </div>
      </div>
    </div>
  );
}
