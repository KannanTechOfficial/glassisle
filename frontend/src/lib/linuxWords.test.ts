import { describe, expect, it } from 'vitest';
import { linuxWords, speaks } from '../../linux-words';

describe('the words for Linux', () => {
  it('names the desktop and leaves windows and code alone', () => {
    expect(linuxWords("title=\"Start with Windows\"")).toBe('title="Start with Plasma"');
    expect(linuxWords('Click the pill, or press the Windows key for Start.')).toBe('Click the pill, or press the Meta key for Start.');
    expect(linuxWords("'Windows with live previews: as a grid'")).toBe("'Windows with live previews: as a grid'");
    expect(linuxWords('import { GlassWindows } from "./GlassWindows"')).toBe('import { GlassWindows } from "./GlassWindows"');
    expect(linuxWords('also Win with 1 to 9, or Win + A')).toBe('also Meta with 1 to 9, or Meta + A');
    expect(linuxWords('Move to Recycle Bin')).toBe('Move to Trash');
  });

  it('only touches files that show text', () => {
    expect(speaks('/a/src/components/disks/DisksPage.tsx')).toBe(true);
    expect(speaks('/a/src/lib/credits.ts')).toBe(false);
    expect(speaks('/a/src/lib/health.test.ts')).toBe(false);
  });
});
