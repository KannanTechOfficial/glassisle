import { arrange } from './arrange';
import type { PlacedKey } from './layout';
import type { KeyboardSettings } from './types';

export { MOUSE_ASPECT, mouseUnits } from './arrange';

/** Pixels of one key unit at 100 %, the space between keys included. */
export const UNIT = 38;
export const SIZE_MIN = 50;
export const SIZE_MAX = 250;

export interface Sizes {
  /** Pixels of one key unit. */
  key: number;
  /** The same for the mouse. */
  mouse: number;
}

/**
 * The key units of the keys and of the mouse, made smaller where they would
 * not fit into `room`.
 */
export function sizes(settings: KeyboardSettings, layout: { width: number; height: number; keys?: PlacedKey[] }, room?: { width: number; height: number }): Sizes {
  const key = (UNIT * settings.size) / 100;
  const mouse = settings.sameSize ? key : (UNIT * settings.mouseSize) / 100;
  if (!room) return { key, mouse };
  const fit = (part: 'both' | 'keys' | 'mouse') => {
    const { width, height } = arrange(settings, layout, { key, mouse }, part);
    return Math.min(1, width ? room.width / width : 1, height ? room.height / height : 1);
  };
  if (settings.separate) {
    return { key: key * fit('keys'), mouse: mouse * fit('mouse') };
  }
  const scale = fit('both');
  return { key: key * scale, mouse: mouse * scale };
}
