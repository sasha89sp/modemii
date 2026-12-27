import type { ScenarioStepDto } from '../types/models';

export interface ScenarioTemplateOption {
  id: string;
  label: string;
  hint: string;
}

export interface ScenarioTemplateGroup {
  group: string;
  items: ScenarioTemplateOption[];
}

export const SCENARIO_TEMPLATE_GROUPS: ScenarioTemplateGroup[] = [
  {
    group: 'Баланс и проверки',
    items: [
      {
        id: 'bal_mts_100',
        label: 'Баланс МТС (*100# · SMS 20с)',
        hint: 'Проверка баланса с ожиданием ответной SMS до 20 секунд',
      },
      {
        id: 'bal_check_pair',
        label: 'Баланс до → пауза → Баланс после',
        hint: 'Две проверки баланса для сверки разницы',
      },
      {
        id: 'bal_call_bal',
        label: 'Баланс → Звонок 15с → Баланс',
        hint: 'Проверка баланса до, тестовый звонок 0890 на 15с и сверка после',
      },
      {
        id: 'bal_sms_bal',
        label: 'Баланс → SMS → Баланс',
        hint: 'Проверка списания за отправку SMS',
      },
      {
        id: 'num_and_bal',
        label: 'Мой номер (*111*0887#) + Баланс',
        hint: 'Определение номера SIM и следом проверка баланса',
      },
      {
        id: 'bal_packages',
        label: 'Остатки пакетов (*102#)',
        hint: 'USSD-запрос остатков минут, SMS и трафика',
      },
    ],
  },
  {
    group: 'Звонки / 0890 / IVR',
    items: [
      {
        id: 'unlock_0890_auto',
        label: '0890 авторазблок (2 ветки + SMS 35с)',
        hint: 'Ветка 1 (da.wav) → ожидание SMS 35с → ветка 2 (mob.wav, da.wav)',
      },
      {
        id: 'call_0890_1step',
        label: 'Звонок 0890 · 1 фраза (по тишине)',
        hint: 'Дозвон на 0890 и проигрывание da.wav после паузы бота',
      },
      {
        id: 'call_0890_2step',
        label: 'Звонок 0890 · 2 фразы (по тишине)',
        hint: 'Дозвон на 0890 и последовательная отправка mob.wav → da.wav',
      },
      {
        id: 'call_test_15',
        label: 'Короткий тест-звонок (15с)',
        hint: 'Обычный исходящий звонок 15с с контролем ответа и отбоя',
      },
      {
        id: 'call_test_60',
        label: 'Длинный звонок с проверкой баланса (60с)',
        hint: 'Баланс до → звонок 60с → пауза 5с → баланс после',
      },
      {
        id: 'call_dtmf_menu',
        label: 'Звонок + DTMF-набор (12#)',
        hint: 'Исходящий звонок и отправка тонового кода 12#',
      },
    ],
  },
  {
    group: 'SMS, контакты и сервис',
    items: [
      {
        id: 'sms_single',
        label: 'Отправить тестовую SMS',
        hint: 'Шаг отправки SMS с указанием получателя и текста',
      },
      {
        id: 'sms_check_min_bal',
        label: 'SMS с защитой по мин. балансу (5 ₽)',
        hint: 'Проверка баланса и отправка SMS только при балансе ≥ 5 ₽',
      },
      {
        id: 'ussd_expenses',
        label: 'Мои расходы (*152#)',
        hint: 'Запрос детализации последних расходов через USSD',
      },
      {
        id: 'contact_save_sim',
        label: 'Сохранить контакт на SIM',
        hint: 'Добавление служебного контакта в память SIM и SQLite',
      },
      {
        id: 'pause_10s',
        label: 'Пауза 10 секунд',
        hint: 'Технологическая задержка между действиями',
      },
    ],
  },
];

export function buildScenarioTemplateSteps(
  templateId: string,
): { label: string; steps: ScenarioStepDto[] } | null {
  const ts = Date.now();
  const mk = (
    idx: number,
    stepType: string,
    param1: string,
    param2: string,
    param3: string,
    note: string,
  ): ScenarioStepDto => ({
    id: `st_${ts}_${idx}`,
    stepType,
    param1,
    param2,
    param3,
    enabled: true,
    note,
  });

  switch (templateId) {
    case 'bal_mts_100':
      return {
        label: 'Баланс МТС (*100#)',
        steps: [mk(1, 'Баланс', '*100#', '20', '', 'Баланс МТС')],
      };
    case 'bal_check_pair':
      return {
        label: 'Баланс до → после',
        steps: [
          mk(1, 'Баланс', '*100#', '20', '', 'Баланс до'),
          mk(2, 'Пауза (с)', '3', '', '', ''),
          mk(3, 'Баланс', '*100#', '20', '', 'Баланс после'),
        ],
      };
    case 'bal_call_bal':
      return {
        label: 'Баланс → Звонок 15с → Баланс',
        steps: [
          mk(1, 'Баланс', '*100#', '20', '', 'Баланс до'),
          mk(2, 'Пауза (с)', '2', '', '', ''),
          mk(3, 'Звонок+WAV/DTMF', '0890', '15', '', 'Тест. звонок'),
          mk(4, 'Пауза (с)', '3', '', '', ''),
          mk(5, 'Баланс', '*100#', '20', '', 'Баланс после'),
        ],
      };
    case 'bal_sms_bal':
      return {
        label: 'Баланс → SMS → Баланс',
        steps: [
          mk(1, 'Баланс', '*100#', '20', '', 'Баланс до'),
          mk(2, 'Отпр. SMS', '+7', 'Тест', '', 'Тест. SMS'),
          mk(3, 'Пауза (с)', '5', '', '', ''),
          mk(4, 'Баланс', '*100#', '20', '', 'Баланс после'),
        ],
      };
    case 'num_and_bal':
      return {
        label: 'Мой номер + Баланс',
        steps: [
          mk(1, 'Номер USSD', '*111*0887#', 'DCS 15', '', 'Мой номер'),
          mk(2, 'Пауза (с)', '2', '', '', ''),
          mk(3, 'Баланс', '*100#', '20', '', 'Баланс'),
        ],
      };
    case 'bal_packages':
      return {
        label: 'Остатки пакетов (*102#)',
        steps: [mk(1, 'Произв. USSD', '*102#', 'DCS 15', '', 'Остатки пакетов')],
      };
    case 'unlock_0890_auto':
      return {
        label: '0890 авторазблок',
        steps: [
          mk(
            1,
            'Звонок+WAV/DTMF',
            '0890',
            '120',
            'vad:da.wav || sms:35 | vad:mob.wav,vad:da.wav',
            '0890 авторазблок',
          ),
        ],
      };
    case 'call_0890_1step':
      return {
        label: '0890 · 1 фраза (VAD)',
        steps: [mk(1, 'Звонок+WAV/DTMF', '0890', '90', 'vad:da.wav', '0890 · 1 фраза')],
      };
    case 'call_0890_2step':
      return {
        label: '0890 · 2 фразы (VAD)',
        steps: [
          mk(1, 'Звонок+WAV/DTMF', '0890', '120', 'vad:mob.wav,vad:da.wav', '0890 · 2 фразы'),
        ],
      };
    case 'call_test_15':
      return {
        label: 'Тест-звонок 15с',
        steps: [mk(1, 'Звонок+WAV/DTMF', '0890', '15', '', 'Тест-звонок 15с')],
      };
    case 'call_test_60':
      return {
        label: 'Баланс → Звонок 60с → Баланс',
        steps: [
          mk(1, 'Баланс', '*100#', '20', '', 'Баланс до'),
          mk(2, 'Звонок+WAV/DTMF', '0890', '60', '', 'Звонок 60с'),
          mk(3, 'Пауза (с)', '5', '', '', ''),
          mk(4, 'Баланс', '*100#', '20', '', 'Баланс после'),
        ],
      };
    case 'call_dtmf_menu':
      return {
        label: 'Звонок + DTMF 12#',
        steps: [
          mk(1, 'Звонок+WAV/DTMF', '0890', '45', '', 'Вход в IVR'),
          mk(2, 'DTMF', '12#', '', '', 'Выбор пункта'),
        ],
      };
    case 'sms_single':
      return {
        label: 'Тестовая SMS',
        steps: [mk(1, 'Отпр. SMS', '+7', 'Тестовое сообщение', '', 'Отправка SMS')],
      };
    case 'sms_check_min_bal':
      return {
        label: 'SMS (порог ≥ 5 ₽)',
        steps: [
          mk(1, 'Баланс', '*100#', '20', '', 'Проверка баланса'),
          mk(2, 'Отпр. SMS', '+7', 'Проверка связи', '5', 'SMS если ≥ 5 ₽'),
        ],
      };
    case 'ussd_expenses':
      return {
        label: 'Мои расходы (*152#)',
        steps: [mk(1, 'Произв. USSD', '*152#', 'DCS 15', '', 'Мои расходы')],
      };
    case 'contact_save_sim':
      return {
        label: 'Контакт на SIM',
        steps: [mk(1, 'Контакт', 'МТС', '0890', 'SIM', 'Контакт на SIM')],
      };
    case 'pause_10s':
      return {
        label: 'Пауза 10с',
        steps: [mk(1, 'Пауза (с)', '10', '', '', 'Пауза 10с')],
      };
    default:
      return null;
  }
}
