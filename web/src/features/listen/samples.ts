/** Sample clips, recorded for the project's tests (testdata/audio), with what was said. */
import { msg } from '@lingui/core/macro';
import type { MessageDescriptor } from '@lingui/core';

export interface SampleClip {
  id: string;
  label: MessageDescriptor;
  file: string;
  language: 'en' | 'hi' | 'gu';
  said: string;
}

export const SAMPLE_CLIPS: SampleClip[] = [
  {
    id: 'en-weather',
    label: msg`English: the weather in Mumbai`,
    file: '/samples/en-weather.wav',
    language: 'en',
    said: 'What is the weather in Mumbai today?',
  },
  {
    id: 'hi-weather',
    label: msg`Hindi: the weather in Mumbai`,
    file: '/samples/hi-weather.wav',
    language: 'hi',
    said: 'आज मुंबई में मौसम कैसा है?',
  },
  {
    id: 'gu-weather',
    label: msg`Gujarati: the weather in Surat`,
    file: '/samples/gu-weather.wav',
    language: 'gu',
    said: 'આજે સુરતમાં હવામાન કેવું છે?',
  },
];
