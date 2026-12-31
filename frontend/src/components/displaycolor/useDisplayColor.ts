import { useCallback, useEffect, useRef, useState } from 'react';
import { invoke } from '../../lib/bridge';
import { messageOf } from '../../lib/errors';
import { DISPLAY_COLOR_EVENT, onBackendEvent } from '../../lib/events';
import type { DisplayColorState, Grade } from '../../types/displayColor';
import { NEUTRAL } from './grade';

/** At most 15 changes a second reach the screen. */
export const PREVIEW_EVERY_MS = 70;

interface Draft {
  keys: string[];
  grade: Grade;
}

/** The state of the backend and the changes on their way to it, one at a time. */
export function useDisplayColor() {
  const [state, setState] = useState<DisplayColorState | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [draft, setDraft] = useState<Draft | null>(null);
  const [comparing, setComparing] = useState(false);
  // What the screen still has to get, and since when the last one went.
  const dirty = useRef<Draft | null>(null);
  const timer = useRef<number | undefined>(undefined);
  const queue = useRef<Promise<unknown>>(Promise.resolve());
  const held = useRef(false);
  const commits = useRef(0);

  /** Runs a call after those before it, and takes over the state it answers with.
   * A failure is shown on the page, or given to `failed`. */
  const send = useCallback((command: string, args?: Record<string, unknown>, failed?: (why: string) => void) => {
    const next = queue.current.then(async () => {
      try {
        const answer = await invoke<DisplayColorState | null>(command, args);
        if (answer) setState(answer);
        setError(null);
        return true;
      } catch (failure) {
        (failed ?? setError)(messageOf(failure));
        return false;
      }
    });
    queue.current = next;
    return next;
  }, []);

  const load = useCallback(() => void send('display_color_state'), [send]);

  useEffect(() => {
    load();
    let stop = () => {};
    let gone = false;
    void onBackendEvent(DISPLAY_COLOR_EVENT, load).then((unlisten) => (gone ? unlisten() : (stop = unlisten)));
    window.addEventListener('focus', load);
    return () => {
      gone = true;
      stop();
      window.removeEventListener('focus', load);
      window.clearTimeout(timer.current);
      // Left in the middle of a change or a comparison: back to what was kept.
      if (dirty.current || held.current) void invoke('display_color_revert').catch(() => {});
    };
  }, [load]);

  /** Shows a grade on the screen while it is being set. */
  const slide = useCallback(
    (keys: string[], grade: Grade) => {
      dirty.current = { keys, grade };
      setDraft(dirty.current);
      timer.current ??= window.setTimeout(() => {
        timer.current = undefined;
        if (dirty.current) void send('display_color_preview', { ...dirty.current });
      }, PREVIEW_EVERY_MS);
    },
    [send],
  );

  /** Takes what was slid, or a grade given. */
  const commit = useCallback(
    async (given?: Draft) => {
      const wanted = given ?? dirty.current;
      if (!wanted) return;
      dirty.current = null;
      window.clearTimeout(timer.current);
      timer.current = undefined;
      setDraft(wanted);
      const mine = ++commits.current;
      await send('display_color_commit', { ...wanted });
      // Unless it has been moved or taken again since: then that one still shows.
      if (!dirty.current && mine === commits.current) setDraft(null);
    },
    [send],
  );

  /** Shows the original on the screen for as long as it is held. */
  const compare = useCallback(
    (keys: string[], on: boolean) => {
      if (held.current === on) return;
      held.current = on;
      setComparing(on);
      if (on) void send('display_color_preview', { keys, grade: NEUTRAL });
      else void send('display_color_revert');
    },
    [send],
  );

  return { state, error, draft, comparing, send, slide, commit, compare, load };
}
