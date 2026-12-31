import { describe, expect, it } from 'vitest';

import { serviceName, serviceOf } from './names';

describe('service names', () => {
  it('names every service the page has a colour for', () => {
    expect(serviceName('groq')).toBe('Groq');
    expect(serviceName('gemini')).toBe('Gemini');
    expect(serviceName('deepgram')).toBe('Deepgram');
    expect(serviceName('gnani')).toBe('Gnani');
    expect(serviceName('openai')).toBe('OpenAI');
    expect(serviceName('sarvam')).toBe('Sarvam');
  });

  it('finds OpenAI from an entry or a target, and not from a server of its format', () => {
    expect(serviceOf('openai/gpt-transcribe')).toBe('openai');
    expect(serviceOf('OpenAI')).toBe('openai');
    expect(serviceOf('openai-backup')).toBe('openai');
    expect(serviceOf('local/whisper-small')).toBeNull();
    expect(serviceOf('openaicompat')).toBeNull();
    expect(serviceOf('openai_compatible')).toBeNull();
    expect(serviceOf('openai-compatible/whisper-small')).toBeNull();
  });

  it('shows an entry it does not know as written', () => {
    expect(serviceName('openai-backup')).toBe('openai-backup');
    expect(serviceName('local')).toBe('local');
  });
});
