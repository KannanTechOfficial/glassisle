import { describe, expect, it, vi } from 'vitest';

vi.mock('../../lib/edition', () => ({ LINUX: true, STORE: false, APP_NAME: 'GlassIsle', SHORT_NAME: 'GlassIsle' }));

const sources = import.meta.glob<string>('../../../../crates/core-control/src/linux/*.rs', { query: '?raw', import: 'default', eager: true });

describe('the settings of the system on Linux', async () => {
  const { PLACES } = await import('./places');
  const { ROUTES } = await import('../app-shell/routes');
  const { CONTROL_IDS } = await import('../../types/models');

  it('has a page for each of them', () => {
    expect(ROUTES.filter((route) => route.mode === 'controls').map((route) => route.id.slice('control/'.length)).sort()).toEqual([...CONTROL_IDS].sort());
  });

  it.each(PLACES.filter(({ view }) => view.startsWith('control/')))('$title is on $view', ({ title, view }) => {
    const source = Object.entries(sources).find(([path]) => path.endsWith(`/${view.slice('control/'.length)}.rs`))?.[1] ?? '';
    expect(source).toContain(`"${title}"`);
  });
});
