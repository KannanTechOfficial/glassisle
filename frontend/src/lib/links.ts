import { notify } from '../stores/notificationStore';
import { invoke } from './bridge';
import { messageOf } from './errors';

/** Opens a file or folder with the app Windows uses for it. */
export function openPath(path: string): void {
  invoke('file_open', { path }).catch((error) => notify('high', 'Could not open', messageOf(error)));
}

/** Opens a web page in the user's browser. The app's own window refuses links that open a new one. */
export function openLink(url: `https://${string}`): void {
  openPath(url);
}
