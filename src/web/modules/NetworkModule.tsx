import { useState } from 'react';
import { KeyRound, RefreshCw, RotateCcw, Usb, Wifi, WifiOff } from 'lucide-react';
import { useStudio } from '../store';
import type { NetworkMode, UsbComposition } from '../types';

const NET_MODES: { value: NetworkMode; label: string }[] = [
  { value: 'auto', label: 'Авто 2G/3G CS+PS' },
  { value: '3g_pref', label: 'Приоритет 3G' },
  { value: '3g_only', label: 'Только 3G' },
  { value: '2g_only', label: 'Только 2G GSM' },
];

const USB_MODES: { value: UsbComposition; label: string }[] = [
  { value: 'modem_only', label: 'Только модем (0)' },
  { value: 'modem_sd', label: 'Модем + SD (256)' },
  { value: 'factory', label: 'Заводской (255)' },
];

export function NetworkModule() {
  const {
    activeModem: m,
    netMode,
    setNetMode,
    usbComp,
    setUsbComp,
    rasConnected,
    rasProfile,
    setRasProfile,
    toggleRas,
    sendNckUnlock,
    rebootActiveModem,
    settings,
  } = useStudio();

  const [nckInput, setNckInput] = useState('');

  return (
    <div className="space-y-4">
      {/* 4-column KPI strip matching Fluent Design */}
      <div className="grid grid-cols-1 sm:grid-cols-2 xl:grid-cols-4 gap-3">
        <div className="p-3.5 rounded-lg bg-white dark:bg-[#2b2b2b] border border-[#e5e5e5] dark:border-[#383838]">
          <div className="text-xs text-neutral-500 dark:text-neutral-400">Модем / Порт</div>
          <div className="text-sm font-semibold mt-1 tabular-nums">
            {m.label} ({m.portAt})
          </div>
          <div className="text-xs text-emerald-600 dark:text-emerald-400 mt-1">
            {m.model} · USB Hotplug
          </div>
        </div>

        <div className="p-3.5 rounded-lg bg-white dark:bg-[#2b2b2b] border border-[#e5e5e5] dark:border-[#383838]">
          <div className="text-xs text-neutral-500 dark:text-neutral-400">Оператор и сеть</div>
          <div className="text-sm font-semibold mt-1">
            {m.operator} {m.mccMnc !== '—' ? `(${m.mccMnc})` : ''}
          </div>
          <div className="text-xs text-[#0078d4] dark:text-sky-400 mt-1">{m.networkType}</div>
        </div>

        <div className="p-3.5 rounded-lg bg-white dark:bg-[#2b2b2b] border border-[#e5e5e5] dark:border-[#383838]">
          <div className="text-xs text-neutral-500 dark:text-neutral-400">Сигнал (AT+CSQ)</div>
          <div className="text-sm font-semibold mt-1 font-mono tabular-nums">
            {m.signalPercent}% ({m.signalDbm} dBm)
          </div>
          <div className="w-full h-1.5 bg-neutral-200 dark:bg-neutral-700 rounded-full mt-2 overflow-hidden">
            <div
              className="h-full bg-emerald-500 rounded-full transition-all duration-200"
              style={{ width: `${m.signalPercent}%` }}
            />
          </div>
        </div>

        <div className="p-3.5 rounded-lg bg-white dark:bg-[#2b2b2b] border border-[#e5e5e5] dark:border-[#383838]">
          <div className="text-xs text-neutral-500 dark:text-neutral-400">Баланс / SIM</div>
          <div className="text-sm font-semibold mt-1 font-mono tabular-nums">{m.balance}</div>
          <div
            className={`text-xs mt-1 ${
              m.simReady ? 'text-emerald-600 dark:text-emerald-400' : 'text-rose-600 dark:text-rose-400'
            }`}
          >
            {m.simReady ? 'SIM готова (READY)' : 'Нет SIM · опрос 60с'}
          </div>
        </div>
      </div>

      {/* Mode & RAS controls */}
      <div className="grid grid-cols-1 lg:grid-cols-2 gap-3">
        <div className="p-4 rounded-lg bg-white dark:bg-[#2b2b2b] border border-[#e5e5e5] dark:border-[#383838] space-y-3">
          <div className="flex items-center justify-between gap-2">
            <h3 className="text-xs font-semibold">Режим сети (AT^SYSCFG)</h3>
            <span className="text-xs text-neutral-500 dark:text-neutral-400 font-mono tabular-nums">
              Опрос: {m.simReady ? `${settings.pollActiveSec}с` : '60с'}
            </span>
          </div>
          <div className="grid grid-cols-2 gap-2">
            {NET_MODES.map((opt) => (
              <button
                key={opt.value}
                type="button"
                onClick={() => setNetMode(opt.value)}
                className={`px-3 py-2 rounded-md text-xs font-medium border transition-colors whitespace-nowrap truncate ${
                  netMode === opt.value
                    ? 'bg-[#0078d4] text-white border-[#0078d4]'
                    : 'bg-transparent border-[#e5e5e5] dark:border-[#383838] hover:bg-neutral-100 dark:hover:bg-[#333333]'
                }`}
              >
                {opt.label}
              </button>
            ))}
          </div>

          <div className="pt-2 border-t border-[#e5e5e5] dark:border-[#383838] space-y-2">
            <div className="flex items-center gap-1.5 text-xs font-semibold">
              <Usb className="w-3.5 h-3.5 text-neutral-500" />
              <span>USB-композиция (AT^U2DIAG)</span>
            </div>
            <div className="grid grid-cols-3 gap-1.5">
              {USB_MODES.map((u) => (
                <button
                  key={u.value}
                  type="button"
                  onClick={() => setUsbComp(u.value)}
                  className={`px-2 py-1.5 rounded-md text-xs border transition-colors truncate ${
                    usbComp === u.value
                      ? 'bg-[#0078d4]/15 text-[#0078d4] dark:text-sky-400 border-[#0078d4]'
                      : 'border-[#e5e5e5] dark:border-[#383838] hover:bg-neutral-100 dark:hover:bg-[#333333]'
                  }`}
                >
                  {u.label}
                </button>
              ))}
            </div>
          </div>
        </div>

        <div className="p-4 rounded-lg bg-white dark:bg-[#2b2b2b] border border-[#e5e5e5] dark:border-[#383838] flex flex-col justify-between gap-3">
          <div className="space-y-2.5">
            <div className="flex items-center justify-between">
              <h3 className="text-xs font-semibold">Мобильный интернет (Windows RAS Dial-Up)</h3>
              <span
                className={`text-xs font-medium ${
                  rasConnected ? 'text-emerald-600 dark:text-emerald-400' : 'text-neutral-500 dark:text-neutral-400'
                }`}
              >
                {rasConnected ? 'Подключено (RAS)' : 'Отключено'}
              </span>
            </div>
            <div className="grid grid-cols-2 gap-2">
              <label className="block text-xs text-neutral-500 dark:text-neutral-400">
                APN
                <input
                  type="text"
                  value={rasProfile.apn}
                  onChange={(e) => setRasProfile((p) => ({ ...p, apn: e.target.value }))}
                  className="mt-1 w-full px-2.5 py-1.5 rounded-md text-xs font-mono bg-[#f3f3f3] dark:bg-[#1c1c1c] border border-[#e5e5e5] dark:border-[#383838] text-neutral-900 dark:text-neutral-100"
                />
              </label>
              <label className="block text-xs text-neutral-500 dark:text-neutral-400">
                Номер дозвона
                <input
                  type="text"
                  value={rasProfile.dialNumber}
                  onChange={(e) => setRasProfile((p) => ({ ...p, dialNumber: e.target.value }))}
                  className="mt-1 w-full px-2.5 py-1.5 rounded-md text-xs font-mono bg-[#f3f3f3] dark:bg-[#1c1c1c] border border-[#e5e5e5] dark:border-[#383838] text-neutral-900 dark:text-neutral-100"
                />
              </label>
            </div>
          </div>

          <div className="flex items-center justify-between pt-2 border-t border-[#e5e5e5] dark:border-[#383838]">
            <span className="text-xs text-neutral-500 dark:text-neutral-400 font-mono">
              RAS порт: {m.portRas} · {settings.baudRate} bps
            </span>
            <button
              type="button"
              onClick={toggleRas}
              className={`inline-flex items-center gap-1.5 px-3.5 py-2 rounded-md text-xs font-medium text-white transition-colors whitespace-nowrap ${
                rasConnected ? 'bg-rose-600 hover:bg-rose-700' : 'bg-[#0078d4] hover:bg-[#1084d8]'
              }`}
            >
              {rasConnected ? <WifiOff className="w-3.5 h-3.5" /> : <Wifi className="w-3.5 h-3.5" />}
              <span>{rasConnected ? 'Отключить интернет' : 'Подключить RAS'}</span>
            </button>
          </div>
        </div>
      </div>

      {/* Hardware Diagnostics & NCK / Reboot */}
      <div className="p-4 rounded-lg bg-white dark:bg-[#2b2b2b] border border-[#e5e5e5] dark:border-[#383838] space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <h3 className="text-xs font-semibold">Аппаратные параметры и сервис модема</h3>
          <span className="text-xs text-neutral-500 dark:text-neutral-400 font-mono">
            PC UI: {m.portAt} · Voice PCM: {m.portAudio} · Modem: {m.portRas}
          </span>
        </div>

        <div className="grid grid-cols-2 sm:grid-cols-4 gap-3 text-xs">
          <div>
            <div className="text-neutral-500 dark:text-neutral-400">IMEI</div>
            <div className="font-mono tabular-nums mt-0.5">{m.imei}</div>
          </div>
          <div>
            <div className="text-neutral-500 dark:text-neutral-400">IMSI</div>
            <div className="font-mono tabular-nums mt-0.5">{m.imsi}</div>
          </div>
          <div>
            <div className="text-neutral-500 dark:text-neutral-400">Прошивка</div>
            <div className="font-mono tabular-nums mt-0.5">{m.firmware}</div>
          </div>
          <div>
            <div className="text-neutral-500 dark:text-neutral-400">AT^CARDLOCK?</div>
            <div className="font-mono mt-0.5">{m.cardlock}</div>
          </div>
        </div>

        <div className="flex flex-wrap items-center justify-between gap-2 pt-3 border-t border-[#e5e5e5] dark:border-[#383838]">
          <div className="flex items-center gap-2">
            <input
              type="text"
              value={nckInput}
              onChange={(e) => setNckInput(e.target.value)}
              placeholder="NCK-код разблокировки (8 цифр)"
              className="w-52 px-2.5 py-1.5 rounded-md text-xs font-mono bg-[#f3f3f3] dark:bg-[#1c1c1c] border border-[#e5e5e5] dark:border-[#383838]"
            />
            <button
              type="button"
              onClick={() => {
                sendNckUnlock(nckInput);
                setNckInput('');
              }}
              className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-md text-xs font-medium border border-[#e5e5e5] dark:border-[#383838] hover:bg-neutral-100 dark:hover:bg-[#333333] whitespace-nowrap"
            >
              <KeyRound className="w-3.5 h-3.5" />
              <span>Разблокировать</span>
            </button>
          </div>
          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={rebootActiveModem}
              className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-md text-xs font-medium border border-[#e5e5e5] dark:border-[#383838] hover:bg-neutral-100 dark:hover:bg-[#333333] whitespace-nowrap"
            >
              <RotateCcw className="w-3.5 h-3.5" />
              <span>Перезагрузить (CFUN=1,1)</span>
            </button>
            <button
              type="button"
              onClick={() => setNetMode(netMode)}
              className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-md text-xs font-medium border border-[#e5e5e5] dark:border-[#383838] hover:bg-neutral-100 dark:hover:bg-[#333333] whitespace-nowrap"
            >
              <RefreshCw className="w-3.5 h-3.5" />
              <span>Опросить</span>
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
