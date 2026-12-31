import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const invoke = vi.fn();
vi.mock('../../lib/bridge', () => ({ invoke: (...args: unknown[]) => invoke(...args) }));

import { ControlPage } from './ControlPage';
import { asSegments, stepsOf } from './model';

const button = { id: 'join', label: 'Join', ask: '', secret: false, sure: '', main: true };
const PAGE = {
  live: false,
  sections: [{
    title: 'Things', note: '',
    rows: [
      { id: 'on', label: 'Wi-Fi', note: '', kind: { type: 'switch', on: false } },
      { id: 'name', label: 'Name', note: '', kind: { type: 'text', value: 'old', placeholder: '', secret: false } },
      { id: 'home', label: 'Home', note: '', kind: { type: 'item', icon: 'wifi', state: 'Nearby', on: false, page: 'network/1', buttons: [{ ...button, ask: 'Password', secret: true }, { ...button, id: 'forget', label: 'Forget', main: false, sure: 'Forget Home?' }] } },
    ],
  }],
};
const acts = () => invoke.mock.calls.filter(([command]) => command === 'control_act').map(([, args]) => args as unknown);

describe('a page of the system', () => {
  beforeEach(() => {
    invoke.mockReset();
    invoke.mockImplementation((command: string) => Promise.resolve(command === 'control_page' ? PAGE : ''));
  });

  it('sends back which row was used', async () => {
    render(<ControlPage id="network" />);
    fireEvent.click(await screen.findByRole('switch', { name: 'Wi-Fi' }));
    await waitFor(() => expect(acts()).toEqual([{ page: 'network', row: 'on', action: '', value: 'true' }]));
  });

  it('takes a text only when it is saved', async () => {
    render(<ControlPage id="network" />);
    const field = await screen.findByRole('textbox', { name: 'Name' });
    fireEvent.change(field, { target: { value: 'new' } });
    fireEvent.blur(field);
    expect(acts()).toEqual([]);
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(acts()).toEqual([{ page: 'network', row: 'name', action: '', value: 'new' }]));
  });

  it('asks for a password, and before something is lost', async () => {
    render(<ControlPage id="network" />);
    fireEvent.click(await screen.findByRole('button', { name: 'Join: Home' }));
    const field = await screen.findByLabelText('Password');
    expect(field).toHaveProperty('type', 'password');
    fireEvent.change(field, { target: { value: 'secret' } });
    fireEvent.click(screen.getByRole('button', { name: 'Join' }));
    await waitFor(() => expect(acts()).toEqual([{ page: 'network', row: 'home', action: 'join', value: 'secret' }]));
    fireEvent.click(await screen.findByRole('button', { name: 'Forget: Home' }));
    expect(await screen.findByText('Forget Home?')).toBeTruthy();
    expect(acts()).toHaveLength(1);
  });

  it('opens the page of one thing, and says when a page cannot be read', async () => {
    render(<ControlPage id="network" />);
    fireEvent.click(await screen.findByRole('button', { name: 'More: Home' }));
    await waitFor(() => expect(invoke).toHaveBeenLastCalledWith('control_page', { id: 'network/1' }));
    invoke.mockRejectedValue(new Error('No adapter'));
    fireEvent.click(screen.getByRole('button', { name: 'Back' }));
    expect((await screen.findByRole('alert')).textContent).toBe('No adapter');
  });
});

describe('how a choice is shown', () => {
  it('has few and short ones side by side', () => {
    const of = (...labels: string[]) => labels.map((label) => ({ value: label, label }));
    expect(asSegments(of('Off', 'On'))).toBe(true);
    expect(asSegments(of('a', 'b', 'c', 'd', 'e'))).toBe(false);
    expect(asSegments(of('A very long name of something', 'Another very long name'))).toBe(false);
    expect(stepsOf(0.25)).toBe(2);
    expect(stepsOf(5)).toBe(0);
  });
});
