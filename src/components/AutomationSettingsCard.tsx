import { useEffect, useState } from 'react';
import { tauriBridge } from '../api/tauriBridge';
import type { AutomationConfigDto, SchedulerConfigDto } from '../types/models';
import { DesktopForwardCard } from './DesktopForwardCard';

interface AutomationSettingsCardProps {
  scenarioNames: string[];
  onNotify: (msg: string, variant?: 'cyan' | 'emerald' | 'amber' | 'rose') => void;
}

export function AutomationSettingsCard({ scenarioNames, onNotify }: AutomationSettingsCardProps) {
  const [autoCfg, setAutoCfg] = useState<AutomationConfigDto>({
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
  });
  const [tgToken, setTgToken] = useState('');
  const [schedCfg, setSchedCfg] = useState<SchedulerConfigDto>({
    enabled: false,
    timeHhmm: '09:00',
    scenarioName: '',
    runOnAllModems: false,
    lastRunDate: '',
  });
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    void tauriBridge
      .automationGetConfig()
      .then((res) => {
        if (Array.isArray(res.data) && res.data.length === 2) {
          setAutoCfg({
            ...res.data[0],
            smsForwardMode: res.data[0].smsForwardMode || 'new_only',
            gatewayUseProxyFallback: res.data[0].gatewayUseProxyFallback ?? true,
          });
          setSchedCfg(res.data[1]);
        }
      })
      .catch(() => {});
  }, []);

  const saveAuto = async (next: AutomationConfigDto = autoCfg, clearToken = false) => {
    setBusy(true);
    try {
      const tokenArg = clearToken ? '' : tgToken.trim() ? tgToken.trim() : null;
      const res = await tauriBridge.automationSaveConfig(next, tokenArg);
      setAutoCfg(res.data);
      if (tgToken.trim() || clearToken) setTgToken('');
      onNotify(res.message, 'emerald');
    } catch (err) {
      onNotify(err instanceof Error ? err.message : 'Ошибка сохранения правил пересылки', 'rose');
    } finally {
      setBusy(false);
    }
  };

  const detectChatId = async () => {
    setBusy(true);
    try {
      const res = await tauriBridge.automationDetectTelegramChatId(tgToken.trim() || null);
      const next = { ...autoCfg, telegramEnabled: true, telegramChatId: res.data };
      setAutoCfg(next);
      onNotify(`${res.message} — нажмите «Сохранить правила»`, 'emerald');
    } catch (err) {
      onNotify(err instanceof Error ? err.message : 'Не удалось определить Chat ID', 'amber');
    } finally {
      setBusy(false);
    }
  };

  const testSend = async () => {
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

  const saveSched = async (next: SchedulerConfigDto = schedCfg) => {
    setBusy(true);
    try {
      const res = await tauriBridge.schedulerSaveConfig(next);
      setSchedCfg(res.data);
      onNotify(res.message, 'emerald');
    } catch (err) {
      onNotify(err instanceof Error ? err.message : 'Ошибка сохранения расписания', 'rose');
    } finally {
      setBusy(false);
    }
  };

  const gatewayReady =
    autoCfg.enabled &&
    autoCfg.forwardSms &&
    autoCfg.telegramEnabled &&
    Boolean(autoCfg.telegramChatId.trim()) &&
    (autoCfg.hasTelegramToken || Boolean(tgToken.trim()));

  return (
    <>
      <div className="card">
        <div className="card-hdr">
          <div className="row wrap" style={{ gap: 8 }}>
            <span className="card-title">8. Автопересылка и SMS-шлюз (Telegram / Webhook)</span>
            <span className={`pill ${gatewayReady ? 'pill-emerald' : 'pill-slate'}`}>
              {gatewayReady ? 'Шлюз готов (авто)' : 'Ожидает настройки'}
            </span>
          </div>
          <div className="row wrap" style={{ gap: 6 }}>
            <button className="btn btn-xs" disabled={busy} onClick={() => void testSend()}>
              Тест отправки
            </button>
            <button className="btn btn-xs btn-primary" disabled={busy} onClick={() => void saveAuto()}>
              Сохранить правила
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
                    onClick={() => {
                      const next = { ...autoCfg, enabled: !autoCfg.enabled };
                      setAutoCfg(next);
                      void saveAuto(next);
                    }}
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
                        onChange={(e) => setAutoCfg({ ...autoCfg, forwardSms: e.target.checked })}
                        style={{ accentColor: 'var(--cyan)' }}
                      />
                      SMS
                    </label>
                    <label className="row" style={{ gap: 5, cursor: 'pointer' }}>
                      <input
                        type="checkbox"
                        checked={autoCfg.forwardMissedCall}
                        onChange={(e) => setAutoCfg({ ...autoCfg, forwardMissedCall: e.target.checked })}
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
                    onChange={(e) => setAutoCfg({ ...autoCfg, smsForwardMode: e.target.value })}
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
                    onChange={(e) => setAutoCfg({ ...autoCfg, senderFilter: e.target.value })}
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
                      onClick={() => setAutoCfg({ ...autoCfg, telegramEnabled: !autoCfg.telegramEnabled })}
                      aria-label="Telegram Bot"
                    />
                    <input
                      className="input mono"
                      style={{ flex: '1 1 110px', minWidth: 0 }}
                      value={autoCfg.telegramChatId}
                      onChange={(e) => setAutoCfg({ ...autoCfg, telegramChatId: e.target.value })}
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
                      setAutoCfg({
                        ...autoCfg,
                        gatewayUseProxyFallback: !(autoCfg.gatewayUseProxyFallback ?? true),
                      })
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
                      onClick={() => setAutoCfg({ ...autoCfg, webhookEnabled: !autoCfg.webhookEnabled })}
                      aria-label="Webhook"
                    />
                    <input
                      className="input mono"
                      style={{ flex: '1 1 160px', minWidth: 0 }}
                      value={autoCfg.webhookUrl}
                      onChange={(e) => setAutoCfg({ ...autoCfg, webhookUrl: e.target.value })}
                      placeholder="https://example.com/hook"
                    />
                  </div>
                </td>
              </tr>
            </tbody>
          </table>
        </div>
      </div>

      <DesktopForwardCard onNotify={onNotify} />

      <div className="card">
        <div className="card-hdr">
          <span className="card-title">9. Планировщик сценариев (ежедневно)</span>
          <button className="btn btn-xs btn-primary" disabled={busy} onClick={() => void saveSched()}>
            Сохранить расписание
          </button>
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
                    onClick={() => {
                      const next = { ...schedCfg, enabled: !schedCfg.enabled };
                      setSchedCfg(next);
                      void saveSched(next);
                    }}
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
                    onChange={(e) => setSchedCfg({ ...schedCfg, timeHhmm: e.target.value })}
                  />
                </td>
              </tr>
              <tr>
                <td className="p-label">Сценарий</td>
                <td className="p-ctrl">
                  <select
                    className="select"
                    value={schedCfg.scenarioName}
                    onChange={(e) => setSchedCfg({ ...schedCfg, scenarioName: e.target.value })}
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
                    onClick={() => setSchedCfg({ ...schedCfg, runOnAllModems: !schedCfg.runOnAllModems })}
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
