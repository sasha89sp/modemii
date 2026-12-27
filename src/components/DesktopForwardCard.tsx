import { useEffect, useState } from 'react';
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

  const refreshConfig = async () => {
    try {
      const res = await tauriBridge.smsForwardGetConfig();
      if (res.data) setCfg({ ...DEFAULT_CFG, ...res.data });
    } catch {
      // ignore preview/init errors
    }
  };

  useEffect(() => {
    void refreshConfig();
  }, []);

  const saveCfg = async (next: DesktopForwardConfigDto = cfg) => {
    setBusy(true);
    try {
      const res = await tauriBridge.smsForwardSaveConfig(next);
      setCfg({ ...DEFAULT_CFG, ...res.data });
      onNotify(res.message, 'emerald');
    } catch (err) {
      onNotify(err instanceof Error ? err.message : 'Ошибка сохранения автопересылки', 'rose');
    } finally {
      setBusy(false);
    }
  };

  const runTest = async () => {
    setBusy(true);
    try {
      const res = await tauriBridge.smsForwardTest(cfg);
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
    setCfg((prev) => ({
      ...prev,
      mode: 'window_match',
      exeFilter,
      titleFilter,
      browserTabIndex,
    }));
    onNotify(`Подставлен пресет окна: ${label} — нажмите «Сохранить»`, 'cyan');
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
        </div>
        <div className="row wrap" style={{ gap: 6 }}>
          <button className="btn btn-xs" disabled={busy} onClick={() => void runTest()}>
            Тест отправки
          </button>
          <button className="btn btn-xs btn-primary" disabled={busy} onClick={() => void saveCfg()}>
            Сохранить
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
                  onClick={() => {
                    const next = { ...cfg, enabled: !cfg.enabled };
                    setCfg(next);
                    void saveCfg(next);
                  }}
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
                    setCfg({ ...cfg, mode: e.target.value as DesktopForwardConfigDto['mode'] })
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
                    onChange={(e) => setCfg({ ...cfg, target: e.target.value })}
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
                        onChange={(e) => setCfg({ ...cfg, exeFilter: e.target.value })}
                        placeholder="Telegram.exe"
                      />
                      <input
                        className="input"
                        style={{ flex: '1 1 110px', minWidth: 0 }}
                        value={cfg.titleFilter}
                        onChange={(e) => setCfg({ ...cfg, titleFilter: e.target.value })}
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
                          setCfg({
                            ...cfg,
                            browserTabIndex: Math.max(0, Math.min(8, Number(e.target.value) || 0)),
                          })
                        }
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
                    setCfg({ ...cfg, contentMode: e.target.value as DesktopForwardConfigDto['contentMode'] })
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
                  onChange={(e) => setCfg({ ...cfg, template: e.target.value })}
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
                      setCfg({
                        ...cfg,
                        senderFilterMode: e.target.value as DesktopForwardConfigDto['senderFilterMode'],
                      })
                    }
                  >
                    <option value="ignore">Игнорировать список</option>
                    <option value="only">Только указанные</option>
                  </select>
                  <input
                    className="input"
                    style={{ flex: '1 1 150px', minWidth: 0 }}
                    value={cfg.senderFilterList}
                    onChange={(e) => setCfg({ ...cfg, senderFilterList: e.target.value })}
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
                      onClick={() => setCfg({ ...cfg, autoSend: !cfg.autoSend })}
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
                        setCfg({
                          ...cfg,
                          delayMs: Math.max(100, Math.min(5000, Number(e.target.value) || 600)),
                        })
                      }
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
