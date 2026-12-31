import type { Area, KeyboardMonitor } from './types';

/** Chosen instead of single monitors: every one, also ones plugged in later. */
export const ALL = 'all';

export const WHOLE: Area = { left: 0, top: 0, width: 1, height: 1 };

/** The keys of the monitors that get the keys, as in screens.rs. */
export function targets(chosen: string[], monitors: KeyboardMonitor[]): string[] {
  const found = monitors.filter((m) => chosen.includes(ALL) || chosen.includes(m.key));
  return (found.length ? found : monitors.filter((m) => m.primary)).map((m) => m.key);
}

/**
 * The choice after a click on one monitor. One always stays; a monitor that is
 * unplugged stays in the choice; only the main one is stored as "none", so it
 * follows the main monitor.
 */
export function toggleMonitor(chosen: string[], monitors: KeyboardMonitor[], key: string): string[] {
  const present = monitors.map((m) => m.key);
  const missing = chosen.filter((k) => k !== ALL && !present.includes(k));
  const on = targets(chosen, monitors);
  const next = on.includes(key) ? on.filter((k) => k !== key) : [...on, key];
  if (next.length === 0) return chosen;
  const main = monitors.find((m) => m.primary)?.key;
  const kept = [...next, ...(chosen.includes(ALL) ? [] : missing)];
  return kept.length === 1 && kept[0] === main ? [] : kept;
}

/** The part of a monitor without the taskbar. */
export function areaOf(monitor: KeyboardMonitor): Area {
  const [left, top, width, height] = monitor.work;
  if (width <= 0 || height <= 0) return WHOLE;
  return { left: (left - monitor.x) / monitor.width, top: (top - monitor.y) / monitor.height, width: width / monitor.width, height: height / monitor.height };
}

/** A monitor's size in the pixels its windows are drawn with. */
export function pixelsOf(monitor: KeyboardMonitor): { width: number; height: number } {
  const scale = monitor.dpi / 96 || 1;
  return { width: Math.round(monitor.width / scale), height: Math.round(monitor.height / scale) };
}
