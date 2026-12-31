import { useEffect, useMemo } from 'react';
import { useControlLevel } from '../../stores/controlLevel';
import type { ControlLevel } from '../../stores/controlLevel';
import { useUiStore } from '../../stores/uiStore';
import { useWidgetsStore } from '../../stores/widgetsStore';
import type { WidgetOptions } from '../../types/widgets';

const REFRESH_MS = 4000;

/**
 * Keeps the state fresh while a Widgets page is open: the widgets can also be
 * turned off or changed from their own menus.
 */
export function useWidgetRefresh() {
  const refresh = useWidgetsStore((s) => s.refresh);
  useEffect(() => {
    void refresh();
    const timer = window.setInterval(() => {
      if (!document.hidden) void refresh();
    }, REFRESH_MS);
    return () => window.clearInterval(timer);
  }, [refresh]);
}

/** The settings, with choices that are still on their way. */
export function useWidgetOptions(): WidgetOptions | null {
  const saved = useWidgetsStore((s) => s.status?.options ?? null);
  const pending = useWidgetsStore((s) => s.pending);
  return useMemo(() => (saved ? { ...saved, ...pending } : null), [saved, pending]);
}

/** Shows a few big choices or everything. No setting changes by that. */
export function useSwitchLevel(): (level: ControlLevel) => void {
  const setLevel = useControlLevel((s) => s.setLevel);
  const navigate = useUiStore((s) => s.navigate);
  return (level) => {
    setLevel(level);
    navigate('widgets');
  };
}
