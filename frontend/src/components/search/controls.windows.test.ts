import { describe, expect, it } from 'vitest';
import { PLACES } from './places';

const sources = import.meta.glob<string>('../../../../crates/core-control/src/windows/*.rs', { query: '?raw', import: 'default', eager: true });

describe('the settings of the system on Windows', () => {
  const found = PLACES.filter(({ view }) => view.startsWith('control/'));

  it('are found', () => expect(found.length).toBeGreaterThan(15));

  it.each(found)('$title is on $view', ({ title, view }) => {
    const source = Object.entries(sources).find(([path]) => path.endsWith(`/${view.slice('control/'.length)}.rs`))?.[1] ?? '';
    expect(source).toContain(`"${title}"`);
  });
});
