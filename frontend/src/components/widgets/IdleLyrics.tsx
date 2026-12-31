import { useWidgetsStore } from '../../stores/widgetsStore';
import type { WidgetOptions } from '../../types/widgets';
import { Switch } from '../ui/Switch';
import { MOST_CARDS } from './desk';
import { isLyrics, lyricsPatch } from './lyricsCard';

export function IdleLyrics({ options }: { options: WidgetOptions }) {
  const apply = useWidgetsStore((s) => s.apply);
  const on = options.desktopOn && options.lyrics && options.desktopItems.some(isLyrics);
  return <Switch label="Lyrics of the song" checked={on} disabled={!on && options.desktopOn && options.desktopItems.length >= MOST_CARDS} onChange={() => apply(lyricsPatch(options))} />;
}
