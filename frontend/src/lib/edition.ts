/**
 * Which edition this is. The one for the Microsoft Store has its own name and
 * leaves out what the Store does not allow or does itself: updates of the app,
 * and updates of programs by others. `npm run build:store` makes it; see
 * docs/microsoft-store.md.
 */
export const STORE: boolean = import.meta.env.MODE === 'store';

/** The same app for Linux. `linux-words.ts` has what it says differently there. */
export const LINUX: boolean = import.meta.env.MODE === 'linux';

/** The full name, and the short one for the title bar. */
export const APP_NAME = STORE ? 'Desktop Utility & Widgets' : 'GlassIsle';
export const SHORT_NAME = STORE ? 'Desktop Utility' : 'GlassIsle';
