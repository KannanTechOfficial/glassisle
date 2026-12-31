import type { ControlPageData, ControlRow } from '../components/controls/model';

const row = (id: string, label: string, kind: ControlRow['kind'], note = ''): ControlRow => ({ id, label, note, kind });
const button = (id: string, label: string, more: Partial<{ ask: string; secret: boolean; sure: string; main: boolean }> = {}) => ({ id, label, ask: '', secret: false, sure: '', main: false, ...more });

/** One page with every kind of row, for the browser preview. */
export const mockControl = (id: string): ControlPageData => ({
  live: false,
  sections: [
    { title: '', note: '', rows: [row('on', `Example of ${id}`, { type: 'switch', on: true }, 'What it does')] },
    {
      title: 'Nearby', note: '', rows: [
        row('home', 'Home', { type: 'item', icon: 'wifi', state: 'Connected · Strong', on: true, page: 'network/home', buttons: [button('down', 'Disconnect')] }),
        row('cafe', 'Café', { type: 'item', icon: 'wifi', state: 'Medium', on: false, page: '', buttons: [button('join', 'Join', { ask: 'Password', secret: true, main: true })] }),
      ],
    },
    {
      title: 'More', note: 'Nothing here is real.', rows: [
        row('volume', 'Volume', { type: 'slider', value: 40, min: 0, max: 100, step: 1, suffix: ' %' }),
        row('mode', 'When', { type: 'choice', value: 'a', options: [{ value: 'a', label: 'Always' }, { value: 'b', label: 'Never' }] }),
        row('name', 'Name', { type: 'text', value: 'My PC', placeholder: '', secret: false }),
        row('', 'Now', { type: 'info', value: '6500 K' }),
      ],
    },
  ],
});
