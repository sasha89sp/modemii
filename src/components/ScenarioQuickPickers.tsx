import type { ContactDto, UssdPresetDto } from '../types/models';

interface ScenarioQuickPickersProps {
  stepType: string;
  ussdPresets: UssdPresetDto[];
  contacts: ContactDto[];
  onPickUssd: (preset: UssdPresetDto) => void;
  onPickContact: (contact: ContactDto) => void;
}

const USSD_STEP_TYPES = new Set(['Номер USSD', 'Произв. USSD', 'Баланс']);
const CONTACT_STEP_TYPES = new Set(['Звонок+WAV/DTMF', 'Отпр. SMS', 'Контакт']);

export function ScenarioQuickPickers({
  stepType,
  ussdPresets,
  contacts,
  onPickUssd,
  onPickContact,
}: ScenarioQuickPickersProps) {
  const showUssd = USSD_STEP_TYPES.has(stepType);
  const showContact = CONTACT_STEP_TYPES.has(stepType);
  if (!showUssd && !showContact) return null;

  return (
    <div className="row wrap" style={{ gap: 6, flex: '1 1 220px', minWidth: 0 }}>
      {showUssd && (
        <select
          className="select"
          aria-label="Подставить из USSD"
          style={{ flex: '1 1 190px', maxWidth: 320, minWidth: 0, height: 26, fontSize: 11.5 }}
          value=""
          disabled={ussdPresets.length === 0}
          onChange={(e) => {
            const preset = ussdPresets.find((p) => p.id === e.target.value);
            if (preset) onPickUssd(preset);
          }}
        >
          <option value="">
            {ussdPresets.length > 0
              ? `Подставить из USSD (${ussdPresets.length})...`
              : 'Нет сохранённых USSD-команд'}
          </option>
          {ussdPresets.map((p) => (
            <option key={p.id} value={p.id}>
              {p.title ? `${p.title} — ${p.code}` : p.code}
            </option>
          ))}
        </select>
      )}
      {showContact && (
        <select
          className="select"
          aria-label="Подставить из контактов"
          style={{ flex: '1 1 190px', maxWidth: 320, minWidth: 0, height: 26, fontSize: 11.5 }}
          value=""
          disabled={contacts.length === 0}
          onChange={(e) => {
            const contact = contacts.find((c) => c.id === e.target.value);
            if (contact) onPickContact(contact);
          }}
        >
          <option value="">
            {contacts.length > 0
              ? `Подставить из контактов (${contacts.length})...`
              : 'Нет сохранённых контактов'}
          </option>
          {contacts.map((c) => (
            <option key={c.id} value={c.id}>
              {c.name} — {c.phone} ({c.source})
            </option>
          ))}
        </select>
      )}
    </div>
  );
}
