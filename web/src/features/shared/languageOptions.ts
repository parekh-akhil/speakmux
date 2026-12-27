/** The languages of Speak and Listen as options of a list. */
import { languageName } from '../../i18n/format';
import { LANGUAGES } from '../../i18n/languages';
import type { SelectOption } from '../../ui/Select';

/**
 * The languages as options of a list, by their names in the page's
 * language. Those the browser is set to come first, under `yours`.
 */
export function languageOptions(yours: string, all: string): SelectOption[] {
  const mine = [...new Set(navigator.languages.map((tag) => tag.toLowerCase().split('-')[0]))];
  const option = (code: string, group: string) => ({ id: code, label: languageName(code), group });
  const others = LANGUAGES.filter((code) => !mine.includes(code)).map((code) => option(code, all));
  others.sort((a, b) => a.label.localeCompare(b.label));
  return [
    ...mine.flatMap((code) => (code && LANGUAGES.includes(code) ? [option(code, yours)] : [])),
    ...others,
  ];
}
