/** Sample texts, so a first try needs no typing. */
import { msg } from '@lingui/core/macro';
import type { MessageDescriptor } from '@lingui/core';

export interface Sample {
  id: string;
  label: MessageDescriptor;
  text: string;
}

export const SAMPLES: Sample[] = [
  {
    id: 'order',
    label: msg`An order update`,
    text: 'Your order has shipped and will arrive on Friday.',
  },
  {
    id: 'spanish',
    label: msg`A Spanish greeting`,
    text: '¡Hola! Te damos la bienvenida. ¿En qué puedo ayudarte hoy?',
  },
  {
    id: 'hindi',
    label: msg`A Hindi greeting`,
    text: 'नमस्ते! आपका स्वागत है। आज मैं आपकी क्या मदद कर सकता हूँ?',
  },
  {
    id: 'japanese',
    label: msg`A Japanese greeting`,
    text: 'こんにちは、ようこそ。今日はどのようなご用件でしょうか。',
  },
  {
    id: 'long',
    label: msg`A long message`,
    text:
      'Thank you for calling. Your appointment is confirmed for Tuesday at half past ten in the morning. ' +
      'Please bring your reference number and arrive ten minutes early. If you need to change the time, ' +
      'reply to the message we sent you, or call us between nine and six on any working day. ' +
      'We look forward to seeing you.',
  },
];
