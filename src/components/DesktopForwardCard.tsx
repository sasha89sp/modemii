import { useEffect, useRef, useState } from 'react';
import { activityLogger } from '../api/activityLogger';
import { tauriBridge } from '../api/tauriBridge';
import type { DesktopForwardConfigDto } from '../types/models';

interface DesktopForwardCardProps {
  onNotify: (msg: string, variant?: 'cyan' | 'emerald' | 'amber' | 'rose') => void;
}

const DEFAULT_CFG: DesktopForwardConfigDto = {
  enabled: false,
  mode: 'telegram_deeplink',
  target: '',
  exeFilter: 'Telegram.exe',
  titleFilter: '',
  browserTabIndex: 0,
  autoSend: false,
  template: '[{modem}] {sender}: {text}',
  contentMode: 'full_text',
  senderFilterMode: 'ignore',
  senderFilterList: '',
  delayMs: 600,
  lastStatus: '',
};

export function DesktopForwardCard({ onNotify }: DesktopForwardCardProps) {
  const [cfg, setCfg] = useState<DesktopForwardConfigDto>(DEFAULT_CFG);
  const [busy, setBusy] = useState(false);

  const cfgRef = useRef<DesktopForwardConfigDto>(DEFAULT_CFG);
  const timerRef = useRef<number | null>(null);
  const seqRef = useRef(0);

  const refreshConfig = async () => {
    try {
      const res = await tauriBridge.smsForwardGetConfig();
      if (res.data) {
        const loaded = { ...DEFAULT_CFG, ...res.data };
        cfgRef.current = loaded;
        setCfg(loaded);
      }
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      activityLogger.log('WARN', 'DesktopForward', `Не удалось загрузить настройки пересылки без бота: ${msg}`, {
        errorCode: 'DESKTOP_FWD_LOAD_ERR',
      });
    }
  };

  useEffect(() => {
    void refreshConfig();
    return () => {
      if (timerRef.current !== null) {
        window.clearTimeout(timerRef.current);
      }
    };
  }, []);

  const persistCfgQuiet = async (next: DesktopForwardConfigDto) => {
    const seq = ++seqRef.current;
    try {
      const res = await tauriBridge.smsForwardSaveConfig(next);
      if (seq === seqRef.current) {
        const merged = { ...cfgRef.current, lastStatus: res.data.lastStatus };
        cfgRef.current = merged;
        setCfg(merged);
      }
    } catch (err) {
      onNotify(err instanceof Error ? err.message : 'Ошибка сохранения автопересылки', 'rose');
    }
  };

  const updateCfg = (next: DesktopForwardConfigDto, immediate = false) => {
    cfgRef.current = next;
    setCfg(next);
    if (timerRef.current !== null) {
      window.clearTimeout(timerRef.current);
      timerRef.current = null;
    }
    if (immediate) {
      void persistCfgQuiet(next);
    } else {
      timerRef.current = window.setTimeout(() => {
        timerRef.current = null;
        void persistCfgQuiet(cfgRef.current);
      }, 400);
    }
  };

  const flushCfg = () => {
    if (timerRef.current !== null) {
      window.clearTimeout(timerRef.current);
      timerRef.current = null;
      void persistCfgQuiet(cfgRef.current);
    }
  };

  const runTest = async () => {
    flushCfg();
    setBusy(true);
    try {
      const res = await tauriBridge.smsForwardTest(cfgRef.current);
      onNotify(res.message, 'cyan');
      window.setTimeout(() => {
        void refreshConfig();
      }, 1500);
    } catch (err) {
      onNotify(err instanceof Error ? err.message : 'Ошибка тестовой отправки', 'rose');
    } finally {
      setBusy(false);
    }
  };

  const applyPreset = (exeFilter: string, titleFilter: string, browserTabIndex: number, label: string) => {
    const next: DesktopForwardConfigDto = {
      ...cfgRef.current,
      mode: 'window_match',
      exeFilter,
      titleFilter,
      browserTabIndex,
    };
    updateCfg(next, true);
    onNotify(`Подставлен и сохранён пресет окна: ${label}`, 'cyan');
  };

  const modeReady =
    cfg.enabled &&
    (cfg.mode === 'clipboard_only' ||
      (cfg.mode === 'telegram_deeplink' && Boolean(cfg.target.trim())) ||
      (cfg.mode === 'window_match' && Boolean(cfg.exeFilter.trim() || cfg.titleFilter.trim())));

  return (
    <div className="card">
      <div className="card-hdr">
        <div className="row wrap" style={{ gap: 8 }}>
          <span className="card-title">8б. Автопересылка без бота (Буфер / Telegram Desktop / Firefox)</span>
          <span className={`pill ${modeReady ? 'pill-emerald' : 'pill-slate'}`}>
            {modeReady ? 'Активно' : 'Выкл / не настроено'}
          </span>
          <span className="pill pill-emerald">Автосохранение</span>
        </div>
        <div className="row wrap" style={{ gap: 6 }}>
          <button className="btn btn-xs" disabled={busy} onClick={() => void runTest()}>
            Тест отправки
          </button>
        </div>
      </div>

      <div className="card-body flush">
        <table className="prop-table">
          <tbody>
            <tr>
              <td className="p-label">
                Включить автопересылку (Windows)
                <span className="p-hint">
                  FIFO-очередь после записи SMS в SQLite (защита от дублей в sms_forward_log)
                </span>
              </td>
              <td className="p-ctrl">
                <button
                  className={`switch ${cfg.enabled ? 'on' : ''}`}
                  onClick={() => updateCfg({ ...cfg, enabled: !cfg.enabled }, true)}
                  aria-label="Включить автопересылку без бота"
                />
              </td>
            </tr>

            <tr>
              <td className="p-label">Режим доставки</td>
              <td className="p-ctrl">
                <select
                  className="select"
                  value={cfg.mode}
                  onChange={(e) =>
                    updateCfg({ ...cfg, mode: e.target.value as DesktopForwardConfigDto['mode'] }, true)
                  }
                >
                  <option value="telegram_deeplink">Telegram Desktop по @username или телефону (tg://)</option>
                  <option value="window_match">Окно приложения / закреплённая вкладка Firefox</option>
                  <option value="clipboard_only">Только копировать в буфер обмена</option>
                </select>
              </td>
            </tr>

            {cfg.mode === 'telegram_deeplink' && (
              <tr>
                <td className="p-label">
                  Получатель Telegram
                  <span className="p-hint">@username или номер телефона (+79991234567)</span>
                </td>
                <td className="p-ctrl">
                  <input
                    className="input mono"
                    value={cfg.target}
                    onChange={(e) => updateCfg({ ...cfg, target: e.target.value }, false)}
                    onBlur={flushCfg}
                    placeholder="@my_chat или +79991234567"
                  />
                </td>
              </tr>
            )}

            {cfg.mode === 'window_match' && (
              <>
                <tr>
                  <td className="p-label">
                    Быстрые пресеты окна
                    <span className="p-hint">Перед вставкой проверяется активный процесс и заголовок окна</span>
                  </td>
                  <td className="p-ctrl">
                    <div className="row wrap" style={{ gap: 6 }}>
                      <button
                        type="button"
                        className="btn btn-xs"
                        onClick={() => applyPreset('Telegram.exe', '', 0, 'Telegram Desktop')}
                      >
                        Telegram.exe
                      </button>
                      <button
                        type="button"
                        className="btn btn-xs"
                        onClick={() => applyPreset('firefox.exe', 'WhatsApp', 1, 'WhatsApp · Firefox')}
                      >
                        WhatsApp · Firefox
                      </button>
                      <button
                        type="button"
                        className="btn btn-xs"
                        onClick={() => applyPreset('firefox.exe', 'MAX', 2, 'MAX · Firefox')}
                      >
                        MAX · Firefox
                      </button>
                    </div>
                  </td>
                </tr>
                <tr>
                  <td className="p-label">
                    Процесс / заголовок / вкладка
                    <span className="p-hint">Вкладка 1–8 (Ctrl+N) для закреплённых вкладок Firefox; 0 = не переключать</span>
                  </td>
                  <td className="p-ctrl">
                    <div className="row wrap" style={{ gap: 6 }}>
                      <input
                        className="input mono"
                        style={{ flex: '1 1 120px', minWidth: 0 }}
                        value={cfg.exeFilter}
                        onChange={(e) => updateCfg({ ...cfg, exeFilter: e.target.value }, false)}
                        onBlur={flushCfg}
                        placeholder="Telegram.exe"
                      />
                      <input
                        className="input"
                        style={{ flex: '1 1 110px', minWidth: 0 }}
                        value={cfg.titleFilter}
                        onChange={(e) => updateCfg({ ...cfg, titleFilter: e.target.value }, false)}
                        onBlur={flushCfg}
                        placeholder="Заголовок (WhatsApp / MAX)"
                      />
                      <input
                        type="number"
                        min={0}
                        max={8}
                        className="input mono"
                        style={{ width: 64 }}
                        value={cfg.browserTabIndex}
                        onChange={(e) =>
                          updateCfg(
                            {
                              ...cfg,
                              browserTabIndex: Math.max(0, Math.min(8, Number(e.target.value) || 0)),
                            },
                            false,
                          )
                        }
                        onBlur={flushCfg}
                        title="Номер закреплённой вкладки Firefox (1–8)"
                      />
                    </div>
                  </td>
                </tr>
              </>
            )}

            <tr>
              <td className="p-label">
                Что отправлять
                <span className="p-hint">По умолчанию весь текст SMS (меньше риска ошибиться с кодом)</span>
              </td>
              <td className="p-ctrl">
                <select
                  className="select"
                  value={cfg.contentMode}
                  onChange={(e) =>
                    updateCfg(
                      { ...cfg, contentMode: e.target.value as DesktopForwardConfigDto['contentMode'] },
                      true,
                    )
                  }
                >
                  <option value="full_text">Весь текст SMS (по шаблону)</option>
                  <option value="otp_only">Только код (4–8 цифр, иначе весь текст)</option>
                </select>
              </td>
            </tr>

            <tr>
              <td className="p-label">
                Шаблон сообщения
                <span className="p-hint">Переменные: {'{modem}'}, {'{sender}'}, {'{text}'}, {'{time}'}</span>
              </td>
              <td className="p-ctrl">
                <input
                  className="input mono"
                  value={cfg.template}
                  onChange={(e) => updateCfg({ ...cfg, template: e.target.value }, false)}
                  onBlur={flushCfg}
                  placeholder="[{modem}] {sender}: {text}"
                />
              </td>
            </tr>

            <tr>
              <td className="p-label">
                Фильтр отправителей
                <span className="p-hint">Через запятую; пусто = пересылать все SMS</span>
              </td>
              <td className="p-ctrl">
                <div className="row wrap" style={{ gap: 6 }}>
                  <select
                    className="select"
                    style={{ flex: '0 1 160px', minWidth: 0 }}
                    value={cfg.senderFilterMode}
                    onChange={(e) =>
                      updateCfg(
                        {
                          ...cfg,
                          senderFilterMode: e.target.value as DesktopForwardConfigDto['senderFilterMode'],
                        },
                        true,
                      )
                    }
                  >
                    <option value="ignore">Игнорировать список</option>
                    <option value="only">Только указанные</option>
                  </select>
                  <input
                    className="input"
                    style={{ flex: '1 1 150px', minWidth: 0 }}
                    value={cfg.senderFilterList}
                    onChange={(e) => updateCfg({ ...cfg, senderFilterList: e.target.value }, false)}
                    onBlur={flushCfg}
                    placeholder="Напр.: 900, MTC, Tinkoff"
                  />
                </div>
              </td>
            </tr>

            {cfg.mode !== 'clipboard_only' && (
              <>
                <tr>
                  <td className="p-label">
                    Отправлять сразу (Enter)
                    <span className="p-hint">Выкл. = вставляет как черновик; вставка Ctrl+V работает на RU и EN раскладке</span>
                  </td>
                  <td className="p-ctrl">
                    <button
                      className={`switch ${cfg.autoSend ? 'on' : ''}`}
                      onClick={() => updateCfg({ ...cfg, autoSend: !cfg.autoSend }, true)}
                      aria-label="Отправлять сразу (Enter)"
                    />
                  </td>
                </tr>
                <tr>
                  <td className="p-label">
                    Задержка перед вставкой (мс)
                    <span className="p-hint">Время на открытие чата / активацию окна (по умолчанию 600 мс)</span>
                  </td>
                  <td className="p-ctrl">
                    <input
                      type="number"
                      min={100}
                      max={5000}
                      step={50}
                      className="input mono"
                      style={{ width: 100 }}
                      value={cfg.delayMs}
                      onChange={(e) =>
                        updateCfg(
                          {
                            ...cfg,
                            delayMs: Math.max(100, Math.min(5000, Number(e.target.value) || 600)),
                          },
                          false,
                        )
                      }
                      onBlur={flushCfg}
                    />
                  </td>
                </tr>
              </>
            )}

            <tr>
              <td className="p-label">Статус последней доставки</td>
              <td className="p-ctrl mono" style={{ fontSize: 11.5, color: 'var(--text-muted)', overflowWrap: 'anywhere' }}>
                {cfg.lastStatus || 'Пока не выполнялась'}
              </td>
            </tr>
          </tbody>
        </table>
      </div>
    </div>
  );
}
