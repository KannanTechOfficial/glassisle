import { useEffect, useMemo, useRef, useState } from 'react';
import { invoke } from '../../lib/bridge';
import type { DeskItem, DeskPicture, WidgetOptions } from '../../types/widgets';
import type { Box } from './desk';
import { useLook } from './rendering';

/** Somebody who is typing gets a new picture when they pause. */
const PAUSE_MS = 220;
const KEPT = 200;
/** Above this, dark letters are easier to read; the same as in the widgets. */
const LIGHT = 0.52;

const painted = new Map<string, DeskPicture>();

/** What a card looks like depends on these, and not on where it lies. */
type Look = Pick<DeskItem, 'kind' | 'size' | 'style' | 'text' | 'file' | 'seconds' | 'edited'> & { light: boolean };
function lookOf({ kind, size, style, text, file, seconds, edited }: DeskItem, light: boolean): Look {
  // Only a card without a background takes its colour from what is behind it.
  return { kind, size, style, text, file, seconds, edited, light: style !== 'plain' || light };
}

interface Wanted {
  item: DeskItem;
  /** It lies on something dark, so its text is light. */
  light: boolean;
}

/**
 * The pictures of these cards, painted by the widgets program itself. While a
 * new one is painted the last one of that card stays. `id` tells whose it is.
 */
export function useCards(options: WidgetOptions, wanted: (Wanted & { id: number })[]): { pictures: Map<number, DeskPicture>; failed: boolean } {
  const { dark, accent, ready } = useLook(options);
  const [state, setState] = useState({ painted: 0, failed: false });
  const last = useRef(new Map<number, { kind: string; picture: DeskPicture }>());
  // The day and the units are on some of them, too.
  const more = `${dark} ${accent} ${options.units} ${options.clock} ${new Date().toDateString()}`;
  const looks = wanted.map(({ id, item, light }) => {
    const look = lookOf(item, light);
    return { id, look, key: `${more} ${JSON.stringify(look)}` };
  });
  const missing = JSON.stringify([...new Map(looks.filter(({ key }) => !painted.has(key)).map(({ key, look }) => [key, look]))]);
  useEffect(() => {
    const list = JSON.parse(missing) as [string, Look][];
    if (!ready || list.length === 0) return;
    let cancelled = false;
    const timer = window.setTimeout(() => {
      const cards = list.map(([, look]) => ({ ...look, lock: false, screen: '', anchor: 'middle', x: 0, y: 0 }));
      invoke<(DeskPicture | null)[]>('widgets_cards', { dark, accent, clock: options.clock, cards })
        .then((pictures) => {
          if (painted.size > KEPT) painted.clear();
          pictures.forEach((picture, index) => picture && painted.set(list[index]![0], picture));
          if (!cancelled) setState(({ painted: count }) => ({ painted: count + 1, failed: false }));
        })
        .catch(() => {
          if (!cancelled) setState((now) => ({ ...now, failed: true }));
        });
    }, PAUSE_MS);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [missing, ready, dark, accent, options.clock]);
  const pictures = new Map<number, DeskPicture>();
  for (const { id, look, key } of looks) {
    const picture = painted.get(key);
    if (picture) last.current.set(id, { kind: look.kind, picture });
    const old = last.current.get(id);
    if (old?.kind === look.kind) pictures.set(id, old.picture);
  }
  return { pictures, failed: state.failed };
}

const [ACROSS, DOWN] = [64, 36];

/** How light the wallpaper is in a part of the screen, given in shares of it. */
export function useDarkBehind(image: string | null): (box: Box) => boolean {
  const [light, setLight] = useState<number[] | null>(null);
  useEffect(() => {
    if (!image) return;
    let cancelled = false;
    const picture = new Image();
    picture.onload = () => {
      const canvas = document.createElement('canvas');
      [canvas.width, canvas.height] = [ACROSS, DOWN];
      const context = canvas.getContext('2d', { willReadFrequently: true });
      if (!context || cancelled) return;
      // Cropped as Windows fills the screen.
      const k = Math.max(ACROSS / picture.width, DOWN / picture.height);
      const [w, h] = [picture.width * k, picture.height * k];
      context.drawImage(picture, (ACROSS - w) / 2, (DOWN - h) / 2, w, h);
      const { data } = context.getImageData(0, 0, ACROSS, DOWN);
      setLight(Array.from({ length: ACROSS * DOWN }, (_, n) => (0.2126 * data[n * 4]! + 0.7152 * data[n * 4 + 1]! + 0.0722 * data[n * 4 + 2]!) / 255));
    };
    picture.src = image;
    return () => {
      cancelled = true;
    };
  }, [image]);
  return useMemo(() => {
    return ({ x, y, w, h }) => {
      if (!light) return true;
      let [sum, count] = [0, 0];
      for (let row = Math.max(0, Math.floor(y * DOWN)); row < Math.min(DOWN, Math.ceil((y + h) * DOWN)); row += 1) {
        for (let column = Math.max(0, Math.floor(x * ACROSS)); column < Math.min(ACROSS, Math.ceil((x + w) * ACROSS)); column += 1) {
          sum += light[row * ACROSS + column]!;
          count += 1;
        }
      }
      return count === 0 || sum / count < LIGHT;
    };
  }, [light]);
}
