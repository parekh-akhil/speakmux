/**
 * The models of one kind as options of a list: routes first, then the
 * models of each service, grouped by service.
 */
import { msg } from '@lingui/core/macro';
import type { I18n } from '@lingui/core';
import type { Model } from '../../api/gateway';
import { serviceName, splitTarget } from '../../api/names';
import type { SelectOption } from '../../ui/Select';

export function modelOptions(models: Model[], i18n: I18n): SelectOption[] {
  const routes = models.filter((model) => model.isRoute);
  const direct = models.filter((model) => !model.isRoute);
  return [
    ...routes.map((model) => ({
      id: model.id,
      label: model.id,
      detail: i18n._(msg`Tries its services in order, with backups`),
      group: i18n._(msg`Routes`),
    })),
    ...direct.map((model) => {
      const { entry, model: name } = splitTarget(model.id);
      return {
        id: model.id,
        label: name,
        detail: i18n._(msg`Only ${serviceName(entry)} is asked, with no backup`),
        group: serviceName(entry),
      };
    }),
  ];
}

/** The first route of the list, else the first model: the default choice. */
export function defaultModel(models: Model[]): string | null {
  return (models.find((model) => model.isRoute) ?? models[0])?.id ?? null;
}
