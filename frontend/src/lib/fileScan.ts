import { invoke } from './bridge';

/**
 * The shell has one Stop flag for every long file search (Space analyzer,
 * duplicates, largest files), and starting a search takes the flag back. So
 * they run one after the other here: a new search stops the one before it and
 * waits until that one is gone.
 */
let latest = 0;
let running: Promise<unknown> = Promise.resolve();

const stop = () => invoke('scan_cancel').catch(() => {});

/** Stops the search that runs, if any. It then fails with `wasCancelled`. */
export function stopFileScan(): void {
  latest += 1;
  void stop();
}

export function runFileScan<T>(command: 'scan_directory' | 'analyze_folder' | 'find_duplicates', args: Record<string, unknown>): Promise<T> {
  const mine = ++latest;
  const before = running;
  const scan = (async () => {
    await stop();
    await before;
    // Stopped, or replaced by a newer search, before it could start.
    if (mine !== latest) throw new Error('The search was cancelled.');
    return invoke<T>(command, args);
  })();
  running = scan.catch(() => {});
  return scan;
}
