import { describe, expect, it } from 'vitest';
import { WIDGET_DEFAULTS } from '../../lib/widgetDefaults';
import { newItem } from './desk';
import { lyricsPatch } from './lyricsCard';

describe('lyrics on the desktop', () => {
  const note = { ...newItem('note', false, ''), text: 'Mine' };

  it('come alone where nobody has asked for the other cards', () => {
    const patch = lyricsPatch(WIDGET_DEFAULTS);
    expect(patch).toMatchObject({ lyrics: true, desktopOn: true, desktopShown: 'idle' });
    expect(patch.desktopItems?.map(({ kind }) => kind)).toEqual(['lyrics']);
  });
  it('never take away what somebody has made', () => {
    for (const desktopOn of [true, false]) {
      const patch = lyricsPatch({ ...WIDGET_DEFAULTS, desktopOn, desktopItems: [note] });
      expect(patch.desktopItems?.map(({ kind }) => kind)).toEqual(['note', 'lyrics']);
      expect(patch.desktopItems?.[0]).toEqual(note);
    }
  });
  it('go again and leave the rest', () => {
    const on = { ...WIDGET_DEFAULTS, desktopOn: true, lyrics: true, desktopItems: [note, newItem('lyrics', false, '')] };
    expect(lyricsPatch(on)).toEqual({ desktopItems: [note] });
  });
});
