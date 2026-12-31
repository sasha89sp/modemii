import { useEffect, useRef, useState } from 'react';
import { activityLogger } from '../api/activityLogger';
import { tauriBridge } from '../api/tauriBridge';
import type { AutomationConfigDto, SchedulerConfigDto } from '../types/models';
import { DesktopForwardCard } from './DesktopForwardCard';

interface AutomationSettingsCardProps {
  scenarioNames: string[];
  searchTerms?: string[];
  onNotify: (msg: string, variant?: 'cyan' | 'emerald' | 'amber' | 'rose') => void;
}

const DEFAULT_AUTO: AutomationConfigDto = {
  enabled: false,
  forwardSms: true,
  forwardMissedCall: true,
  telegramEnabled: false,
  telegramChatId: '',
  hasTelegramToken: false,
  webhookEnabled: false,
  webhookUrl: '',
  senderFilter: '',
  smsForwardMode: 'new_only',
  gatewayUseProxyFallback: true,
};

const DEFAULT_SCHED: SchedulerConfigDto = {
  enabled: false,
  timeHhmm: '09:00',
  scenarioName: '',
  runOnAllModems: false,
  lastRunDate: '',
};

export function AutomationSettingsCard({
  scenarioNames,
  searchTerms = [],
  onNotify,
}: AutomationSettingsCardProps) {
  const [autoCfg, setAutoCfg] = useState<AutomationConfigDto>(DEFAULT_AUTO);
  const [tgToken, setTgToken] = useState('');
  const [schedCfg, setSchedCfg] = useState<SchedulerConfigDto>(DEFAULT_SCHED);
  const [busy, setBusy] = useState(false);

  const autoCfgRef = useRef<AutomationConfigDto>(DEFAULT_AUTO);
  const autoTimerRef = useRef<number | null>(null);
  const autoSeqRef = useRef(0);
  const schedSeqRef = useRef(0);

  useEffect(() => {
    void tauriBridge
      .automationGetConfig()
      .then((res) => {
        if (Array.isArray(res.data) && res.data.length === 2) {
          const loadedAuto: AutomationConfigDto = {
            ...res.data[0],
            smsForwardMode: res.data[0].smsForwardMode || 'new_only',
            gatewayUseProxyFallback: res.data[0].gatewayUseProxyFallback ?? true,
          };
          autoCfgRef.current = loadedAuto;
          setAutoCfg(loadedAuto);
          setSchedCfg(res.data[1]);
        }
      })
      .catch((err) => {
        const msg = err instanceof Error ? err.message : String(err);
        activityLogger.log('WARN', 'Automation', `Не удалось загрузить настройки автоматизации: ${msg}`, {
          errorCode: 'AUTOMATION_LOAD_ERR',
        });
      });

    return () => {
      if (autoTimerRef.current !== null) {
        window.clearTimeout(autoTimerRef.current);
      }
    };
  }, []);

  const persistAutoQuiet = async (next: AutomationConfigDto) => {
    const seq = ++autoSeqRef.current;
    try {
      const res = await tauriBridge.automationSaveConfig(next, null);
      if (seq === autoSeqRef.current) {
        const merged = { ...autoCfgRef.current, hasTelegramToken: res.data.hasTelegramToken };
        autoCfgRef.current = merged;
        setAutoCfg(merged);
      }
    } catch (err) {
      onNotify(err instanceof Error ? err.message : 'Ошибка сохранения правил пересылки', 'rose');
    }
  };

  const updateAuto = (next: AutomationConfigDto, immediate = false) => {
    autoCfgRef.current = next;
    setAutoCfg(next);
    if (autoTimerRef.current !== null) {
      window.clearTimeout(autoTimerRef.current);
      autoTimerRef.current = null;
    }
    if (immediate) {
      void persistAutoQuiet(next);
    } else {
      autoTimerRef.current = window.setTimeout(() => {
        autoTimerRef.current = null;
        void persistAutoQuiet(autoCfgRef.current);
      }, 400);
    }
  };

  const flushAuto = () => {
    if (autoTimerRef.current !== null) {
      window.clearTimeout(autoTimerRef.current);
      autoTimerRef.current = null;
      void persistAutoQuiet(autoCfgRef.current);
    }
  };

  const saveTelegramToken = async (next: AutomationConfigDto = autoCfgRef.current, clearToken = false) => {
    setBusy(true);
    const seq = ++autoSeqRef.current;
    if (autoTimerRef.current !== null) {
      window.clearTimeout(autoTimerRef.current);
      autoTimerRef.current = null;
    }
    try {
      const tokenArg = clearToken ? '' : tgToken.trim() ? tgToken.trim() : null;
      const res = await tauriBridge.automationSaveConfig(next, tokenArg);
      if (seq === autoSeqRef.current) {
        autoCfgRef.current = res.data;
        setAutoCfg(res.data);
      }
      if (tgToken.trim() || clearToken) setTgToken('');
      onNotify(res.message, 'emerald');
    } catch (err) {
      onNotify(err instanceof Error ? err.message : 'Ошибка сохранения токена', 'rose');
    } finally {
      setBusy(false);
    }
  };

  const detectChatId = async () => {
    setBusy(true);
    try {
      const res = await tauriBridge.automationDetectTelegramChatId(tgToken.trim() || null);
      const next = { ...autoCfgRef.current, telegramEnabled: true, telegramChatId: res.data };
      autoCfgRef.current = next;
      setAutoCfg(next);
      const saved = await tauriBridge.automationSaveConfig(next, tgToken.trim() ? tgToken.trim() : null);
      autoCfgRef.current = saved.data;
      setAutoCfg(saved.data);
      if (tgToken.trim()) setTgToken('');
      onNotify(res.message, 'emerald');
    } catch (err) {
      onNotify(err instanceof Error ? err.message : 'Не удалось определить Chat ID', 'amber');
    } finally {
      setBusy(false);
    }
  };

  const testSend = async () => {
    flushAuto();
    setBusy(true);
    try {
      const res = await tauriBridge.automationTestSend();
      onNotify(res.message, 'emerald');
    } catch (err) {
      onNotify(err instanceof Error ? err.message : 'Ошибка теста отправки', 'rose');
    } finally {
      setBusy(false);
    }
  };

  const updateSched = (next: SchedulerConfigDto) => {
    setSchedCfg(next);
    const seq = ++schedSeqRef.current;
    void tauriBridge
      .schedulerSaveConfig(next)
      .then((res) => {
        if (seq === schedSeqRef.current) {
          setSchedCfg(res.data);
        }
      })
      .catch((err) => {
        onNotify(err instanceof Error ? err.message : 'Ошибка сохранения расписания', 'rose');
      });
  };

  const gatewayReady =
    autoCfg.enabled &&
    autoCfg.forwardSms &&
    autoCfg.telegramEnabled &&
    Boolean(autoCfg.telegramChatId.trim()) &&
    (autoCfg.hasTelegramToken || Boolean(tgToken.trim()));

  const matchesKeywords = (text: string) => {
    if (!searchTerms.length) return true;
    const hay = text.toLowerCase();
    return searchTerms.every((t) => hay.includes(t));
  };
  const showSec8 = matchesKeywords(
    '8. автопересылка и sms-шлюз telegram webhook bot token chat id события фильтр отправителей режим входящие звонки баланс код otp smsforward',
  );
  const showSec8b = matchesKeywords(
    '8б. автопересылка без бота буфер обмена telegram desktop firefox вкладка deeplink exe фильтр заголовок шаблон задержка',
  );
  const showSec9 = matchesKeywords(
    '9. планировщик сценариев ежедневно автозапуск по расписанию время запуска чч мм сценарий на всех модемах',
  );

  return (
    <>
      <div className="card" style={showSec8 ? undefined : { display: 'none' }}>
        <div className="card-hdr">
          <div className="row wrap" style={{ gap: 8 }}>
            <span className="card-title">8. Автопересылка и SMS-шлюз (Telegram / Webhook)</span>
            <span className={`pill ${gatewayReady ? 'pill-emerald' : 'pill-slate'}`}>
              {gatewayReady ? 'Шлюз готов (авто)' : 'Ожидает настройки'}
            </span>
            <span className="pill pill-emerald">Автосохранение</span>
          </div>
          <div className="row wrap" style={{ gap: 6 }}>
            <button className="btn btn-xs" disabled={busy} onClick={() => void testSend()}>
              Тест отправки
            </button>
          </div>
        </div>
        <div className="card-body flush">
          <table className="prop-table">
            <tbody>
              <tr>
                <td className="p-label">
                  Включить автопересылку событий
                  <span className="p-hint">При подключении модема и новых +CMTI сразу пересылает SMS без вашего участия</span>
                </td>
                <td className="p-ctrl">
                  <button
                    className={`switch ${autoCfg.enabled ? 'on' : ''}`}
                    onClick={() => updateAuto({ ...autoCfg, enabled: !autoCfg.enabled }, true)}
                    aria-label="Включить автопересылку"
                  />
                </td>
              </tr>
              <tr>
                <td className="p-label">События</td>
                <td className="p-ctrl">
                  <div className="row wrap" style={{ gap: 10 }}>
                    <label className="row" style={{ gap: 5, cursor: 'pointer' }}>
                      <input
                        type="checkbox"
                        checked={autoCfg.forwardSms}
                        onChange={(e) => updateAuto({ ...autoCfg, forwardSms: e.target.checked }, true)}
                        style={{ accentColor: 'var(--cyan)' }}
                      />
                      SMS
                    </label>
                    <label className="row" style={{ gap: 5, cursor: 'pointer' }}>
                      <input
                        type="checkbox"
                        checked={autoCfg.forwardMissedCall}
                        onChange={(e) => updateAuto({ ...autoCfg, forwardMissedCall: e.target.checked }, true)}
                        style={{ accentColor: 'var(--cyan)' }}
                      />
                      Входящие / пропущенные
                    </label>
                  </div>
                </td>
              </tr>
              <tr>
                <td className="p-label">
                  Какие SMS отправлять
                  <span className="p-hint">Выбор режима при подключении модема с SIM-картой</span>
                </td>
                <td className="p-ctrl">
                  <select
                    className="select"
                    value={autoCfg.smsForwardMode || 'new_only'}
                    onChange={(e) => updateAuto({ ...autoCfg, smsForwardMode: e.target.value }, true)}
                  >
                    <option value="new_only">Только новые с момента подключения</option>
                    <option value="all_unread">Все непрочитанные на SIM / модеме</option>
                  </select>
                </td>
              </tr>
              <tr>
                <td className="p-label">
                  Фильтр отправителей (через запятую)
                  <span className="p-hint">Пусто = пересылать все</span>
                </td>
                <td className="p-ctrl">
                  <input
                    className="input"
                    value={autoCfg.senderFilter}
                    onChange={(e) => updateAuto({ ...autoCfg, senderFilter: e.target.value }, false)}
                    onBlur={flushAuto}
                    placeholder="Напр.: 900, MTC, Tinkoff"
                  />
                </td>
              </tr>
              <tr>
                <td className="p-label">
                  Telegram Bot
                  <span className="p-hint">
                    Отправьте боту /start и нажмите «Найти Chat ID». Токен в SecretStore ({autoCfg.hasTelegramToken ? 'сохранён' : 'не задан'})
                  </span>
                </td>
                <td className="p-ctrl">
                  <div className="row wrap" style={{ gap: 6 }}>
                    <button
                      className={`switch ${autoCfg.telegramEnabled ? 'on' : ''}`}
                      onClick={() => updateAuto({ ...autoCfg, telegramEnabled: !autoCfg.telegramEnabled }, true)}
                      aria-label="Telegram Bot"
                    />
                    <input
                      className="input mono"
                      style={{ flex: '1 1 110px', minWidth: 0 }}
                      value={autoCfg.telegramChatId}
                      onChange={(e) => updateAuto({ ...autoCfg, telegramChatId: e.target.value }, false)}
                      onBlur={flushAuto}
                      placeholder="Chat ID"
                    />
                    <button
                      type="button"
                      className="btn btn-xs"
                      disabled={busy}
                      onClick={() => void detectChatId()}
                      title="Автоматически определить Chat ID по последнему сообщению боту (/start)"
                    >
                      Найти Chat ID
                    </button>
                    <input
                      type="password"
                      className="input mono"
                      style={{ flex: '1.4 1 150px', minWidth: 0 }}
                      value={tgToken}
                      onChange={(e) => setTgToken(e.target.value)}
                      placeholder={autoCfg.hasTelegramToken ? '•••••• (обновить токен)' : 'Bot Token'}
                    />
                    <button
                      type="button"
                      className="btn btn-xs btn-primary"
                      disabled={busy || !tgToken.trim()}
                      onClick={() => void saveTelegramToken()}
                    >
                      Сохранить токен
                    </button>
                  </div>
                </td>
              </tr>
              <tr>
                <td className="p-label">
                  Откат на локальный SOCKS5h (10808 / 10809)
                  <span className="p-hint">Если api.telegram.org недоступен напрямую — пробует локальный прокси и повторяет очередь</span>
                </td>
                <td className="p-ctrl">
                  <button
                    className={`switch ${autoCfg.gatewayUseProxyFallback ?? true ? 'on' : ''}`}
                    onClick={() =>
                      updateAuto(
                        {
                          ...autoCfg,
                          gatewayUseProxyFallback: !(autoCfg.gatewayUseProxyFallback ?? true),
                        },
                        true,
                      )
                    }
                    aria-label="Откат на локальный SOCKS5h"
                  />
                </td>
              </tr>
              <tr>
                <td className="p-label">
                  Webhook URL (JSON POST)
                  <span className="p-hint">Поддерживается https:// или http://</span>
                </td>
                <td className="p-ctrl">
                  <div className="row wrap" style={{ gap: 6 }}>
                    <button
                      className={`switch ${autoCfg.webhookEnabled ? 'on' : ''}`}
                      onClick={() => updateAuto({ ...autoCfg, webhookEnabled: !autoCfg.webhookEnabled }, true)}
                      aria-label="Webhook"
                    />
                    <input
                      className="input mono"
                      style={{ flex: '1 1 160px', minWidth: 0 }}
                      value={autoCfg.webhookUrl}
                      onChange={(e) => updateAuto({ ...autoCfg, webhookUrl: e.target.value }, false)}
                      onBlur={flushAuto}
                      placeholder="https://example.com/hook"
                    />
                  </div>
                </td>
              </tr>
            </tbody>
          </table>
        </div>
      </div>

      <div style={showSec8b ? undefined : { display: 'none' }}>
        <DesktopForwardCard onNotify={onNotify} />
      </div>

      <div className="card" style={showSec9 ? undefined : { display: 'none' }}>
        <div className="card-hdr">
          <div className="row wrap" style={{ gap: 8 }}>
            <span className="card-title">9. Планировщик сценариев (ежедневно)</span>
            <span className="pill pill-emerald">Автосохранение</span>
          </div>
        </div>
        <div className="card-body flush">
          <table className="prop-table">
            <tbody>
              <tr>
                <td className="p-label">
                  Включить автозапуск по расписанию
                  <span className="p-hint">
                    Последний запуск: {schedCfg.lastRunDate || 'ещё не выполнялся'}
                  </span>
                </td>
                <td className="p-ctrl">
                  <button
                    className={`switch ${schedCfg.enabled ? 'on' : ''}`}
                    onClick={() => updateSched({ ...schedCfg, enabled: !schedCfg.enabled })}
                    aria-label="Планировщик сценариев"
                  />
                </td>
              </tr>
              <tr>
                <td className="p-label">Время запуска (ЧЧ:ММ)</td>
                <td className="p-ctrl">
                  <input
                    type="time"
                    className="input mono"
                    style={{ width: 120 }}
                    value={schedCfg.timeHhmm}
                    onChange={(e) => updateSched({ ...schedCfg, timeHhmm: e.target.value })}
                  />
                </td>
              </tr>
              <tr>
                <td className="p-label">Сценарий</td>
                <td className="p-ctrl">
                  <select
                    className="select"
                    value={schedCfg.scenarioName}
                    onChange={(e) => updateSched({ ...schedCfg, scenarioName: e.target.value })}
                  >
                    <option value="">(Первый / активный сценарий)</option>
                    {scenarioNames.map((n) => (
                      <option key={n} value={n}>{n}</option>
                    ))}
                  </select>
                </td>
              </tr>
              <tr>
                <td className="p-label">Запускать на всех онлайн-модемах</td>
                <td className="p-ctrl">
                  <button
                    className={`switch ${schedCfg.runOnAllModems ? 'on' : ''}`}
                    onClick={() => updateSched({ ...schedCfg, runOnAllModems: !schedCfg.runOnAllModems })}
                    aria-label="На всех модемах"
                  />
                </td>
              </tr>
            </tbody>
          </table>
        </div>
      </div>
    </>
  );
}
