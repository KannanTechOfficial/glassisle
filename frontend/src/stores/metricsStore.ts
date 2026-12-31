import { create } from 'zustand';
import type { SystemSnapshot } from '../types/metrics';
import { useSettingsStore } from './settingsStore';

/** How many samples charts keep in memory (5 minutes at one a second). */
export const HISTORY_CAPACITY = 300;

interface MetricsState {
  latest: SystemSnapshot | null;
  cpuHistory: number[];
  ramHistory: number[];
  rxHistory: number[];
  txHistory: number[];
  diskReadHistory: number[];
  diskWriteHistory: number[];
  push: (snapshot: SystemSnapshot) => void;
  /** Samples from before the page opened. They count only while there are none yet. */
  begin: (samples: SystemSnapshot[]) => void;
  /** Whether the window can be seen. While it can't, samples wait and nothing is painted. */
  setWatched: (watched: boolean) => void;
}

/** Samples that came while nobody could see the window. */
let waiting: SystemSnapshot[] = [];
let watched = true;

function append(history: number[], values: number[]): number[] {
  return [...history, ...values].slice(-HISTORY_CAPACITY);
}

/** The state with these samples added. */
function added(state: MetricsState, samples: SystemSnapshot[]): Partial<MetricsState> {
  return {
    latest: samples.at(-1) ?? state.latest,
    cpuHistory: append(state.cpuHistory, samples.map((sample) => sample.cpu.usagePercent)),
    ramHistory: append(state.ramHistory, samples.map((sample) => sample.memory.usagePercent)),
    rxHistory: append(state.rxHistory, samples.map((sample) => sample.network.rxBytesPerSec)),
    txHistory: append(state.txHistory, samples.map((sample) => sample.network.txBytesPerSec)),
    diskReadHistory: append(state.diskReadHistory, samples.map((sample) => sample.disk?.readBytesPerSec ?? 0)),
    diskWriteHistory: append(state.diskWriteHistory, samples.map((sample) => sample.disk?.writeBytesPerSec ?? 0)),
  };
}

const EMPTY = { cpuHistory: [], ramHistory: [], rxHistory: [], txHistory: [], diskReadHistory: [], diskWriteHistory: [] };

export const useMetricsStore = create<MetricsState>((set) => ({
  latest: null,
  ...EMPTY,
  push: (snapshot) => {
    if (watched) set((state) => added(state, [snapshot]));
    else waiting = [...waiting, snapshot].slice(-HISTORY_CAPACITY);
  },
  // One that came live before this answer is the newest of these, too.
  begin: (samples) => set((state) => (state.cpuHistory.length > 1 ? state : { ...state, ...added({ ...state, ...EMPTY }, samples) })),
  setWatched: (now) => {
    watched = now;
    if (!now || waiting.length === 0) return;
    const samples = waiting;
    waiting = [];
    set((state) => added(state, samples));
  },
}));

/** Milliseconds between two samples, to say how much time a chart covers. */
export function useMetricsInterval(): number {
  return useSettingsStore((s) => s.settings?.metricsIntervalMs ?? 1000);
}
