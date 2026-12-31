import { describe, expect, it } from 'vitest';
import { crumbs, isDriveRoot, nameOf, parentOf } from './paths';

describe('paths', () => {
  it('reads those of Windows and of Linux', () => {
    expect(nameOf('C:\\Users\\me\\a.txt')).toBe('a.txt');
    expect(nameOf('/home/me/a b.txt')).toBe('a b.txt');
    expect(nameOf('/home/me/odd\\name')).toBe('odd\\name');
    expect(parentOf('C:\\a.txt')).toBe('C:\\');
    expect(parentOf('C:\\Users\\me')).toBe('C:\\Users');
    expect(parentOf('/home/me/')).toBe('/home');
    expect(parentOf('/home')).toBe('/');
    expect([isDriveRoot('/'), isDriveRoot('C:\\'), isDriveRoot('/home')]).toEqual([true, true, false]);
  });

  it('goes from the root to a folder', () => {
    expect(crumbs('C:\\', 'C:\\Users\\me')).toEqual([{ label: 'C:\\', path: 'C:\\' }, { label: 'Users', path: 'C:\\Users' }, { label: 'me', path: 'C:\\Users\\me' }]);
    expect(crumbs('/', '/home/me')).toEqual([{ label: '/', path: '/' }, { label: 'home', path: '/home' }, { label: 'me', path: '/home/me' }]);
    expect(crumbs('/home/me', '/home/me/Videos')).toEqual([{ label: 'me', path: '/home/me' }, { label: 'Videos', path: '/home/me/Videos' }]);
  });
});
