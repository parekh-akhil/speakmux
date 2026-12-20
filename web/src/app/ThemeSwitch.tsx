/** The theme switch: Light, Dark or Auto. */
import { useLingui } from '@lingui/react/macro';
import { Monitor, Moon, Sun } from 'lucide-react';
import { IconButton } from '../ui/IconButton';
import { SegmentedControl } from '../ui/SegmentedControl';
import { useTheme, type Theme } from './theme';

export function ThemeSwitch() {
  const { t } = useLingui();
  const [theme, setTheme] = useTheme();
  return (
    <SegmentedControl<Theme>
      label={t`Theme`}
      value={theme}
      onChange={setTheme}
      segments={[
        { id: 'light', label: t`Light`, icon: <Sun aria-hidden="true" className="size-4" /> },
        { id: 'dark', label: t`Dark`, icon: <Moon aria-hidden="true" className="size-4" /> },
        { id: 'auto', label: t`Auto`, icon: <Monitor aria-hidden="true" className="size-4" /> },
      ]}
    />
  );
}

const ORDER: Theme[] = ['light', 'dark', 'auto'];

/** One button that moves to the next theme, for small screens. */
export function ThemeCycleButton() {
  const { t } = useLingui();
  const [theme, setTheme] = useTheme();
  const next = ORDER[(ORDER.indexOf(theme) + 1) % ORDER.length] ?? 'auto';
  const names: Record<Theme, string> = { light: t`Light`, dark: t`Dark`, auto: t`Auto` };
  const label = t`Theme: ${names[theme]}. Switch to ${names[next]}`;
  const Icon = theme === 'light' ? Sun : theme === 'dark' ? Moon : Monitor;
  return (
    <IconButton label={label} onPress={() => setTheme(next)}>
      <Icon aria-hidden="true" className="size-5" />
    </IconButton>
  );
}
