import { notify } from '../stores/notificationStore';
import { invoke } from './bridge';
import { messageOf } from './errors';

/**
 * Asks Windows to reopen the app with administrator rights. This copy closes
 * by itself after a yes; after a no it stays open and says so.
 */
export function restartAsAdmin(): void {
  invoke('app_restart_elevated').catch((error) => notify('high', 'Could not restart as administrator', messageOf(error)));
}
