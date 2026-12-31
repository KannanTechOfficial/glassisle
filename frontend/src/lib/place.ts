/**
 * Where the page was when it was let go in the tray (see letGo.ts). The shell
 * gives it to the next page behind the `#` of its address, and forgets it when
 * the app ends: a fresh start begins on the dashboard.
 */
export function placeLeft(): URLSearchParams {
  const hash = typeof window === 'undefined' ? '' : window.location.hash.slice(1);
  return new URLSearchParams(hash.includes('=') ? hash : '');
}

let later = placeLeft().get('later');

/** "Skip for now": this version is offered again after the next start of the app. */
export function askLater(version: string) {
  later = version;
}

export function isForLater(version: string): boolean {
  return later === version;
}

/** The same for the page that comes next. */
export function placeNow(view: string): string {
  return new URLSearchParams({ view, ...(later ? { later } : {}) }).toString();
}
