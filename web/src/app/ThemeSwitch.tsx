/** The theme button: Light, Dark or Auto, at the top right of every page. */
import { useLingui } from '@lingui/react/macro';
import { Monitor, Moon, Sun } from 'lucide-react';
import { IconButton } from '../ui/IconButton';
import { useTheme, type Theme } from './theme';

const ORDER: Theme[] = ['light', 'dark', 'auto'];

/** One button that moves to the next theme. */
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
