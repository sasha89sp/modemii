import { useState } from 'react';
import { Bell, CheckCheck, Copy, RefreshCw, RotateCcw, Search, Send, Trash2 } from 'lucide-react';
import { useStudio } from '../store';
import type { SmsFolder } from '../types';

const FOLDERS: { id: SmsFolder; label: string }[] = [
  { id: 'inbox', label: 'Входящие' },
  { id: 'sent', label: 'Отправленные' },
  { id: 'trash', label: 'Корзина' },
];

export function SmsModule() {
  const {
    smsFolder,
    setSmsFolder,
    smsList,
    tombstoneCount,
    cmtiCount,
    lastSmsSync,
    sendSms,
    syncSmsNow,
    markSmsRead,
    moveSmsFolder,
    deleteSmsForever,
    resolveContactName,
    setIncomingSmsPopup,
    notify,
  } = useStudio();

  const [query, setQuery] = useState('');
  const [selectedIds, setSelectedIds] = useState<number[]>([]);
  const [composeTo, setComposeTo] = useState('');
  const [composeBody, setComposeBody] = useState('');
  const [deliveryReport, setDeliveryReport] = useState(true);

  const unreadCount = smsList.filter((s) => s.folder === 'inbox' && s.unread).length;

  const filtered = smsList.filter((s) => {
    if (s.folder !== smsFolder) return false;
    if (!query.trim()) return true;
    const q = query.toLowerCase();
    return s.sender.toLowerCase().includes(q) || s.body.toLowerCase().includes(q);
  });

  const toggleSelect = (id: number) => {
    setSelectedIds((prev) => (prev.includes(id) ? prev.filter((x) => x !== id) : [...prev, id]));
  };

  return (
    <div className="space-y-4">
      {/* Folders, search & diagnostics bar */}
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex items-center gap-1 p-1 rounded-lg bg-[#e9e9e9] dark:bg-[#242424] border border-[#e5e5e5] dark:border-[#383838]">
          {FOLDERS.map((f) => (
            <button
              key={f.id}
              type="button"
              onClick={() => {
                setSmsFolder(f.id);
                setSelectedIds([]);
              }}
              className={`px-3 py-1.5 text-xs font-medium rounded-md transition-colors whitespace-nowrap ${
                smsFolder === f.id
                  ? 'bg-white dark:bg-[#2b2b2b] text-neutral-900 dark:text-neutral-100 shadow-sm'
                  : 'text-neutral-500 hover:text-neutral-900 dark:hover:text-neutral-200'
              }`}
            >
              {f.label}
              {f.id === 'inbox' && unreadCount > 0 ? ` (${unreadCount})` : ''}
            </button>
          ))}
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <div className="relative">
            <Search className="w-3.5 h-3.5 text-neutral-400 absolute left-2.5 top-1/2 -translate-y-1/2" />
            <input
              type="text"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder="Поиск SMS..."
              className="pl-8 pr-2.5 py-1.5 text-xs rounded-md bg-white dark:bg-[#2b2b2b] border border-[#e5e5e5] dark:border-[#383838] w-44"
            />
          </div>
          <button
            type="button"
            onClick={syncSmsNow}
            className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-md text-xs font-medium border border-[#e5e5e5] dark:border-[#383838] bg-white dark:bg-[#2b2b2b] hover:bg-neutral-100 dark:hover:bg-[#333333] whitespace-nowrap"
          >
            <RefreshCw className="w-3.5 h-3.5" />
            <span>AT+CMGL=4</span>
          </button>
          <button
            type="button"
            onClick={() => setIncomingSmsPopup(true)}
            className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-md text-xs font-medium border border-[#e5e5e5] dark:border-[#383838] bg-white dark:bg-[#2b2b2b] hover:bg-neutral-100 dark:hover:bg-[#333333] whitespace-nowrap"
          >
            <Bell className="w-3.5 h-3.5" />
            <span>Тест уведомления</span>
          </button>
        </div>
      </div>

      {/* Bulk actions when items selected */}
      {selectedIds.length > 0 && (
        <div className="px-3 py-2 rounded-lg bg-[#0078d4]/10 border border-[#0078d4]/40 flex flex-wrap items-center justify-between gap-2 text-xs">
          <span className="font-medium">Выбрано: {selectedIds.length}</span>
          <div className="flex flex-wrap items-center gap-1.5">
            <button
              type="button"
              onClick={() => {
                markSmsRead(selectedIds);
                setSelectedIds([]);
              }}
              className="inline-flex items-center gap-1 px-2.5 py-1 rounded bg-white dark:bg-[#2b2b2b] border border-[#e5e5e5] dark:border-[#383838]"
            >
              <CheckCheck className="w-3.5 h-3.5" /> Прочитано
            </button>
            <button
              type="button"
              onClick={() => {
                const txt = smsList
                  .filter((s) => selectedIds.includes(s.id))
                  .map((s) => `${s.sender}: ${s.body}`)
                  .join('\n');
                navigator.clipboard?.writeText(txt);
                notify('Скопировано в буфер обмена');
              }}
              className="inline-flex items-center gap-1 px-2.5 py-1 rounded bg-white dark:bg-[#2b2b2b] border border-[#e5e5e5] dark:border-[#383838]"
            >
              <Copy className="w-3.5 h-3.5" /> Копировать
            </button>
            {smsFolder !== 'trash' ? (
              <button
                type="button"
                onClick={() => {
                  moveSmsFolder(selectedIds, 'trash');
                  setSelectedIds([]);
                }}
                className="inline-flex items-center gap-1 px-2.5 py-1 rounded bg-white dark:bg-[#2b2b2b] border border-[#e5e5e5] dark:border-[#383838]"
              >
                <Trash2 className="w-3.5 h-3.5" /> В корзину
              </button>
            ) : (
              <>
                <button
                  type="button"
                  onClick={() => {
                    moveSmsFolder(selectedIds, 'inbox');
                    setSelectedIds([]);
                  }}
                  className="inline-flex items-center gap-1 px-2.5 py-1 rounded bg-white dark:bg-[#2b2b2b] border border-[#e5e5e5] dark:border-[#383838]"
                >
                  <RotateCcw className="w-3.5 h-3.5" /> Восстановить
                </button>
                <button
                  type="button"
                  onClick={() => {
                    deleteSmsForever(selectedIds);
                    setSelectedIds([]);
                  }}
                  className="inline-flex items-center gap-1 px-2.5 py-1 rounded bg-rose-600 text-white"
                >
                  <Trash2 className="w-3.5 h-3.5" /> Удалить навсегда
                </button>
              </>
            )}
          </div>
        </div>
      )}

      {/* Main split: Message list + Compose panel */}
      <div className="grid grid-cols-1 lg:grid-cols-3 gap-3">
        <div className="lg:col-span-2 space-y-2">
          {filtered.length === 0 ? (
            <div className="p-8 rounded-lg bg-white dark:bg-[#2b2b2b] border border-[#e5e5e5] dark:border-[#383838] text-center text-xs text-neutral-500">
              Сообщений в выбранной папке нет
            </div>
          ) : (
            filtered.map((sms) => {
              const contactName = resolveContactName(sms.sender);
              return (
                <div
                  key={sms.id}
                  className="p-3.5 rounded-lg bg-white dark:bg-[#2b2b2b] border border-[#e5e5e5] dark:border-[#383838] flex items-start gap-3"
                >
                  <input
                    type="checkbox"
                    checked={selectedIds.includes(sms.id)}
                    onChange={() => toggleSelect(sms.id)}
                    className="mt-0.5 rounded accent-[#0078d4]"
                  />
                  <div className="flex-1 min-w-0">
                    <div className="flex items-center justify-between gap-2 text-xs">
                      <div className="font-semibold truncate">
                        {sms.unread ? '● ' : ''}
                        {contactName ? `${contactName} (${sms.sender})` : sms.sender}
                      </div>
                      <div className="text-[11px] text-neutral-500 dark:text-neutral-400 font-mono tabular-nums shrink-0">
                        {sms.coding}
                        {sms.multipart ? ` · ${sms.multipart}` : ''}
                        {sms.deliveryReport ? ' · +CDS' : ''} · {sms.time}
                      </div>
                    </div>
                    <p className="text-xs text-neutral-700 dark:text-neutral-300 mt-1 leading-relaxed">{sms.body}</p>
                  </div>
                </div>
              );
            })
          )}
        </div>

        {/* Compose & PDU Diagnostics */}
        <div className="space-y-3">
          <div className="p-3.5 rounded-lg bg-white dark:bg-[#2b2b2b] border border-[#e5e5e5] dark:border-[#383838] space-y-2.5">
            <h3 className="text-xs font-semibold">Отправить SMS (UCS-2 PDU)</h3>
            <input
              type="text"
              value={composeTo}
              onChange={(e) => setComposeTo(e.target.value)}
              placeholder="Номер получателя (+7...)"
              className="w-full px-2.5 py-1.5 text-xs font-mono rounded-md bg-[#f3f3f3] dark:bg-[#1c1c1c] border border-[#e5e5e5] dark:border-[#383838]"
            />
            <textarea
              rows={3}
              value={composeBody}
              onChange={(e) => setComposeBody(e.target.value)}
              placeholder="Текст сообщения..."
              className="w-full px-2.5 py-1.5 text-xs rounded-md bg-[#f3f3f3] dark:bg-[#1c1c1c] border border-[#e5e5e5] dark:border-[#383838] resize-none"
            />
            <label className="flex items-center gap-2 text-xs text-neutral-600 dark:text-neutral-300 cursor-pointer">
              <input
                type="checkbox"
                checked={deliveryReport}
                onChange={(e) => setDeliveryReport(e.target.checked)}
                className="accent-[#0078d4]"
              />
              <span>Запросить отчёт о доставке (+CDS)</span>
            </label>
            <button
              type="button"
              onClick={() => {
                sendSms(composeTo, composeBody, deliveryReport);
                setComposeBody('');
              }}
              className="w-full inline-flex items-center justify-center gap-1.5 py-2 rounded-md text-xs font-medium bg-[#0078d4] hover:bg-[#1084d8] text-white"
            >
              <Send className="w-3.5 h-3.5" />
              <span>Отправить SMS</span>
            </button>
          </div>

          <div className="p-3.5 rounded-lg bg-white dark:bg-[#2b2b2b] border border-[#e5e5e5] dark:border-[#383838] space-y-1.5 text-xs">
            <div className="font-semibold">Диагностика SMS</div>
            <div className="font-mono text-[11px] text-neutral-500 dark:text-neutral-400">
              AT+CNMI?: 2,1,0,0,0
            </div>
            <div className="font-mono text-[11px] text-neutral-500 dark:text-neutral-400">
              AT+CPMS?: &quot;SM&quot;,4,30
            </div>
            <div className="font-mono text-[11px] text-neutral-500 dark:text-neutral-400 tabular-nums">
              +CMTI событий: {cmtiCount} · Tombstones: {tombstoneCount}
            </div>
            <div className="font-mono text-[11px] text-neutral-500 dark:text-neutral-400 tabular-nums">
              Последняя синхр.: {lastSmsSync}
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}
