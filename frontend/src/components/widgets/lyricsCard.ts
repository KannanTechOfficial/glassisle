import { WIDGET_DEFAULTS } from '../../lib/widgetDefaults';
import type { DeskItem, WidgetOptions } from '../../types/widgets';
import { MOST_CARDS, newItem } from './desk';

export const isLyrics = ({ kind }: DeskItem) => kind === 'lyrics';

/** The words of the song are a card like the others; this switch adds it, or takes it away. */
export function lyricsPatch(options: WidgetOptions): Partial<WidgetOptions> {
  const others = options.desktopItems.filter((item) => !isLyrics(item));
  if (options.desktopOn && options.lyrics && others.length < options.desktopItems.length) return { desktopItems: others };
  const there = options.desktopItems.find(isLyrics);
  // Below the middle, clear of the bar.
  const card: DeskItem = there ?? { ...newItem('lyrics', false, ''), anchor: 'bottom', y: -1500 };
  // The first cards were never asked for, so only this one comes. What the user has arranged or written stays in any case.
  const untouched = !options.desktopOn && JSON.stringify(others) === JSON.stringify(WIDGET_DEFAULTS.desktopItems);
  const rest = untouched ? [] : others;
  return { lyrics: true, desktopOn: true, desktopItems: [...rest.slice(0, MOST_CARDS - 1), card], ...(options.desktopOn ? {} : { desktopShown: 'idle' as const }) };
}
