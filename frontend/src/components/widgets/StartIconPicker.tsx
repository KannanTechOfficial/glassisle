import { useState } from 'react';
import { FolderOpen } from 'lucide-react';
import { cn } from '../../lib/cn';
import { invoke } from '../../lib/bridge';
import { messageOf } from '../../lib/errors';
import { useWidgetsStore } from '../../stores/widgetsStore';
import { onRadioKeys } from '../ui/radioKeys';

/** The same drawings as in the widgets (ui.rs, `mark`), in units of a button 24 wide. */
const CHOICES = [
  { value: '', label: 'Smooth', cells: [[4, 4], [13, 4], [4, 13], [13, 13]], size: 7, round: 2.6 },
  { value: 'windows', label: 'Windows', cells: [[4, 4], [12.5, 4], [4, 12.5], [12.5, 12.5]], size: 7.5, round: 0.6 },
  { value: 'dots', label: 'Dots', cells: [4, 10.25, 16.5].flatMap((y) => [4, 10.25, 16.5].map((x) => [x, y])), size: 3.5, round: 1.75 },
] as const;

/** What is on the Start button of the bar: one of ours, or a picture of the user. */
export function StartIconPicker({ value }: { value: string }) {
  const set = useWidgetsStore((s) => s.set);
  const [error, setError] = useState<string | null>(null);
  const own = value !== '' && value !== 'windows' && value !== 'dots';
  const chip = (on: boolean) => cn('inline-flex h-9 items-center gap-2 rounded-full border px-3 text-[12px] font-medium transition-colors', on ? 'border-accent text-text' : 'border-[var(--border)] text-muted hover:text-text');
  const choose = async () => {
    setError(null);
    try {
      const file = await invoke<string | null>('widgets_choose_picture');
      if (file) set('startIcon', file);
    } catch (failure) {
      setError(messageOf(failure));
    }
  };
  return (
    <div className="flex flex-col items-end gap-1.5">
      <div className="flex flex-wrap items-center justify-end gap-2">
        <div role="radiogroup" aria-label="Icon of the Start button" onKeyDown={onRadioKeys} className="contents">
          {CHOICES.map(({ value: choice, label, cells, size, round }, index) => (
            <button key={choice} type="button" role="radio" aria-checked={value === choice} tabIndex={value === choice || (own && index === 0) ? 0 : -1} className={chip(value === choice)} onClick={() => set('startIcon', choice)}>
              <svg width={18} height={18} viewBox="0 0 24 24" aria-hidden className="text-accent">
                {cells.map(([x, y]) => <rect key={`${x} ${y}`} x={x} y={y} width={size} height={size} rx={round} fill="currentColor" />)}
              </svg>
              {label}
            </button>
          ))}
        </div>
        <button type="button" aria-pressed={own} className={chip(own)} onClick={() => void choose()}>
          <FolderOpen size={14} aria-hidden /> {own ? (value.split(/[\\/]/).pop() ?? 'Your picture') : 'Your picture'}
        </button>
      </div>
      {error && <p role="alert" className="text-[11.5px] text-bad">{error}</p>}
    </div>
  );
}
