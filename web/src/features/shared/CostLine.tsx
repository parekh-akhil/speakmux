/**
 * The estimated cost of one result, from the published price of the model
 * that answered. Shown only when the gateway knows a price.
 */
import { Trans } from '@lingui/react/macro';
import { Receipt } from 'lucide-react';
import type { Cost } from '../../api/routing';
import { day, dollars } from '../../i18n/format';

export function CostLine({ cost }: { cost: Cost | null }) {
  if (cost === null) return null;
  const amount = dollars(cost.usd);
  const asOf = day(cost.asOf);
  return (
    <p className="flex items-center gap-2 text-sm text-text-2">
      <Receipt aria-hidden="true" className="size-4 shrink-0" />
      <span>
        <Trans>
          About {amount}, at the service's published price as of {asOf}.
        </Trans>
      </span>
    </p>
  );
}
