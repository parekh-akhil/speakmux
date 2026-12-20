/**
 * Languages on the Routes page: the two switches of `[language]`, which
 * can be changed while the gateway runs from a settings file, and the
 * alphabets the language is found from and the routes for each language,
 * which are changed in the file.
 */
import { Trans, useLingui } from '@lingui/react/macro';
import { ArrowRight } from 'lucide-react';
import type { LanguageSettings, Route } from '../../api/admin';
import { languageName } from '../../i18n/format';
import { Badge } from '../../ui/Badge';
import { Panel } from '../../ui/Panel';
import { Switch } from '../../ui/Switch';
import type { VoiceChange } from './edits';

export function LanguageSection({
  language,
  routes,
  editable,
  onChange,
}: {
  language: LanguageSettings;
  routes: Route[];
  editable: boolean;
  onChange: (changes: VoiceChange[]) => void;
}) {
  const { t } = useLingui();
  const scripts = Object.entries(language.scripts);
  const byLanguage = routes.filter((route) => Object.keys(route.languages).length > 0);
  const shown = (name: string) => routes.find((route) => route.name === name)?.display_name ?? name;
  return (
    <Panel aria-labelledby="languages-heading" className="gap-5">
      <h2 id="languages-heading" className="m-0 text-xl">
        <Trans>Languages</Trans>
      </h2>
      <div className="flex flex-col gap-2">
        <Setting
          on={language.detect}
          editable={editable}
          label={t`Find the language from the text`}
          onChange={(on) => onChange([{ op: 'language', switch: 'detect', on }])}
        />
        <p className="text-sm text-text-2">
          <Trans>
            When an app names no language, the gateway looks at the letters of the text to speak.
          </Trans>
        </p>
        {scripts.length > 0 ? (
          <ul className="m-0 flex list-none flex-wrap gap-2 p-0">
            {scripts.map(([script, code]) => (
              <li key={script}>
                <Badge tone="neutral">
                  <Trans>
                    {languageName(code)}, from {scriptName(script)} letters
                  </Trans>
                </Badge>
              </li>
            ))}
          </ul>
        ) : null}
      </div>
      <div className="flex flex-col gap-2">
        <Setting
          on={language.enforce}
          editable={editable}
          label={t`Only use services that say they handle the language`}
          onChange={(on) => onChange([{ op: 'language', switch: 'enforce', on }])}
        />
        <p className="text-sm text-text-2">
          <Trans>
            A model that lists its languages is skipped for any other, so an English voice does not
            read Hindi.
          </Trans>
        </p>
      </div>
      {byLanguage.length > 0 ? (
        <div className="flex flex-col gap-2">
          <h3 className="m-0 text-base">
            <Trans>A route for each language</Trans>
          </h3>
          <ul className="m-0 flex list-none flex-col gap-1 p-0">
            {byLanguage.flatMap((route) =>
              Object.entries(route.languages).map(([code, target]) => (
                <li key={`${route.name}-${code}`} className="flex flex-wrap items-center gap-2">
                  <span className="font-semibold">{route.display_name ?? route.name}</span>
                  <span>{languageName(code)}</span>
                  <ArrowRight aria-hidden="true" className="size-4" />
                  <span className="sr-only">
                    <Trans>goes to</Trans>
                  </span>
                  <span>{shown(target)}</span>
                </li>
              )),
            )}
          </ul>
        </div>
      ) : null}
      <p className="text-sm text-text-2">
        <Trans>
          The alphabets and the routes for each language are changed in the settings file.
        </Trans>
      </p>
    </Panel>
  );
}

/** A script's name as the file writes it, with a capital first letter. */
function scriptName(script: string): string {
  return script.charAt(0).toUpperCase() + script.slice(1);
}

function Setting({
  on,
  editable,
  label,
  onChange,
}: {
  on: boolean;
  editable: boolean;
  label: string;
  onChange: (on: boolean) => void;
}) {
  if (editable) {
    return (
      <Switch isSelected={on} onChange={onChange}>
        <span className="font-semibold">{label}</span>
      </Switch>
    );
  }
  return (
    <p className="flex flex-wrap items-center gap-2 font-semibold">
      {label}
      <Badge tone={on ? 'ok' : 'neutral'}>{on ? <Trans>on</Trans> : <Trans>off</Trans>}</Badge>
    </p>
  );
}
