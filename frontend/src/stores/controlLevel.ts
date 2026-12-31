import { create } from 'zustand';

/** How much of the widgets' settings is shown: a few big choices, or everything. */
export type ControlLevel = 'minimal' | 'advanced';

const KEY = 'widgets-control';

function saved(): ControlLevel {
  try {
    return localStorage.getItem(KEY) === 'advanced' ? 'advanced' : 'minimal';
  } catch {
    return 'minimal';
  }
}

/** Kept between starts. Switching changes no setting. */
export const useControlLevel = create<{ level: ControlLevel; setLevel: (level: ControlLevel) => void }>((set) => ({
  level: saved(),
  setLevel: (level) => {
    try {
      localStorage.setItem(KEY, level);
    } catch {
      // It is only a preference.
    }
    set({ level });
  },
}));
