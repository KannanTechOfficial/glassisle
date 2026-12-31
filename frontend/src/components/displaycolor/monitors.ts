import type { Monitor } from '../../types/displayColor';

/** Chosen: every monitor at once. */
export const ALL = 'all';

export const monitorName = (monitor: Monitor) => monitor.name || 'Built-in screen';
