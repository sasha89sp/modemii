import { useState } from 'react';
import { Phone, Plus, Search, Trash2 } from 'lucide-react';
import { useStudio } from '../store';

export function ContactsModule() {
  const { contacts, addContact, deleteContact, startOrHangupCall, setActiveTab } = useStudio();
  const [search, setSearch] = useState('');
  const [name, setName] = useState('');
  const [number, setNumber] = useState('');
  const [storage, setStorage] = useState<'SIM' | 'Локально'>('SIM');

  const filtered = contacts.filter((c) => {
    if (!search.trim()) return true;
    const q = search.toLowerCase();
    return c.name.toLowerCase().includes(q) || c.number.toLowerCase().includes(q);
  });

  return (
    <div className="space-y-4">
      <div className="p-4 rounded-lg bg-white dark:bg-[#2b2b2b] border border-[#e5e5e5] dark:border-[#383838] space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div>
            <h3 className="text-xs font-semibold">Контакты SIM (AT+CPBR / AT+CPBW UCS-2) и локальная книга SQLite</h3>
            <p className="text-[11px] text-neutral-500 dark:text-neutral-400">
              Автоподстановка имён работает в SMS, входящих звонках и истории вызовов
            </p>
          </div>
          <div className="relative">
            <Search className="w-3.5 h-3.5 text-neutral-400 absolute left-2.5 top-1/2 -translate-y-1/2" />
            <input
              type="text"
              value={search}
              onChange={(e) => setSearch(e.target.value)}
              placeholder="Поиск контакта..."
              className="pl-8 pr-2.5 py-1.5 text-xs rounded-md bg-[#f3f3f3] dark:bg-[#1c1c1c] border border-[#e5e5e5] dark:border-[#383838] w-48"
            />
          </div>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <input
            type="text"
            value={name}
            onChange={(e) => setName(e.target.value)}
            placeholder="Имя контакта (поддержка кириллицы UCS-2)"
            className="flex-1 min-w-[160px] px-2.5 py-1.5 text-xs rounded-md bg-[#f3f3f3] dark:bg-[#1c1c1c] border border-[#e5e5e5] dark:border-[#383838]"
          />
          <input
            type="text"
            value={number}
            onChange={(e) => setNumber(e.target.value)}
            placeholder="+7 (918) 000-00-00"
            className="w-44 px-2.5 py-1.5 text-xs font-mono rounded-md bg-[#f3f3f3] dark:bg-[#1c1c1c] border border-[#e5e5e5] dark:border-[#383838]"
          />
          <select
            value={storage}
            onChange={(e) => setStorage(e.target.value as 'SIM' | 'Локально')}
            className="px-2.5 py-1.5 text-xs rounded-md bg-[#f3f3f3] dark:bg-[#1c1c1c] border border-[#e5e5e5] dark:border-[#383838]"
          >
            <option value="SIM">SIM (AT+CPBW)</option>
            <option value="Локально">Локально (SQLite)</option>
          </select>
          <button
            type="button"
            onClick={() => {
              addContact(name, number, storage);
              setName('');
              setNumber('');
            }}
            className="inline-flex items-center gap-1 px-3 py-1.5 rounded-md text-xs font-medium bg-[#0078d4] hover:bg-[#1084d8] text-white whitespace-nowrap"
          >
            <Plus className="w-3.5 h-3.5" /> Добавить
          </button>
        </div>

        <div className="divide-y divide-[#e5e5e5] dark:divide-[#383838] border border-[#e5e5e5] dark:border-[#383838] rounded-md">
          {filtered.length === 0 ? (
            <div className="p-6 text-center text-xs text-neutral-500">Контакты не найдены</div>
          ) : (
            filtered.map((c) => (
              <div key={c.id} className="px-3 py-2.5 flex items-center justify-between gap-2 text-xs">
                <div className="min-w-0">
                  <div className="font-semibold truncate">{c.name}</div>
                  <div className="font-mono text-[11px] text-neutral-500 dark:text-neutral-400">
                    {c.number} · {c.storage}
                  </div>
                </div>
                <div className="flex items-center gap-1.5 shrink-0">
                  <button
                    type="button"
                    onClick={() => {
                      setActiveTab('calls');
                      startOrHangupCall(c.number);
                    }}
                    title="Позвонить"
                    className="p-1.5 rounded border border-[#e5e5e5] dark:border-[#383838] hover:bg-neutral-100 dark:hover:bg-[#333333]"
                  >
                    <Phone className="w-3.5 h-3.5 text-emerald-600 dark:text-emerald-400" />
                  </button>
                  <button
                    type="button"
                    onClick={() => deleteContact(c.id)}
                    aria-label="Удалить контакт"
                    className="p-1.5 rounded text-neutral-400 hover:text-rose-500"
                  >
                    <Trash2 className="w-3.5 h-3.5" />
                  </button>
                </div>
              </div>
            ))
          )}
        </div>
      </div>
    </div>
  );
}
