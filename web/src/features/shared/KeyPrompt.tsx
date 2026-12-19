/**
 * Shown when the gateway asks for a key: a gateway on another computer, or
 * one with authentication on. The key is kept in this tab's memory only and
 * is gone when the tab closes; it is sent only to this gateway.
 */
import { useState } from 'react';
import { Trans, useLingui } from '@lingui/react/macro';
import { Form } from 'react-aria-components';
import { KeyRound } from 'lucide-react';
import { useQueryClient } from '@tanstack/react-query';
import { useGatewayKey } from '../../api/key';
import { Button } from '../../ui/Button';
import { TextField } from '../../ui/Field';
import { Panel } from '../../ui/Panel';

export function KeyPrompt({ rejected }: { rejected: boolean }) {
  const { t } = useLingui();
  const { setKey } = useGatewayKey();
  const client = useQueryClient();
  const [value, setValue] = useState('');
  return (
    <Panel aria-labelledby="key-prompt-title">
      <div className="flex items-center gap-3">
        <KeyRound aria-hidden="true" className="size-6 text-link" />
        <h2 id="key-prompt-title" className="m-0 text-xl">
          <Trans>This gateway needs a key</Trans>
        </h2>
      </div>
      <p className="text-text-2">
        {rejected ? (
          <Trans>The gateway did not accept that key. Check it and try again.</Trans>
        ) : (
          <Trans>
            Use one of the gateway keys of your settings file, under [server.auth]. The page keeps
            it only until you close this tab, and sends it only to this gateway.
          </Trans>
        )}
      </p>
      <Form
        className="flex flex-col gap-3 tablet:flex-row tablet:items-end"
        onSubmit={(event) => {
          event.preventDefault();
          const key = value.trim();
          if (key === '') return;
          setKey(key);
          setValue('');
          void client.invalidateQueries();
        }}
      >
        <TextField
          label={t`Gateway key`}
          type="password"
          autoComplete="off"
          value={value}
          onChange={setValue}
          isRequired
          className="flex-1"
          errorMessage={t`Enter the key.`}
        />
        <Button type="submit" variant="primary">
          <Trans>Use this key</Trans>
        </Button>
      </Form>
    </Panel>
  );
}
