import type { WidgetOptions, WidgetScreen } from '../../types/widgets';

type ScreenOptions = Pick<WidgetOptions, 'allScreens' | 'screensOff'>;

/** The keys of the connected screens that have no bar. `screens`: the main one first. */
export function withoutBar(options: ScreenOptions, screens: WidgetScreen[]): string[] {
  const off = screens.filter((screen, index) => (options.allScreens ? options.screensOff.includes(screen.key) : index > 0)).map((screen) => screen.key);
  // The widgets never leave themselves without any place: then it is the main one.
  return off.length === screens.length ? off.slice(1) : off;
}

/** The keys of the connected screens that stay as they are while nobody uses the PC. One goes idle in any case: the main one. */
export const staysAwake = (off: string[], screens: WidgetScreen[]) => withoutBar({ allScreens: true, screensOff: off }, screens);

/** The same list after one screen is switched. */
export const toggleIdle = (off: string[], screens: WidgetScreen[], key: string) => toggleScreen({ allScreens: true, screensOff: off }, screens, key).screensOff;

/** What changes when one screen is switched. Screens that are not connected now keep their choice. */
export function toggleScreen(options: ScreenOptions, screens: WidgetScreen[], key: string): ScreenOptions {
  const off = withoutBar(options, screens);
  const next = off.includes(key) ? off.filter((item) => item !== key) : [...off, key];
  const elsewhere = options.screensOff.filter((item) => !screens.some((screen) => screen.key === item));
  return { allScreens: true, screensOff: next.length < screens.length ? [...next, ...elsewhere] : options.screensOff };
}
