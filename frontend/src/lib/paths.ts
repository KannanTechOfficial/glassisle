/** Paths of Windows (`C:\\Users`) and of Linux (`/home`). */

const SLASHES = /[\\/]+$/;
const signOf = (path: string) => (path.startsWith('/') ? '/' : '\\');

/** The last part: the name of the file or folder. */
export function nameOf(path: string): string {
  const parts = path.replace(SLASHES, '').split(signOf(path));
  return parts[parts.length - 1] || path;
}

/** The folder it is in; a drive or `/` stays itself. */
export function parentOf(path: string): string {
  const sign = signOf(path);
  const trimmed = path.replace(SLASHES, '');
  const index = trimmed.lastIndexOf(sign);
  if (index < 0) return path;
  const least = sign === '/' ? 0 : 2;
  return index > least ? trimmed.slice(0, index) : trimmed.slice(0, index + 1);
}

/** `C:\\`, or `/`. */
export const isDriveRoot = (path: string): boolean => path === '/' || /^[a-z]:\\?$/i.test(path);

/** Each folder on the way from `root` to `current`. */
export function crumbs(root: string, current: string): { label: string; path: string }[] {
  const sign = signOf(root);
  const base = root.replace(SLASHES, '');
  const rest = current.length > base.length ? current.slice(base.length) : '';
  const out = [{ label: isDriveRoot(root) ? `${base}${sign}` : nameOf(root), path: root }];
  let path = base;
  for (const part of rest.split(sign).filter(Boolean)) {
    path = `${path}${sign}${part}`;
    out.push({ label: part, path });
  }
  return out;
}
