import { renderHook } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { useChanges } from '../stores/changesStore';
import { useNotifications } from '../stores/notificationStore';
import { useUiStore } from '../stores/uiStore';
import { LET_GO_AFTER_MS, LOOK_AGAIN_MS, useLetGo } from './letGo';

const shell = vi.hoisted(() => {
  const watched: (now: boolean) => void = () => {};
  return { calls: [] as unknown[][], busy: false, watched };
});

vi.mock('./bridge', () => ({
  callsAreRunning: () => shell.busy,
  invoke: (...call: unknown[]) => {
    shell.calls.push(call);
    return Promise.resolve(true);
  },
}));
vi.mock('./events', () => ({
  WATCHED_EVENT: 'metrics://watched',
  onBackendEvent: (_: string, handler: (watched: boolean) => void) => {
    shell.watched = handler;
    return Promise.resolve(() => {});
  },
}));

describe('letting the page go in the tray', () => {
  beforeEach(() => {
    vi.useFakeTimers();
    shell.calls = [];
    shell.busy = false;
    useChanges.setState({ changes: [] });
    useNotifications.setState({ history: [] });
    useUiStore.setState({ view: 'cleaner' });
    renderHook(() => useLetGo());
  });
  afterEach(() => vi.useRealTimers());

  it('asks after a while in the tray, and says which page was open', () => {
    shell.watched(false);
    vi.advanceTimersByTime(LET_GO_AFTER_MS - 1);
    expect(shell.calls).toEqual([]);
    vi.advanceTimersByTime(1);
    expect(shell.calls).toEqual([['window_let_go', { place: 'view=cleaner' }]]);
  });

  it('stays when the window comes back in time', () => {
    shell.watched(false);
    vi.advanceTimersByTime(LET_GO_AFTER_MS / 2);
    shell.watched(true);
    vi.advanceTimersByTime(LET_GO_AFTER_MS * 2);
    expect(shell.calls).toEqual([]);
  });

  it('stays while it offers an Undo that only this page knows', () => {
    useNotifications.getState().notify({ tier: 'medium', title: 'Removed', undo: { kind: 'startupRestore', id: 'steam' } });
    shell.watched(false);
    vi.advanceTimersByTime(LET_GO_AFTER_MS);
    expect(shell.calls).toEqual([]);
    useNotifications.getState().markUndone(useNotifications.getState().history[0]!.id);
    vi.advanceTimersByTime(LOOK_AGAIN_MS);
    expect(shell.calls).toHaveLength(1);
  });

  it('waits for work and for changes that are not saved', () => {
    shell.busy = true;
    shell.watched(false);
    vi.advanceTimersByTime(LET_GO_AFTER_MS);
    shell.busy = false;
    useChanges.getState().stage({ section: 'a', label: 'b', kind: 'modified', apply: () => {} });
    vi.advanceTimersByTime(LOOK_AGAIN_MS);
    expect(shell.calls).toEqual([]);
    useChanges.setState({ changes: [] });
    useNotifications.getState().jobProgress({ id: 'job', kind: 'clean', title: 'Clean', percent: null, message: '' });
    vi.advanceTimersByTime(LOOK_AGAIN_MS);
    expect(shell.calls).toEqual([]);
    useNotifications.setState({ history: [] });
    vi.advanceTimersByTime(LOOK_AGAIN_MS);
    expect(shell.calls).toHaveLength(1);
  });
});
