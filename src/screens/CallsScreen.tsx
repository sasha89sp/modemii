import { useEffect, useMemo, useRef, useState } from 'react';
import { activityLogger } from '../api/activityLogger';
import type { CallHistoryDto, ModemDto, WavFileDto } from '../types/models';
import { sanitizePhoneNumber } from '../utils/sanitize';
import { formatTalkDuration } from '../utils/scenarioHelpers';

interface CallsScreenProps {
  activeModem: ModemDto;
  callNumber: string;
  callActive: boolean;
  callSec: number;
  callHistory: CallHistoryDto[];
  wavFiles: WavFileDto[];
  audioOutputs?: string[];
  incomingCall?: { number: string; time: number } | null;
  onChangeNumber: (val: string) => void;
  onToggleCall: () => void;
  onAnswerCall?: (num: string) => void;
  onRejectCall?: (num: string) => void;
  onDialNumber: (num: string) => void;
  onSmsNumber: (num: string) => void;
  onDeleteCall: (id: string) => void;
  onClearCalls: () => void;
  onDtmf: (tone: string) => void;
  onCheckCvoice: () => void;
  onSetCvoiceZero: () => void;
  onRefreshAudioDevices: () => void;
  onSelectAudioOutput: (dev: string) => void;
  onQuickAddContact: (num: string) => void;
  onRecordWav: (name: string) => void;
  onWavRecordStart?: (name: string) => Promise<void>;
  onWavRecordStop?: () => Promise<WavFileDto | null>;
  onImportWav: (file: File) => void;
  onRefreshWav: () => void;
  onPlayWav: (name: string, volume: number) => void;
  onInjectWav: (name: string) => void;
  onDeleteWav: (name: string) => void;
  onNotify: (msg: string, variant?: 'cyan' | 'emerald' | 'amber' | 'rose') => void;
}

const DTMF_KEYS = ['1', '2', '3', '4', '5', '6', '7', '8', '9', '*', '0', '#'];

export function CallsScreen({
  activeModem,
  callNumber,
  callActive,
  callSec,
  callHistory,
  wavFiles,
  audioOutputs = ['По умолчанию'],
  incomingCall,
  onChangeNumber,
  onToggleCall,
  onAnswerCall,
  onRejectCall,
  onDialNumber,
  onSmsNumber,
  onDeleteCall,
  onClearCalls,
  onDtmf,
  onCheckCvoice,
  onSetCvoiceZero,
  onRefreshAudioDevices,
  onSelectAudioOutput,
  onQuickAddContact,
  onRecordWav,
  onWavRecordStart,
  onWavRecordStop,
  onImportWav,
  onRefreshWav,
  onPlayWav,
  onInjectWav,
  onDeleteWav,
  onNotify,
}: CallsScreenProps) {
  const [micOn, setMicOn] = useState(true);
  const [spkOn, setSpkOn] = useState(true);
  const [spkVol, setSpkVol] = useState(160);
  const [micVol, setMicVol] = useState(120);
  const [wavName, setWavName] = useState('phrase_1');
  const [wavRecording, setWavRecording] = useState(false);
  const [wavRecBusy, setWavRecBusy] = useState(false);
  const [wavRecSec, setWavRecSec] = useState(0);
  const [histFilter, setHistFilter] = useState<'all' | 'in' | 'missed' | 'out'>('all');
  const [histSearch, setHistSearch] = useState('');
  const [confirmClear, setConfirmClear] = useState(false);
  const [selectedOut, setSelectedOut] = useState('По умолчанию');
  const numInputRef = useRef<HTMLInputElement | null>(null);
  const wavFileRef = useRef<HTMLInputElement | null>(null);

  useEffect(() => {
    if (!wavRecording) {
      setWavRecSec(0);
      return;
    }
    const t0 = Date.now();
    const timer = window.setInterval(() => {
      setWavRecSec(Math.floor((Date.now() - t0) / 1000));
    }, 500);
    return () => window.clearInterval(timer);
  }, [wavRecording]);

  const handleToggleWavRecord = async () => {
    if (!onWavRecordStart || !onWavRecordStop) {
      onRecordWav(wavName);
      return;
    }
    if (wavRecBusy) return;
    setWavRecBusy(true);
    try {
      if (!wavRecording) {
        await onWavRecordStart(wavName.trim() || `phrase_${wavFiles.length + 1}`);
        setWavRecording(true);
      } else {
        await onWavRecordStop();
        setWavRecording(false);
      }
    } catch (err) {
      const msg = err instanceof Error ? err.message : 'Ошибка записи WAV';
      activityLogger.log('WARN', 'Voice', `CallsScreen WAV record: ${msg}`);
      setWavRecording(false);
      onNotify(msg, 'rose');
    } finally {
      setWavRecBusy(false);
    }
  };

  const histCounts = useMemo(() => {
    let incoming = 0;
    let missed = 0;
    let outgoing = 0;
    callHistory.forEach((c) => {
      if (c.callType === 'Пропущенный') missed += 1;
      else if (c.callType === 'Входящий') incoming += 1;
      else outgoing += 1;
    });
    return { all: callHistory.length, in: incoming, missed, out: outgoing };
  }, [callHistory]);

  const filteredCalls = useMemo(
    () =>
      callHistory.filter((c) => {
        if (histFilter === 'missed' && c.callType !== 'Пропущенный') return false;
        if (histFilter === 'in' && c.callType !== 'Входящий') return false;
        if (histFilter === 'out' && c.callType !== 'Исходящий') return false;
        const q = histSearch.trim().toLowerCase();
        if (!q) return true;
        return (
          c.number.toLowerCase().includes(q) ||
          (c.label ?? '').toLowerCase().includes(q) ||
          (c.cachedLabel ?? '').toLowerCase().includes(q)
        );
      }),
    [callHistory, histFilter, histSearch],
  );

  const fmt = (s: number) => `${String(Math.floor(s / 60)).padStart(2, '0')}:${String(s % 60).padStart(2, '0')}`;

  const scrollNumToEnd = () => {
    window.requestAnimationFrame(() => {
      if (numInputRef.current) {
        numInputRef.current.scrollLeft = numInputRef.current.scrollWidth;
      }
    });
  };

  const handlePaste = async () => {
    try {
      const clip = await navigator.clipboard.readText();
      const cleaned = sanitizePhoneNumber(clip);
      if (cleaned) {
        onChangeNumber(cleaned);
        scrollNumToEnd();
        onNotify(`Вставлен номер: ${cleaned}`, 'emerald');
      } else {
        onNotify('Буфер обмена пуст или не содержит цифр', 'amber');
      }
    } catch {
      onNotify('Нет доступа к буферу обмена', 'amber');
    }
  };

  return (
    <div className="argus-grid grid-calls" style={{ alignItems: 'start' }}>
      {incomingCall && (
        <div
          className="card"
          style={{
            gridColumn: '1 / -1',
            borderLeft: '4px solid var(--emerald-bright)',
            background: 'rgba(52, 211, 153, 0.1)',
            marginBottom: 4,
          }}
        >
          <div className="card-body row-between wrap" style={{ gap: 8, padding: '10px 14px' }}>
            <div className="row" style={{ gap: 10 }}>
              <span className="dot emerald pulse" style={{ width: 12, height: 12 }} />
              <div>
                <div style={{ fontSize: 11, color: 'var(--emerald-bright)', textTransform: 'uppercase', fontWeight: 700 }}>
                  Входящий вызов...
                </div>
                <div className="mono" style={{ fontSize: 18, fontWeight: 700, color: 'var(--text-primary)' }}>
                  {incomingCall.number}
                </div>
              </div>
            </div>
            <div className="row wrap" style={{ gap: 8 }}>
              <button
                className="btn btn-primary"
                style={{ background: 'var(--emerald-bright)', color: '#071317', fontWeight: 700, padding: '0 14px' }}
                onClick={() => onAnswerCall?.(incomingCall.number)}
              >
                📞 Ответить (ATA)
              </button>
              <button
                className="btn btn-solid-danger"
                style={{ padding: '0 14px' }}
                onClick={() => onRejectCall?.(incomingCall.number)}
              >
                ✕ Отклонить (CHUP)
              </button>
            </div>
          </div>
        </div>
      )}

      <div className="card">
        <div className="card-hdr">
          <span className="card-title">Голосовой вызов и аудиомост (8 кГц PCM)</span>
          <div className="row wrap">
            <button className="btn btn-xs mono" onClick={onCheckCvoice}>^CVOICE?</button>
            <button className="btn btn-xs mono" onClick={onSetCvoiceZero}>
              AT^CVOICE=0
            </button>
          </div>
        </div>

        <div className="card-body flush">
          <table className="prop-table kv">
            <tbody>
              <tr>
                <td className="p-label">Линия / CVOICE</td>
                <td className="p-ctrl mono" style={{ color: 'var(--cyan-bright)' }}>
                  {callActive ? `Активный ${fmt(callSec)}` : incomingCall ? 'Входящий звонок...' : 'Ожидание (AT+CHUP)'} · {activeModem.online ? '0' : '—'}
                </td>
              </tr>
            </tbody>
          </table>

          <div style={{ padding: '10px 12px', borderTop: '1px solid var(--border-hairline)', display: 'flex', flexDirection: 'column', gap: 8 }}>
            <input
              ref={numInputRef}
              className="input mono"
              style={{ width: '100%', fontSize: 16, fontWeight: 700, letterSpacing: '0.5px', padding: '8px 10px' }}
              value={callNumber}
              onChange={(e) => onChangeNumber(sanitizePhoneNumber(e.target.value))}
              placeholder="+7..."
              aria-label="Номер абонента"
            />
            <div className="row" style={{ gap: 6 }}>
              <button className="btn btn-xs" onClick={() => void handlePaste()} title="Вставить номер из буфера обмена">
                Вст.
              </button>
              <button
                className="btn btn-xs"
                onClick={() => {
                  onChangeNumber(callNumber.slice(0, -1));
                  scrollNumToEnd();
                }}
                title="Удалить последнюю цифру"
              >
                ⌫
              </button>
              <button className="btn btn-xs" onClick={() => onChangeNumber('')} title="Очистить номер">
                ×
              </button>
              <button
                className={`btn btn-xs ${callActive ? 'btn-solid-danger' : incomingCall ? 'btn-primary' : 'btn-primary'}`}
                style={{
                  flex: 1,
                  background: incomingCall && !callActive ? 'var(--emerald-bright)' : undefined,
                  color: incomingCall && !callActive ? '#071317' : undefined,
                  fontWeight: incomingCall ? 700 : undefined,
                }}
                onClick={() => {
                  if (incomingCall && !callActive) {
                    onAnswerCall?.(incomingCall.number);
                  } else {
                    onToggleCall();
                  }
                }}
              >
                {callActive ? 'Сброс' : incomingCall ? '📞 Ответить' : 'Позвонить'}
              </button>
            </div>
          </div>

          <div style={{ padding: '10px 12px', borderTop: '1px solid var(--border-hairline)', borderBottom: '1px solid var(--border-hairline)' }}>
            <div className="dialpad-grid">
              {DTMF_KEYS.map((k) => (
                <button
                  key={k}
                  type="button"
                  className="btn mono"
                  style={{ padding: 10, fontSize: 15, fontWeight: 700 }}
                  onClick={() => {
                    onDtmf(k);
                    scrollNumToEnd();
                  }}
                >
                  {k}
                </button>
              ))}
            </div>
          </div>

          <table className="prop-table kv">
            <tbody>
              <tr>
                <td className="p-label">Микр. / Динамик</td>
                <td className="p-ctrl">
                  <div className="seg-group calls-mic-seg">
                    <button className={`seg-btn ${micOn ? 'active' : ''}`} onClick={() => setMicOn((v) => !v)}>
                      Микр. {micOn ? 'вкл' : 'выкл'}
                    </button>
                    <button className={`seg-btn ${spkOn ? 'active' : ''}`} onClick={() => setSpkOn((v) => !v)}>
                      Дин. {spkOn ? 'вкл' : 'выкл'}
                    </button>
                  </div>
                </td>
              </tr>
              <tr>
                <td className="p-label" style={{ verticalAlign: 'middle' }}>Громкость</td>
                <td className="p-ctrl">
                  <div className="slider-grid mono">
                    <span className="slider-lbl">Дин.</span>
                    <span className="slider-val">{spkVol}%</span>
                    <input
                      type="range"
                      min={25}
                      max={300}
                      value={spkVol}
                      onChange={(e) => setSpkVol(Number(e.target.value))}
                    />
                    <span className="slider-lbl">Микр.</span>
                    <span className="slider-val">{micVol}%</span>
                    <input
                      type="range"
                      min={25}
                      max={250}
                      value={micVol}
                      onChange={(e) => setMicVol(Number(e.target.value))}
                    />
                  </div>
                </td>
              </tr>
              <tr>
                <td className="p-label">Статус аудиомоста</td>
                <td className="p-ctrl mono card-sub">{callActive ? 'PCM 8 кГц активен' : 'Ожидание'}</td>
              </tr>
              <tr>
                <td className="p-label">Устройство вывода</td>
                <td className="p-ctrl">
                  <div className="ctrl-box">
                    <select
                      className="select"
                      style={{ flex: 1, minWidth: 0 }}
                      value={selectedOut}
                      onChange={(e) => {
                        setSelectedOut(e.target.value);
                        onSelectAudioOutput(e.target.value);
                      }}
                    >
                      {audioOutputs.map((dev) => (
                        <option key={dev} value={dev}>{dev}</option>
                      ))}
                    </select>
                    <button className="btn btn-xs" onClick={onRefreshAudioDevices}>
                      Обн.
                    </button>
                  </div>
                </td>
              </tr>
            </tbody>
          </table>
        </div>
      </div>

      <div className="col-stack">
        <div className="card">
          <div className="card-hdr">
            <span className="card-title">Журнал звонков (SQLite · {histCounts.all})</span>
            <div className="row wrap">
              <span className="pill pill-cyan mono">{activeModem.activePort}</span>
              {confirmClear ? (
                <>
                  <button
                    className="btn btn-xs btn-solid-danger"
                    onClick={() => {
                      setConfirmClear(false);
                      onClearCalls();
                    }}
                  >
                    Да, очистить
                  </button>
                  <button className="btn btn-xs" onClick={() => setConfirmClear(false)}>Отмена</button>
                </>
              ) : (
                <button
                  className="btn btn-xs btn-danger"
                  onClick={() => setConfirmClear(true)}
                  disabled={callHistory.length === 0}
                >
                  Очистить
                </button>
              )}
            </div>
          </div>
          <div className="card-body" style={{ padding: '8px 10px', gap: 6, borderBottom: '1px solid var(--border-hairline)' }}>
            <div className="seg-group" style={{ width: 'min(420px, 100%)' }}>
              {([
                ['all', `Все (${histCounts.all})`],
                ['in', `Принятые (${histCounts.in})`],
                ['missed', `Пропущ. (${histCounts.missed})`],
                ['out', `Исходящ. (${histCounts.out})`],
              ] as const).map(([k, l]) => (
                <button key={k} className={`seg-btn ${histFilter === k ? 'active' : ''}`} onClick={() => setHistFilter(k)}>
                  {l}
                </button>
              ))}
            </div>
            <input
              className="input"
              value={histSearch}
              onChange={(e) => setHistSearch(e.target.value)}
              placeholder="Поиск по номеру, контакту или модему..."
            />
          </div>
          <div className="table-wrap" style={{ maxHeight: 340, overflowY: 'auto' }}>
            <table className="data-table calls-hist-table">
              <thead>
                <tr>
                  <th>Номер / Контакт</th>
                  <th style={{ width: 150 }}>Статус / Длит.</th>
                  <th style={{ width: 176 }}>Модем / Дата</th>
                  <th className="act" style={{ width: 224 }}>Действия</th>
                </tr>
              </thead>
              <tbody>
                {filteredCalls.length ? (
                  filteredCalls.map((c) => (
                    <tr key={c.id}>
                      <td className="mono" style={{ fontWeight: 600, overflowWrap: 'anywhere' }}>
                        {c.number} {c.label && <span className="card-sub">{c.label}</span>}
                      </td>
                      <td className="mono" style={{ color: c.callType === 'Пропущенный' ? 'var(--rose-bright)' : 'var(--text-secondary)', whiteSpace: 'nowrap' }}>
                        {c.callType} · {c.dur}
                      </td>
                      <td className="mono card-sub" style={{ fontSize: 11, whiteSpace: 'nowrap' }}>
                        <div>{c.cachedLabel}</div>
                        <div>{c.date}</div>
                      </td>
                      <td className="act">
                        <div className="row-actions-inline">
                          <button className="btn btn-xs btn-primary" onClick={() => onDialNumber(c.number)}>
                            Вызов
                          </button>
                          <button className="btn btn-xs" onClick={() => onSmsNumber(c.number)}>
                            SMS
                          </button>
                          {!c.inContacts && (
                            <button className="btn btn-xs" onClick={() => onQuickAddContact(c.number)}>
                              +Конт.
                            </button>
                          )}
                          <button className="btn btn-xs btn-solid-danger" onClick={() => onDeleteCall(c.id)} title="Удалить запись">
                            ×
                          </button>
                        </div>
                      </td>
                    </tr>
                  ))
                ) : (
                  <tr>
                    <td colSpan={4} className="table-empty-cell">
                      Записей звонков по выбранному фильтру нет
                    </td>
                  </tr>
                )}
              </tbody>
            </table>
          </div>
        </div>

        <div className="card">
          <div className="card-hdr">
            <span className="card-title">Библиотека WAV-фраз (UserData/Sounds/)</span>
            <div className="row wrap">
              <input
                className="input mono"
                style={{ flex: '1 1 90px', minWidth: 80, padding: '3px 6px' }}
                value={wavName}
                onChange={(e) => setWavName(e.target.value)}
                disabled={wavRecording}
              />
              <button
                type="button"
                className={`btn btn-xs ${wavRecording ? 'btn-solid-danger' : 'btn-primary'}`}
                disabled={wavRecBusy}
                onClick={() => void handleToggleWavRecord()}
                title={wavRecording ? 'Остановить запись и сохранить WAV' : 'Начать запись с микрофона ПК (до нажатия Стоп)'}
              >
                {wavRecording ? `■ Стоп (${formatTalkDuration(wavRecSec)})` : '● Записать'}
              </button>
              <button className="btn btn-xs" onClick={() => wavFileRef.current?.click()}>
                Импорт .wav
              </button>
              <input
                ref={wavFileRef}
                type="file"
                accept=".wav,audio/wav"
                style={{ display: 'none' }}
                onChange={(e) => {
                  const f = e.target.files?.[0];
                  if (f) onImportWav(f);
                  e.target.value = '';
                }}
              />
              <button className="btn btn-xs" onClick={onRefreshWav}>
                Обновить
              </button>
            </div>
          </div>
          <div className="table-wrap">
            <table className="data-table resp-table">
              <thead>
                <tr>
                  <th>Файл</th>
                  <th style={{ width: 220 }}>Параметры</th>
                  <th className="act" style={{ width: 224 }}>Действия</th>
                </tr>
              </thead>
              <tbody>
                {wavFiles.length ? (
                  wavFiles.map((f) => (
                    <tr key={f.name}>
                      <td className="mono resp-title-cell" style={{ fontWeight: 600, overflowWrap: 'anywhere' }}>{f.name}</td>
                      <td data-label="Параметры" className="mono card-sub" style={{ whiteSpace: 'nowrap' }}>{f.meta}</td>
                      <td className="act">
                        <div className="row-actions-inline">
                          <button className="btn btn-xs" onClick={() => onPlayWav(f.name, Math.min(100, Math.round(spkVol / 2)))}>
                            Прослушать
                          </button>
                          <button className="btn btn-xs btn-primary" onClick={() => onInjectWav(f.name)}>
                            ▶ В линию
                          </button>
                          <button className="btn btn-xs btn-solid-danger" onClick={() => onDeleteWav(f.name)}>
                            ×
                          </button>
                        </div>
                      </td>
                    </tr>
                  ))
                ) : (
                  <tr>
                    <td colSpan={3} className="table-empty-cell">
                      Библиотека WAV пуста — нажмите «● Записать» или импортируйте .wav
                    </td>
                  </tr>
                )}
              </tbody>
            </table>
          </div>
        </div>
      </div>
    </div>
  );
}
