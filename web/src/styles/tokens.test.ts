/**
 * The colours of the tokens meet WCAG 2.2 AA in both themes: 4.5:1 for text,
 * 3:1 for the edges of controls, the focus ring and icons (1.4.3, 1.4.11).
 */
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';

const css = readFileSync(join(__dirname, 'tokens.css'), 'utf8');

function block(selector: string): Map<string, string> {
  const start = css.indexOf(selector);
  expect(start, selector).toBeGreaterThanOrEqual(0);
  const open = css.indexOf('{', start);
  const close = css.indexOf('}', open);
  const values = new Map<string, string>();
  for (const match of css
    .slice(open + 1, close)
    .matchAll(/(--sm-[\w-]+):\s*(#[0-9a-f]{6})\s*;/gi)) {
    values.set(match[1] ?? '', (match[2] ?? '').toLowerCase());
  }
  return values;
}

const light = block(':root {');
const dark = new Map([...light, ...block(":root[data-theme='dark'] {")]);

function luminance(hex: string): number {
  const channel = (offset: number) => {
    const value = parseInt(hex.slice(offset, offset + 2), 16) / 255;
    return value <= 0.04045 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4;
  };
  return 0.2126 * channel(1) + 0.7152 * channel(3) + 0.0722 * channel(5);
}

function contrast(a: string, b: string): number {
  const [high, low] = [luminance(a), luminance(b)].sort((x, y) => y - x) as [number, number];
  return (high + 0.05) / (low + 0.05);
}

const AREAS = [
  'home',
  'speak',
  'listen',
  'talk',
  'activity',
  'usage',
  'services',
  'routes',
  'health',
];
const SERVICES = ['groq', 'gemini', 'deepgram', 'gnani', 'openai', 'sarvam', 'other'];

/** Text pairs: [foreground, background], 4.5:1. */
const TEXT: [string, string][] = [
  ['text', 'page'],
  ['text', 'panel'],
  ['text', 'subtle'],
  ['text-2', 'panel'],
  ['text-2', 'subtle'],
  ['text-muted', 'panel'],
  ['text-muted', 'subtle'],
  ['nav-text', 'panel'],
  ['link', 'panel'],
  ['link', 'subtle'],
  ['link-strong', 'accent-soft'],
  ['ok', 'ok-soft'],
  ['warn', 'warn-soft'],
  ['bad', 'bad-soft'],
  ['danger', 'panel'],
  ['danger', 'danger-soft'],
  ['on-primary', 'primary-to'],
  ['on-primary', 'primary-from'],
  ['hero-text-2', 'hero-to'],
  ...AREAS.map((area): [string, string] => [`${area}-ink`, `${area}-soft`]),
  ...SERVICES.map((service): [string, string] => [service, `${service}-soft`]),
];

/** Shapes: control edges, the focus ring and icons on an area colour, 3:1. */
const SHAPES: [string, string][] = [
  ['field-border', 'panel'],
  ['field-border', 'subtle'],
  ['focus', 'panel'],
  ['focus', 'page'],
  ['dashed', 'panel'],
  ['on-primary', 'home'],
  ['on-primary', 'speak'],
  ['on-primary', 'listen'],
  ['on-primary', 'talk'],
];

describe.each([
  ['light', light],
  ['dark', dark],
])('the %s theme', (_, theme) => {
  const value = (name: string) => {
    const hex = theme.get(`--sm-${name}`);
    expect(hex, name).toBeDefined();
    return hex ?? '#000000';
  };

  it.each(TEXT)('text %s on %s is at least 4.5:1', (fore, back) => {
    expect(contrast(value(fore), value(back))).toBeGreaterThanOrEqual(4.5);
  });

  it.each(SHAPES)('%s on %s is at least 3:1', (fore, back) => {
    expect(contrast(value(fore), value(back))).toBeGreaterThanOrEqual(3);
  });
});

describe('the two copies of the dark theme', () => {
  it('are the same', () => {
    const chosen = css.slice(css.indexOf(":root[data-theme='dark'] {"), css.indexOf('@media'));
    const auto = css.slice(css.indexOf(":root[data-theme='auto'] {"));
    const values = (text: string) =>
      [...text.matchAll(/(--sm-[\w-]+):\s*([^;]+);/g)].map(
        (m) => `${m[1]}=${m[2]?.replace(/\s+/g, ' ')}`,
      );
    expect(values(auto)).toEqual(values(chosen));
  });
});
