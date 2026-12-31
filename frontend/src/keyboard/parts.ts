import type { KeyboardSettings } from './types';

export type Part = 'both' | 'keys' | 'mouse';

/** What is drawn, and where: one piece, or the keys and the mouse each with a place. */
export function parts(settings: KeyboardSettings): { part: Part; x: number; y: number }[] {
  const keys = { x: settings.x, y: settings.y };
  if (!settings.separate || !settings.mouse) return [{ part: 'both', ...keys }];
  return [
    { part: 'keys', ...keys },
    { part: 'mouse', x: settings.mouseX, y: settings.mouseY },
  ];
}
