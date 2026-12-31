/**
 * The pages in the menu. On a phone the tab bar shows the pages marked
 * `tab`; the others are under More.
 */
import { msg } from '@lingui/core/macro';
import type { MessageDescriptor } from '@lingui/core';
import {
  AudioLines,
  Boxes,
  ChartColumn,
  HeartPulse,
  History,
  House,
  KeyRound,
  MessagesSquare,
  Mic,
  Route,
  Volume2,
  type LucideIcon,
} from 'lucide-react';
import type { Area } from '../ui/PageHeader';

export interface NavItem {
  to:
    | '/'
    | '/speak'
    | '/listen'
    | '/talk'
    | '/activity'
    | '/usage'
    | '/services'
    | '/routes'
    | '/voices'
    | '/access-keys'
    | '/health-check';
  label: MessageDescriptor;
  icon: LucideIcon;
  area: Area;
  group: MessageDescriptor | null;
  tab: boolean;
}

export const NAV: NavItem[] = [
  { to: '/', label: msg`Home`, icon: House, area: 'home', group: null, tab: true },
  { to: '/speak', label: msg`Speak`, icon: Volume2, area: 'speak', group: msg`Try it`, tab: true },
  { to: '/listen', label: msg`Listen`, icon: Mic, area: 'listen', group: msg`Try it`, tab: true },
  {
    to: '/talk',
    label: msg`Talk`,
    icon: MessagesSquare,
    area: 'talk',
    group: msg`Try it`,
    tab: false,
  },
  {
    to: '/activity',
    label: msg`Activity`,
    icon: History,
    area: 'activity',
    group: msg`Keep track`,
    tab: false,
  },
  {
    to: '/usage',
    label: msg`Usage`,
    icon: ChartColumn,
    area: 'usage',
    group: msg`Keep track`,
    tab: false,
  },
  {
    to: '/services',
    label: msg`Services`,
    icon: Boxes,
    area: 'services',
    group: msg`Set up`,
    tab: false,
  },
  {
    to: '/routes',
    label: msg`Routes`,
    icon: Route,
    area: 'routes',
    group: msg`Set up`,
    tab: false,
  },
  {
    to: '/voices',
    label: msg`Cloned voices`,
    icon: AudioLines,
    area: 'speak',
    group: msg`Set up`,
    tab: false,
  },
  {
    to: '/access-keys',
    label: msg`Access keys`,
    icon: KeyRound,
    area: 'services',
    group: msg`Set up`,
    tab: false,
  },
  {
    to: '/health-check',
    label: msg`Health check`,
    icon: HeartPulse,
    area: 'health',
    group: msg`Set up`,
    tab: true,
  },
];
