import { create } from 'zustand';
import { messageOf } from '../lib/errors';
import { notify } from './notificationStore';

export type ChangeKind = 'modified' | 'added' | 'deleted';

/** One staged change waiting for review. */
export interface StagedChange {
  id: string;
  section: string;
  label: string;
  kind: ChangeKind;
  before?: string;
  after?: string;
  /** Runs when the change is accepted. */
  apply: () => Promise<void> | void;
  /** Reverts any local staging state. */
  discard?: () => void;
}

interface ChangesState {
  changes: StagedChange[];
  /** The review panel is open. It starts folded to a button: open, it covers the settings that are being tried. */
  reviewOpen: boolean;
  setReviewOpen: (open: boolean) => void;
  stage: (change: Omit<StagedChange, 'id'> & { id?: string }) => void;
  discard: (id: string) => void;
  discardSection: (section: string) => void;
  discardAll: () => void;
  /**
   * Applies changes one after the other. One that fails stays staged and is
   * named in a notification; the others are still applied.
   */
  save: (...ids: string[]) => Promise<void>;
  saveSection: (section: string) => Promise<void>;
  saveAll: () => Promise<void>;
}

export const useChanges = create<ChangesState>((set, get) => ({
  changes: [],
  reviewOpen: false,
  setReviewOpen: (reviewOpen) => set({ reviewOpen }),
  stage: (change) => {
    const id = change.id ?? `${change.section}:${change.label}`;
    set((state) => ({
      changes: [...state.changes.filter((item) => item.id !== id), { ...change, id }],
    }));
  },
  discard: (id) => {
    get()
      .changes.find((item) => item.id === id)
      ?.discard?.();
    set((state) => ({ changes: state.changes.filter((item) => item.id !== id) }));
  },
  discardSection: (section) => {
    for (const change of get().changes.filter((item) => item.section === section)) {
      change.discard?.();
    }
    set((state) => ({ changes: state.changes.filter((item) => item.section !== section) }));
  },
  discardAll: () => {
    for (const change of get().changes) change.discard?.();
    set({ changes: [] });
  },
  save: async (...ids) => {
    const failed: string[] = [];
    for (const id of ids) {
      const change = get().changes.find((item) => item.id === id);
      if (!change) continue;
      try {
        await change.apply();
        // The same setting may have been staged again meanwhile: that one stays.
        set((state) => ({ changes: state.changes.filter((item) => item !== change) }));
      } catch (error) {
        failed.push(`${change.label}: ${messageOf(error)}`);
      }
    }
    if (failed.length > 0) {
      notify('high', failed.length === 1 ? 'A change was not saved' : `${failed.length} changes were not saved`, failed.join(' · '));
    }
  },
  saveSection: (section) =>
    get().save(
      ...get()
        .changes.filter((item) => item.section === section)
        .map((item) => item.id),
    ),
  saveAll: () => get().save(...get().changes.map((item) => item.id)),
}));
