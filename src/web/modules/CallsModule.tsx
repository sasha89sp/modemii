import { useState } from 'react';
import {
  Mic,
  MicOff,
  Phone,
  PhoneOff,
  Play,
  Plus,
  Trash2,
  UserPlus,
  Volume2,
  VolumeX,
} from 'lucide-react';
import { useStudio } from '../store';
import type { CallDirection } from '../types';

const DTMF_KEYS = ['1', '2', '3', '4', '5', '6', '7', '8', '9', '*', '0', '#'];

export function CallsModule() {
  const {
    activeModem,
    dialNumber,
    setDialNumber,
    callActive,
    callDurationSec,
    cvoiceEnabled,
    enableCvoice,
    muteMic,
    setMuteMic,
    muteSpk,
    setMuteSpk,
    pcmTx,
    pcmRx,
    startOrHangupCall,
    sendDtmf,
    callHistory,
    deleteCallRecord,
    addContact,
    wavPhrases,
    playWavInCall,
    addWavPhrase,
    deleteWavPhrase,
    setIncomingCallPopup,
  } = useStudio();

  const [historyFilter, setHistoryFilter] = useState<'all' | CallDirection>('all');
  const [newWavName, setNewWavName] = useState('');
  const [dtmfString, setDtmfString] = useState('');

  const filteredHistory = callHistory.filter((c) => (historyFilter === 'all' ? true : c.direction === historyFilter));

  const fmtDur = `${String(Math.floor(callDurationSec / 60)).padStart(2, '0')}:${String(callDurationSec % 60).padStart(2, '0')}`;

  return (
    <div className="space-y-4">
      <div className="grid grid-cols-1 lg:grid-cols-2 gap-3">
        {/* Dialer & 8 kHz PCM Audio Bridge */}
        <div className="p-4 rounded-lg bg-white dark:bg-[#2b2b2b] border border-[#e5e5e5] dark:border-[#383838] space-y-3">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <h3 className="text-xs font-semibold">Голосовой вызов и аудиомост (8 кГц PCM)</h3>
            <div className="flex items-center gap-2 text-xs">
              <span className="font-mono text-neutral-500 dark:text-neutral-400">
                AT^CVOICE?: {cvoiceEnabled ? '0 (Вкл)' : '1 (Выкл)'}
              </span>
              {!cvoiceEnabled && (
                <button
                  type="button"
                  onClick={enableCvoice}
                  className="px-2 py-0.5 rounded bg-[#0078d4] text-white text-xs"
                >
                  Включить
                </button>
              )}
              <button
                type="button"
                onClick={() => setIncomingCallPopup(true)}
                className="px-2 py-0.5 rounded border border-[#e5e5e5] dark:border-[#383838] hover:bg-neutral-100 dark:hover:bg-[#333333]"
              >
                Тест входящего
              </button>
            </div>
          </div>

          <div className="flex items-center gap-2">
            <input
              type="text"
              value={dialNumber}
              onChange={(e) => setDialNumber(e.target.value)}
              placeholder="+7..."
              className="flex-1 px-3 py-2 text-xs font-mono rounded-md bg-[#f3f3f3] dark:bg-[#1c1c1c] border border-[#e5e5e5] dark:border-[#383838]"
            />
            <button
              type="button"
              onClick={() => startOrHangupCall()}
              className={`inline-flex items-center gap-1.5 px-4 py-2 rounded-md text-xs font-medium text-white whitespace-nowrap ${
                callActive ? 'bg-rose-600 hover:bg-rose-700' : 'bg-emerald-600 hover:bg-emerald-700'
              }`}
            >
              {callActive ? <PhoneOff className="w-3.5 h-3.5" /> : <Phone className="w-3.5 h-3.5" />}
              <span>{callActive ? `Сбросить (${fmtDur})` : 'Позвонить'}</span>
            </button>
          </div>

          {/* Audio bridge controls */}
          <div className="flex flex-wrap items-center justify-between gap-2 pt-2 border-t border-[#e5e5e5] dark:border-[#383838] text-xs">
            <div className="flex items-center gap-1.5">
              <button
                type="button"
                onClick={() => setMuteMic((v) => !v)}
                className={`inline-flex items-center gap-1 px-2.5 py-1.5 rounded-md border ${
                  muteMic
                    ? 'border-rose-500/50 text-rose-500 bg-rose-500/10'
                    : 'border-[#e5e5e5] dark:border-[#383838]'
                }`}
              >
                {muteMic ? <MicOff className="w-3.5 h-3.5" /> : <Mic className="w-3.5 h-3.5" />}
                <span>{muteMic ? 'Микр. выкл' : 'Микр. вкл'}</span>
              </button>
              <button
                type="button"
                onClick={() => setMuteSpk((v) => !v)}
                className={`inline-flex items-center gap-1 px-2.5 py-1.5 rounded-md border ${
                  muteSpk
                    ? 'border-rose-500/50 text-rose-500 bg-rose-500/10'
                    : 'border-[#e5e5e5] dark:border-[#383838]'
                }`}
              >
                {muteSpk ? <VolumeX className="w-3.5 h-3.5" /> : <Volume2 className="w-3.5 h-3.5" />}
                <span>{muteSpk ? 'Динамик выкл' : 'Динамик вкл'}</span>
              </button>
            </div>
            <span className="font-mono text-[11px] text-neutral-500 dark:text-neutral-400 tabular-nums">
              {activeModem.portAudio} · TX: {pcmTx} B · RX: {pcmRx} B
            </span>
          </div>

          {/* DTMF Keypad */}
          <div className="space-y-2 pt-2 border-t border-[#e5e5e5] dark:border-[#383838]">
            <div className="flex items-center gap-2">
              <input
                type="text"
                value={dtmfString}
                onChange={(e) => setDtmfString(e.target.value)}
                placeholder="Строка DTMF (напр. 123#)"
                className="flex-1 px-2.5 py-1.5 text-xs font-mono rounded-md bg-[#f3f3f3] dark:bg-[#1c1c1c] border border-[#e5e5e5] dark:border-[#383838]"
              />
              <button
                type="button"
                onClick={() => {
                  sendDtmf(dtmfString);
                  setDtmfString('');
                }}
                className="px-3 py-1.5 rounded-md text-xs font-medium border border-[#e5e5e5] dark:border-[#383838] hover:bg-neutral-100 dark:hover:bg-[#333333]"
              >
                AT+VTS
              </button>
            </div>
            <div className="grid grid-cols-6 gap-1.5">
              {DTMF_KEYS.map((k) => (
                <button
                  key={k}
                  type="button"
                  onClick={() => sendDtmf(k)}
                  className="py-1.5 rounded-md text-xs font-mono font-semibold bg-[#f3f3f3] dark:bg-[#1c1c1c] hover:bg-[#0078d4] hover:text-white border border-[#e5e5e5] dark:border-[#383838] transition-colors"
                >
                  {k}
                </button>
              ))}
            </div>
          </div>
        </div>

        {/* Call History (SQLite) */}
        <div className="p-4 rounded-lg bg-white dark:bg-[#2b2b2b] border border-[#e5e5e5] dark:border-[#383838] space-y-3">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <h3 className="text-xs font-semibold">История звонков (SQLite)</h3>
            <div className="flex items-center gap-1 p-0.5 rounded-md bg-[#f3f3f3] dark:bg-[#1c1c1c] border border-[#e5e5e5] dark:border-[#383838] text-[11px]">
              {(
                [
                  ['all', 'Все'],
                  ['incoming', 'Вход.'],
                  ['outgoing', 'Исход.'],
                  ['missed', 'Пропущ.'],
                ] as const
              ).map(([val, lbl]) => (
                <button
                  key={val}
                  type="button"
                  onClick={() => setHistoryFilter(val)}
                  className={`px-2 py-0.5 rounded ${
                    historyFilter === val ? 'bg-white dark:bg-[#2b2b2b] font-semibold' : 'text-neutral-500'
                  }`}
                >
                  {lbl}
                </button>
              ))}
            </div>
          </div>

          <div className="divide-y divide-[#e5e5e5] dark:divide-[#383838]">
            {filteredHistory.map((c) => (
              <div key={c.id} className="py-2 flex items-center justify-between gap-2 text-xs">
                <div className="min-w-0">
                  <div className="font-mono font-medium truncate">
                    {c.number}{' '}
                    <span className="font-sans text-neutral-500 dark:text-neutral-400">
                      ({c.contactName ?? 'Неизвестный'})
                    </span>
                  </div>
                  <div className="text-[11px] text-neutral-500 dark:text-neutral-400 tabular-nums">
                    {c.direction === 'incoming' ? 'Входящий' : c.direction === 'outgoing' ? 'Исходящий' : 'Пропущенный'} ·{' '}
                    {c.duration} · {c.modemLabel} · {c.time}
                  </div>
                </div>
                <div className="flex items-center gap-1.5 shrink-0">
                  <button
                    type="button"
                    onClick={() => startOrHangupCall(c.number)}
                    title="Перезвонить"
                    className="p-1.5 rounded border border-[#e5e5e5] dark:border-[#383838] hover:bg-neutral-100 dark:hover:bg-[#333333]"
                  >
                    <Phone className="w-3.5 h-3.5 text-emerald-600 dark:text-emerald-400" />
                  </button>
                  {!c.contactName && (
                    <button
                      type="button"
                      onClick={() => addContact('Новый контакт', c.number, 'SIM')}
                      className="inline-flex items-center gap-1 px-2 py-1 rounded bg-[#0078d4]/15 text-[#0078d4] dark:text-sky-400 text-[11px] font-medium whitespace-nowrap"
                    >
                      <UserPlus className="w-3 h-3" /> В контакты
                    </button>
                  )}
                  <button
                    type="button"
                    onClick={() => deleteCallRecord(c.id)}
                    aria-label="Удалить запись"
                    className="p-1.5 rounded text-neutral-400 hover:text-rose-500"
                  >
                    <Trash2 className="w-3.5 h-3.5" />
                  </button>
                </div>
              </div>
            ))}
          </div>
        </div>
      </div>

      {/* WAV Phrase Library (UserData/Sounds) */}
      <div className="p-4 rounded-lg bg-white dark:bg-[#2b2b2b] border border-[#e5e5e5] dark:border-[#383838] space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div>
            <h3 className="text-xs font-semibold">Библиотека голосовых фраз (UserData/Sounds/)</h3>
            <p className="text-[11px] text-neutral-500 dark:text-neutral-400">
              Авторесэмплинг WAV в 8 кГц · 16-бит · моно · Параллельное воспроизведение на нескольких модемах
            </p>
          </div>
          <div className="flex items-center gap-2">
            <input
              type="text"
              value={newWavName}
              onChange={(e) => setNewWavName(e.target.value)}
              placeholder="Имя новой фразы.wav"
              className="w-44 px-2.5 py-1.5 text-xs font-mono rounded-md bg-[#f3f3f3] dark:bg-[#1c1c1c] border border-[#e5e5e5] dark:border-[#383838]"
            />
            <button
              type="button"
              onClick={() => {
                if (newWavName.trim()) {
                  addWavPhrase(newWavName.trim());
                  setNewWavName('');
                }
              }}
              className="inline-flex items-center gap-1 px-3 py-1.5 rounded-md text-xs font-medium bg-[#0078d4] hover:bg-[#1084d8] text-white whitespace-nowrap"
            >
              <Plus className="w-3.5 h-3.5" /> Записать / Импорт
            </button>
          </div>
        </div>

        <div className="grid grid-cols-1 sm:grid-cols-3 gap-2">
          {wavPhrases.map((w) => (
            <div
              key={w.id}
              className="p-3 rounded-md bg-[#f3f3f3] dark:bg-[#242424] border border-[#e5e5e5] dark:border-[#383838] flex items-center justify-between gap-2 text-xs"
            >
              <div className="min-w-0">
                <div className="font-mono font-medium truncate">{w.fileName}</div>
                <div className="text-[11px] text-neutral-500 dark:text-neutral-400 tabular-nums">
                  {w.durationSec}с · {w.sizeKb} КБ
                </div>
              </div>
              <div className="flex items-center gap-1 shrink-0">
                <button
                  type="button"
                  onClick={() => playWavInCall(w.fileName)}
                  title="Воспроизвести в линию"
                  className="p-1.5 rounded bg-[#0078d4] text-white hover:bg-[#1084d8]"
                >
                  <Play className="w-3 h-3" />
                </button>
                <button
                  type="button"
                  onClick={() => deleteWavPhrase(w.id)}
                  aria-label="Удалить фразу"
                  className="p-1.5 rounded text-neutral-500 hover:text-rose-500"
                >
                  <Trash2 className="w-3.5 h-3.5" />
                </button>
              </div>
            </div>
          ))}
        </div>
      </div>
    </div>
  );
}
