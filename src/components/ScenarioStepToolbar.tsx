import { useRef, useState } from 'react';
import type { CustomStepTemplateDto } from '../types/models';
import type { StepColumnPrefs } from '../utils/scenarioHelpers';
import { SCENARIO_TEMPLATE_GROUPS } from '../utils/scenarioTemplates';

interface ScenarioStepToolbarProps {
  totalSteps: number;
  enabledSteps: number;
  search: string;
  onSearchChange: (val: string) => void;
  columns: StepColumnPrefs;
  onToggleColumn: (key: keyof StepColumnPrefs) => void;
  onToggleAllEnabled: (enabled: boolean) => void;
  onAddEmptyStep: () => void;
  customTemplates?: CustomStepTemplateDto[];
  onSelectTemplate: (templateId: string) => void;
  onImportCsv: (text: string) => void;
  onExportCsv: () => void;
}

const COL_LABELS: Array<{ key: keyof StepColumnPrefs; label: string }> = [
  { key: 'note', label: 'Заметка / название' },
  { key: 'command', label: 'Команда / ход' },
  { key: 'status', label: 'Статус' },
  { key: 'param2', label: 'Параметр 2' },
  { key: 'param3', label: 'Параметр 3' },
  { key: 'result', label: 'Результат' },
  { key: 'lastRunAt', label: 'Дата / время' },
];

export function ScenarioStepToolbar({
  totalSteps,
  enabledSteps,
  search,
  onSearchChange,
  columns,
  onToggleColumn,
  onToggleAllEnabled,
  onAddEmptyStep,
  customTemplates = [],
  onSelectTemplate,
  onImportCsv,
  onExportCsv,
}: ScenarioStepToolbarProps) {
  const [colsOpen, setColsOpen] = useState(false);
  const fileRef = useRef<HTMLInputElement | null>(null);

  return (
    <div
      className="card-body"
      style={{ borderBottom: '1px solid var(--border-card)', padding: '8px 12px', gap: 8 }}
    >
      <div className="row-between wrap" style={{ gap: 8 }}>
        <div className="row wrap" style={{ gap: 6, flex: '1 1 240px', minWidth: 0 }}>
          <button
            type="button"
            className="btn btn-xs btn-primary"
            onClick={onAddEmptyStep}
            title="Добавить новый пустой шаг в конец списка и открыть его в редакторе"
          >
            + Пустой шаг
          </button>
          <input
            className="input"
            style={{ flex: '1 1 160px', minWidth: 0, maxWidth: 260 }}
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

        <div className="row wrap" style={{ gap: 6, position: 'relative', minWidth: 0 }}>
          <select
            className="select"
            aria-label="Добавить шаблон шагов"
            style={{
              height: 24,
              fontSize: 11.5,
              padding: '0 22px 0 8px',
              minWidth: 0,
              maxWidth: 'min(260px, 100%)',
            }}
            value=""
            onChange={(e) => {
              const id = e.target.value;
              if (id) onSelectTemplate(id);
            }}
          >
            <option value="">
              + Шаблон шага ({17 + customTemplates.length})…
            </option>
            {customTemplates.length > 0 && (
              <optgroup label={`★ Мои шаблоны (${customTemplates.length})`}>
                {customTemplates.map((ct) => (
                  <option key={ct.id} value={`custom:${ct.id}`}>
                    ★ {ct.label} ({ct.stepType})
                  </option>
                ))}
              </optgroup>
            )}
            {SCENARIO_TEMPLATE_GROUPS.map((grp) => (
              <optgroup key={grp.group} label={grp.group}>
                {grp.items.map((item) => (
                  <option key={item.id} value={item.id} title={item.hint}>
                    {item.label}
                  </option>
                ))}
              </optgroup>
            ))}
          </select>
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
