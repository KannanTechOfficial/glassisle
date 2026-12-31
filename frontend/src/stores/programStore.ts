import { create } from 'zustand';
import { invoke } from '../lib/bridge';
import { messageOf } from '../lib/errors';
import type { Program, ProgramResult, ProgramsReport } from '../types/drivers';
import { notify } from './notificationStore';

interface ProgramState {
  report: ProgramsReport | null;
  loaded: boolean;
  phase: 'idle' | 'checking' | 'updating';
  /** The programs being updated now. */
  updating: string[] | null;
  error: string | null;
  /** The last check, if there was one. */
  load: () => Promise<void>;
  check: () => Promise<void>;
  update: (ids: string[]) => Promise<void>;
  setIgnored: (id: string, ignore: boolean) => Promise<void>;
}

/** Program updates: kept while the page is closed, so work goes on in the background. */
export const useProgramStore = create<ProgramState>((set, get) => ({
  report: null,
  loaded: false,
  phase: 'idle',
  updating: null,
  error: null,
  load: async () => {
    if (get().loaded) return;
    set({ loaded: true });
    try {
      const report = await invoke<ProgramsReport | null>('programs_last');
      // A check that was started in the meantime knows better.
      if (!get().report) set({ report });
    } catch {
      // Nothing to show yet; a check makes a new list.
    }
  },
  check: async () => {
    if (get().phase !== 'idle') return;
    set({ phase: 'checking', error: null });
    try {
      set({ report: await invoke<ProgramsReport>('programs_check') });
    } catch (error) {
      set({ error: messageOf(error) });
    } finally {
      set({ phase: 'idle' });
    }
  },
  update: async (ids) => {
    if (get().phase !== 'idle' || ids.length === 0) return;
    set({ phase: 'updating', updating: ids, error: null });
    try {
      const { results, report } = await invoke<{ results: ProgramResult[]; report: ProgramsReport }>('programs_update', { ids });
      set({ report });
      const failed = results.filter((result) => !result.ok);
      notify(failed.length === 0 ? 'low' : 'high', `${results.length - failed.length} of ${results.length} programs updated`, failed[0]?.message);
    } catch (error) {
      set({ error: messageOf(error) });
    } finally {
      set({ phase: 'idle', updating: null });
    }
  },
  setIgnored: async (id, ignore) => {
    try {
      const report = await invoke<ProgramsReport | null>('programs_set_ignored', { id, ignore });
      if (report) set({ report });
    } catch (error) {
      notify('high', ignore ? 'Could not ignore the update' : 'Could not show the update again', messageOf(error));
    }
  },
}));

export function programUpdates(report: ProgramsReport | null): Program[] {
  return (report?.programs ?? []).filter((program) => program.outdated && !program.ignored);
}
