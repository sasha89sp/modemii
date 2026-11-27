import { useState } from 'react';
import { ArrowLeft, ArrowRight, Maximize2, Minimize2, Save, Trash2 } from 'lucide-react';
import { ModuleRenderer } from '../ModuleRenderer';
import { useStudio } from '../store';

export function WorkspaceBuilderModule() {
  const {
    deviceMode,
    builderFullscreen,
    setBuilderFullscreen,
    builderSlots,
    builderPresets,
    activePresetId,
    toggleBuilderSlot,
    setBuilderSpan,
    moveBuilderSlot,
    applyBuilderPreset,
    saveCustomBuilderPreset,
    deleteBuilderPreset,
  } = useStudio();

  const [presetName, setPresetName] = useState('');
  const isMobile = deviceMode === 'mobile';
  const enabledSlots = builderSlots.filter((s) => s.enabled);

  return (
    <div className="space-y-4">
      {/* Builder toolbar */}
      <div className="p-3.5 rounded-lg bg-white dark:bg-[#2b2b2b] border border-[#e5e5e5] dark:border-[#383838] space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex flex-wrap items-center gap-1.5">
            <span className="text-xs font-semibold mr-1">Пресеты:</span>
            {builderPresets.map((p) => (
              <div key={p.id} className="inline-flex items-center">
                <button
                  type="button"
                  onClick={() => applyBuilderPreset(p.id)}
                  className={`px-2.5 py-1 rounded-md text-xs border transition-colors whitespace-nowrap ${
                    activePresetId === p.id
                      ? 'bg-[#0078d4] text-white border-[#0078d4]'
                      : 'border-[#e5e5e5] dark:border-[#383838] hover:bg-neutral-100 dark:hover:bg-[#333333]'
                  }`}
                >
                  {p.name}
                </button>
                {!p.builtin && (
                  <button
                    type="button"
                    onClick={() => deleteBuilderPreset(p.id)}
                    aria-label="Удалить пресет"
                    className="ml-1 p-1 text-neutral-400 hover:text-rose-500"
                  >
                    <Trash2 className="w-3.5 h-3.5" />
                  </button>
                )}
              </div>
            ))}
          </div>

          <div className="flex items-center gap-2">
            <input
              type="text"
              value={presetName}
              onChange={(e) => setPresetName(e.target.value)}
              placeholder="Имя нового пресета..."
              className="w-40 px-2.5 py-1 text-xs rounded-md bg-[#f3f3f3] dark:bg-[#1c1c1c] border border-[#e5e5e5] dark:border-[#383838]"
            />
            <button
              type="button"
              onClick={() => {
                saveCustomBuilderPreset(presetName);
                setPresetName('');
              }}
              className="inline-flex items-center gap-1 px-2.5 py-1 rounded-md text-xs border border-[#e5e5e5] dark:border-[#383838] hover:bg-neutral-100 dark:hover:bg-[#333333] whitespace-nowrap"
            >
              <Save className="w-3.5 h-3.5" /> Сохранить
            </button>
            {!isMobile && (
              <button
                type="button"
                onClick={() => setBuilderFullscreen((v) => !v)}
                className="inline-flex items-center gap-1 px-2.5 py-1 rounded-md text-xs bg-[#f3f3f3] dark:bg-[#242424] border border-[#e5e5e5] dark:border-[#383838] hover:bg-neutral-200 dark:hover:bg-[#333333] whitespace-nowrap"
              >
                {builderFullscreen ? <Minimize2 className="w-3.5 h-3.5" /> : <Maximize2 className="w-3.5 h-3.5" />}
                <span>{builderFullscreen ? 'Обычный вид' : 'На весь экран'}</span>
              </button>
            )}
          </div>
        </div>

        {/* Module visibility toggles */}
        <div className="flex flex-wrap gap-1.5 pt-2 border-t border-[#e5e5e5] dark:border-[#383838]">
          {builderSlots.map((slot) => (
            <label
              key={slot.id}
              className="inline-flex items-center gap-1.5 px-2.5 py-1 rounded-md text-xs cursor-pointer select-none bg-[#f3f3f3] dark:bg-[#242424] border border-[#e5e5e5] dark:border-[#383838]"
            >
              <input
                type="checkbox"
                checked={slot.enabled}
                onChange={() => toggleBuilderSlot(slot.id)}
                className="accent-[#0078d4]"
              />
              <span>{slot.title}</span>
            </label>
          ))}
        </div>
      </div>

      {/* 3-column adaptive grid on desktop, 1-column on mobile */}
      {enabledSlots.length === 0 ? (
        <div className="p-8 rounded-lg bg-white dark:bg-[#2b2b2b] border border-[#e5e5e5] dark:border-[#383838] text-center text-xs text-neutral-500">
          Отметьте модули выше, чтобы собрать единый пульт управления
        </div>
      ) : (
        <div className={`grid gap-3 ${isMobile ? 'grid-cols-1' : 'grid-cols-3'}`}>
          {enabledSlots.map((slot) => {
            const spanClass = isMobile
              ? 'col-span-1'
              : slot.span === 3
              ? 'col-span-3'
              : slot.span === 2
              ? 'col-span-2'
              : 'col-span-1';

            return (
              <div
                key={slot.id}
                className={`${spanClass} rounded-lg bg-[#fbfbfb] dark:bg-[#242424] border border-[#e5e5e5] dark:border-[#383838] flex flex-col overflow-hidden`}
              >
                <div className="px-3 py-2 bg-[#f0f0f0] dark:bg-[#2b2b2b] border-b border-[#e5e5e5] dark:border-[#383838] flex items-center justify-between gap-2">
                  <span className="text-xs font-semibold truncate">{slot.title}</span>
                  {!isMobile && (
                    <div className="flex items-center gap-1 text-[11px] shrink-0">
                      {([1, 2, 3] as const).map((sp) => (
                        <button
                          key={sp}
                          type="button"
                          onClick={() => setBuilderSpan(slot.id, sp)}
                          className={`px-1.5 py-0.5 rounded font-mono ${
                            slot.span === sp
                              ? 'bg-[#0078d4] text-white'
                              : 'bg-neutral-200 dark:bg-[#383838] text-neutral-600 dark:text-neutral-300'
                          }`}
                        >
                          {sp}/3
                        </button>
                      ))}
                      <button
                        type="button"
                        onClick={() => moveBuilderSlot(slot.id, -1)}
                        aria-label="Переместить влево"
                        className="p-1 rounded bg-neutral-200 dark:bg-[#383838]"
                      >
                        <ArrowLeft className="w-3 h-3" />
                      </button>
                      <button
                        type="button"
                        onClick={() => moveBuilderSlot(slot.id, 1)}
                        aria-label="Переместить вправо"
                        className="p-1 rounded bg-neutral-200 dark:bg-[#383838]"
                      >
                        <ArrowRight className="w-3 h-3" />
                      </button>
                    </div>
                  )}
                </div>
                <div className="p-3 overflow-y-auto max-h-[380px]">
                  <ModuleRenderer moduleId={slot.id} />
                </div>
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}
