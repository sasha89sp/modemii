import { useEffect, useMemo, useRef, useState } from 'react';
import { activityLogger } from '../api/activityLogger';
import type { WavFileDto } from '../types/models';
import { formatTalkDuration, parseSecondsListInput } from '../utils/scenarioHelpers';

interface WavRecorderPanelProps {
  wavFiles: WavFileDto[];
  compact?: boolean;
  onRecordStart?: (name: string) => Promise<void>;
  onRecordStop?: () => Promise<WavFileDto | null>;
  onImportWav?: (file: File) => Promise<void>;
  onRefreshWav?: () => Promise<void>;
  onPlayWav?: (name: string, volume?: number) => Promise<void>;
  onDeleteWav?: (name: string) => Promise<void>;
  onAppendWavs?: (tokens: string[]) => void;
  onNotify?: (msg: string, variant?: 'cyan' | 'emerald' | 'amber' | 'rose') => void;
}

export function WavRecorderPanel({
  wavFiles,
  compact = true,
  onRecordStart,
  onRecordStop,
  onImportWav,
  onRefreshWav,
  onPlayWav,
  onDeleteWav,
  onAppendWavs,
  onNotify,
}: WavRecorderPanelProps) {
  const [stem, setStem] = useState('phrase_1');
  const [recording, setRecording] = useState(false);
  const [busy, setBusy] = useState(false);
  const [elapsedSec, setElapsedSec] = useState(0);
  const [insertMode, setInsertMode] = useState<'sec' | 'vad'>('sec');
  const [insertSecsRaw, setInsertSecsRaw] = useState('20');
  const fileRef = useRef<HTMLInputElement | null>(null);

  const parsedSeconds = useMemo(() => parseSecondsListInput(insertSecsRaw), [insertSecsRaw]);

  useEffect(() => {
    if (!recording) {
      setElapsedSec(0);
      return;
    }
    const t0 = Date.now();
    const timer = window.setInterval(() => {
      setElapsedSec(Math.floor((Date.now() - t0) / 1000));
    }, 500);
    return () => window.clearInterval(timer);
  }, [recording]);

  const handleToggleRecord = async () => {
    if (busy || (!onRecordStart && !onRecordStop)) return;
    setBusy(true);
    try {
      if (!recording) {
        await onRecordStart?.(stem.trim() || `phrase_${wavFiles.length + 1}`);
        setRecording(true);
      } else {
        const saved = await onRecordStop?.();
        setRecording(false);
        if (saved && onAppendWavs) {
          onNotify?.(`Сохранено в UserData/Sounds/: ${saved.name}`, 'emerald');
        }
      }
    } catch (err) {
      const msg = err instanceof Error ? err.message : 'Ошибка записи WAV';
      activityLogger.log('WARN', 'Voice', `WavRecorderPanel: ${msg}`);
      setRecording(false);
      onNotify?.(msg, 'rose');
    } finally {
      setBusy(false);
    }
  };

  const makeTokens = (fileName: string): string[] => {
    if (insertMode === 'vad') return [`vad:${fileName}`];
    const secs = parsedSeconds.length > 0 ? parsedSeconds : [20];
    return secs.map((s) => `${s}:${fileName}`);
  };

  const secBadgeLabel =
    insertMode === 'vad'
      ? 'после тишины'
      : parsedSeconds.length > 0
        ? `${parsedSeconds.join(', ')}с`
        : '20с';

  return (
    <div
      style={{
        display: 'flex',
        flexDirection: 'column',
        gap: 7,
        padding: compact ? '9px 11px' : '11px 13px',
        borderRadius: 6,
        border: '1px solid var(--border-card)',
        background: 'var(--bg-well)',
        minWidth: 0,
      }}
    >
      <div className="row-between wrap" style={{ gap: 6 }}>
        <span style={{ fontSize: 11.5, fontWeight: 600, color: 'var(--text-primary)' }}>
          Аудиофразы для звонка (UserData/Sounds/)
        </span>
        <div className="row wrap" style={{ gap: 6, minWidth: 0 }}>
          <input
            className="input mono"
            style={{ width: 'min(150px, 100%)', minWidth: 96, padding: '3px 6px', fontSize: 11.5 }}
            value={stem}
            onChange={(e) => setStem(e.target.value)}
            placeholder="имя_файла"
            disabled={recording}
          />
          {onRecordStart && onRecordStop && (
            <button
              type="button"
              className={`btn btn-xs ${recording ? 'btn-solid-danger' : 'btn-primary'}`}
              disabled={busy}
              onClick={() => void handleToggleRecord()}
              title={
                recording
                  ? 'Остановить запись и сохранить WAV в UserData/Sounds/'
                  : 'Начать запись с микрофона ПК (без лимита, до нажатия Стоп)'
              }
            >
              {recording ? `■ Стоп (${formatTalkDuration(elapsedSec)})` : '● Записать'}
            </button>
          )}
          {onImportWav && (
            <>
              <button
                type="button"
                className="btn btn-xs"
                onClick={() => fileRef.current?.click()}
              >
                Импорт .wav
              </button>
              <input
                ref={fileRef}
                type="file"
                accept=".wav,audio/wav"
                style={{ display: 'none' }}
                onChange={(e) => {
                  const f = e.target.files?.[0];
                  if (f) {
                    void onImportWav(f).catch((err) => {
                      const msg = err instanceof Error ? err.message : 'Ошибка импорта WAV';
                      activityLogger.log('WARN', 'Voice', `WavRecorderPanel import: ${msg}`);
                      onNotify?.(msg, 'rose');
                    });
                  }
                  e.target.value = '';
                }}
              />
            </>
          )}
          {onRefreshWav && (
            <button
              type="button"
              className="btn btn-xs"
              onClick={() => {
                void onRefreshWav().catch((err) => {
                  const msg = err instanceof Error ? err.message : 'Ошибка обновления WAV';
                  activityLogger.log('WARN', 'Voice', `WavRecorderPanel refresh: ${msg}`);
                  onNotify?.(msg, 'rose');
                });
              }}
            >
              Обновить
            </button>
          )}
        </div>
      </div>

      {onAppendWavs && (
        <div className="row wrap" style={{ gap: 8, fontSize: 11, alignItems: 'center' }}>
          <span className="card-sub">Когда сказать фразу:</span>
          <div className="seg-group">
            <button
              type="button"
              className={`seg-btn ${insertMode === 'sec' ? 'active' : ''}`}
              onClick={() => setInsertMode('sec')}
            >
              По секундам звонка
            </button>
            <button
              type="button"
              className={`seg-btn ${insertMode === 'vad' ? 'active' : ''}`}
              onClick={() => setInsertMode('vad')}
            >
              После тишины бота (VAD)
            </button>
          </div>
          {insertMode === 'sec' && (
            <div className="row wrap" style={{ gap: 6, alignItems: 'center', minWidth: 0 }}>
              <span className="card-sub">Секунды:</span>
              <input
                type="text"
                className="input mono"
                style={{ width: 'min(210px, 100%)', minWidth: 120, padding: '2px 7px', fontSize: 11.5 }}
                value={insertSecsRaw}
                onChange={(e) => setInsertSecsRaw(e.target.value)}
                placeholder="20 или 20, 25, 30, 45"
                title="Укажите одну секунду (например 20) или несколько через запятую (20, 25, 30, 45)"
              />
              <span className="card-sub">напр. 20, 25, 30, 45</span>
            </div>
          )}
        </div>
      )}

      {wavFiles.length > 0 ? (
        <div className="row wrap" style={{ gap: 6 }}>
          {wavFiles.map((wf) => (
            <div
              key={wf.name}
              className="row"
              style={{
                gap: 4,
                padding: '3px 5px',
                borderRadius: 5,
                border: '1px solid var(--border-hairline)',
                background: 'var(--bg-card)',
                maxWidth: '100%',
                flexWrap: 'wrap',
              }}
            >
              {onAppendWavs ? (
                <button
                  type="button"
                  className="btn btn-xs btn-primary mono"
                  title={`Вставить в сценарий звонка (${makeTokens(wf.name).join(', ')})`}
                  onClick={() => onAppendWavs(makeTokens(wf.name))}
                >
                  + {wf.name} · на {secBadgeLabel}
                </button>
              ) : (
                <span className="mono" style={{ fontSize: 11.5, padding: '0 4px' }}>
                  {wf.name}
                </span>
              )}
              <span className="mono card-sub" style={{ fontSize: 10.5 }}>
                {wf.durationSec > 0 ? `${wf.durationSec.toFixed(1)}с` : ''}
              </span>
              {onPlayWav && (
                <button
                  type="button"
                  className="btn btn-xs"
                  title={`Прослушать ${wf.name}`}
                  onClick={() => {
                    void onPlayWav(wf.name, 80).catch((err) => {
                      const msg = err instanceof Error ? err.message : 'Ошибка воспроизведения';
                      activityLogger.log('WARN', 'Voice', `WavRecorderPanel play: ${msg}`);
                      onNotify?.(msg, 'rose');
                    });
                  }}
                >
                  ▶
                </button>
              )}
              {onDeleteWav && (
                <button
                  type="button"
                  className="btn btn-xs btn-solid-danger"
                  title={`Удалить ${wf.name}`}
                  onClick={() => {
                    void onDeleteWav(wf.name).catch((err) => {
                      const msg = err instanceof Error ? err.message : 'Ошибка удаления';
                      activityLogger.log('WARN', 'Voice', `WavRecorderPanel delete: ${msg}`);
                      onNotify?.(msg, 'rose');
                    });
                  }}
                >
                  ×
                </button>
              )}
            </div>
          ))}
        </div>
      ) : (
        <span className="card-sub" style={{ fontSize: 11, color: 'var(--amber)' }}>
          В UserData/Sounds/ пока нет WAV — нажмите «● Записать» или импортируйте .wav
        </span>
      )}
    </div>
  );
}
