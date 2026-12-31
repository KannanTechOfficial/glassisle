import { listen } from '@tauri-apps/api/event';
import { useCallback, useEffect, useState, useSyncExternalStore } from 'react';
import { insideTauri, invoke } from '../lib/bridge';
import { onBackendEvent } from '../lib/events';
import { createPressStore, type PressStore } from './press';
import { KEYBOARD_INPUT_EVENT, type KeyboardInput } from './types';

/** The lit keys of this window (its Tauri label), fed by the input thread. */
export function usePresses(window: string): PressStore {
  const [store] = useState(createPressStore);
  useEffect(() => {
    let unlisten: (() => void) | undefined;
    let disposed = false;
    const apply = (input: KeyboardInput) => store.apply(input);
    // Only what is sent to this window, not to the other one too.
    const listening = insideTauri
      ? listen<KeyboardInput>(KEYBOARD_INPUT_EVENT, (event) => apply(event.payload), { target: { kind: 'WebviewWindow', label: window } })
      : onBackendEvent<KeyboardInput>(KEYBOARD_INPUT_EVENT, apply);
    void listening.then((fn) => {
      if (disposed) return fn();
      unlisten = fn;
      // A lock key may have been on since before this window opened.
      invoke<KeyboardInput>('keyboard_state')
        .then((input) => input && !disposed && apply(input))
        .catch(() => {});
    });
    return () => {
      disposed = true;
      unlisten?.();
      store.dispose();
    };
  }, [store, window]);
  return store;
}

export function useLit(store: PressStore, id: number): boolean {
  const subscribe = useCallback((listener: () => void) => store.subscribe(id, listener), [store, id]);
  return useSyncExternalStore(subscribe, () => store.isLit(id));
}

/** Whether a lock key is on. */
export function useOn(store: PressStore, id: number): boolean {
  const subscribe = useCallback((listener: () => void) => store.subscribe(id, listener), [store, id]);
  return useSyncExternalStore(subscribe, () => store.isOn(id));
}
