import type { PlacedKey } from './layout';
import type { Part } from './parts';
import type { KeyboardSettings } from './types';

/** Width of the mouse drawing by its height. */
export const MOUSE_ASPECT = 0.64;
/** Where the Tab row is on a full keyboard. */
const TAB_ROW = 2.25;

interface Layout {
  width: number;
  height: number;
  keys?: PlacedKey[];
}

/** The mouse's height in key units: its shape beside one row and beside six. */
export function mouseUnits(layout: { height: number; width: number }): number {
  return layout.width > 0 ? Math.min(4.5, Math.max(3.4, layout.height)) : 4;
}

/**
 * The row the voice dot stands beside, in key units: the Tab row, or the top
 * one where none of it is shown; from its first key to its last.
 */
export function dotRow(layout: Layout): { top: number; start: number; end: number } {
  const keys = layout.keys ?? [];
  const top = keys.find((placed) => placed.key.y === TAB_ROW)?.y ?? Math.min(...keys.map((placed) => placed.y));
  // Also the tall keys of the numpad that reach into the row.
  const row = keys.filter((placed) => placed.y < top + 0.99 && placed.y + placed.h > top + 0.01);
  if (!row.length) return { top: 0, start: 0, end: layout.width };
  return { top, start: Math.min(...row.map((placed) => placed.x)), end: Math.max(...row.map((placed) => placed.x + placed.w)) };
}

export interface Arrangement {
  /** The whole drawing, the dot included. */
  width: number;
  height: number;
  /** Between the keys and the mouse. */
  gap: number;
  padding: number;
  padLeft: number;
  padRight: number;
  /** The voice dot: its middle and size. */
  dot: { x: number; y: number; size: number } | null;
}

/**
 * Where everything of one piece goes, in pixels (as keyboard.css lays it out),
 * for key units of `key` and `mouse` pixels. The room for the dot is kept
 * whether there is a call or not, so nothing moves when one starts.
 */
export function arrange(settings: KeyboardSettings, layout: Layout, units: { key: number; mouse: number }, part: Part): Arrangement {
  const keys = part !== 'mouse' && layout.width > 0;
  const mouse = part !== 'keys' && settings.mouse;
  // The dot goes with the keys; with the mouse where there are none.
  const dotted = settings.voiceDot && (keys || (mouse && layout.width === 0));
  const unit = keys ? units.key : units.mouse;
  const padding = 0.1 * unit;
  const keysWidth = keys ? layout.width * units.key : 0;
  const keysHeight = keys ? layout.height * units.key : 0;
  const mouseHeight = mouse ? units.mouse * mouseUnits(layout) : 0;
  const mouseWidth = mouseHeight * MOUSE_ASPECT;
  const tall = Math.max(keysHeight, mouseHeight);
  let gap = keys && mouse ? 0.6 * units.key : 0;
  let padLeft = padding;
  let padRight = padding;
  let dot: Arrangement['dot'] = null;
  if (dotted && (keys || mouse)) {
    const size = 0.9 * unit;
    const margin = 0.1 * unit;
    const need = size + 2 * margin;
    if (keys) {
      const row = dotRow(layout);
      const y = padding + tall - keysHeight + (row.top + 0.5) * units.key;
      const start = row.start * units.key;
      const end = row.end * units.key;
      if (mouse && settings.mouseSide === 'left') {
        gap += Math.max(0, need - gap - start);
        dot = { x: padding + mouseWidth + (gap + start) / 2, y, size };
      } else if (mouse) {
        gap += Math.max(0, need - (keysWidth - end) - gap);
        dot = { x: padding + (end + keysWidth + gap) / 2, y, size };
      } else {
        dot = { x: padding + end + margin + size / 2, y, size };
        padRight = Math.max(padding, dot.x + size / 2 + margin - padding - keysWidth);
      }
    } else {
      padLeft = need;
      dot = { x: margin + size / 2, y: padding + mouseHeight * 0.25, size };
    }
  }
  return { width: padLeft + keysWidth + gap + mouseWidth + padRight, height: tall + 2 * padding, gap, padding, padLeft, padRight, dot };
}
