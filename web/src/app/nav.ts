/**
 * The pages in the menu. Pages of later stages (Activity, Usage, Services,
 * Routes and voices, Health check) join when the gateway can serve them.
 */
import { msg } from '@lingui/core/macro';
import type { MessageDescriptor } from '@lingui/core';
import { House, Mic, Volume2, type LucideIcon } from 'lucide-react';
import type { Area } from '../ui/PageHeader';

export interface NavItem {
  to: '/' | '/speak' | '/listen';
  label: MessageDescriptor;
  icon: LucideIcon;
  area: Area;
  group: MessageDescriptor | null;
}

export const NAV: NavItem[] = [
  { to: '/', label: msg`Home`, icon: House, area: 'home', group: null },
  { to: '/speak', label: msg`Speak`, icon: Volume2, area: 'speak', group: msg`Try it` },
  { to: '/listen', label: msg`Listen`, icon: Mic, area: 'listen', group: msg`Try it` },
];
