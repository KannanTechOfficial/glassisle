import { ExternalLink, Moon } from 'lucide-react';
import type { ReactNode } from 'react';
import { cn } from '../../lib/cn';
import { openPath } from '../../lib/links';
import { useWidgetsStore } from '../../stores/widgetsStore';
import type { WidgetOptions, WidgetScreen } from '../../types/widgets';
import { Button } from '../ui/Button';
import { staysAwake, toggleIdle, toggleScreen, withoutBar } from './screens';
import { Note } from './WidgetsFrame';

interface TileProps {
  screen: WidgetScreen;
  on: boolean;
  last: boolean;
  /** What is switched, and why the last one stays: said by a screen reader and as a tip. */
  what: string;
  needed: string;
  state: string;
  picture: ReactNode;
  onToggle: () => void;
}

/** What a screen has at its edge: the bar, or the taskbar of Windows. */
function Edge({ on, top }: { on: boolean; top: boolean }) {
  return on ? (
    <span className={cn('absolute inset-x-0 flex justify-center gap-1', top ? 'top-1.5' : 'bottom-1.5')}>
      {[18, 34, 18].map((width, index) => (
        <span key={index} className="block h-[7px] rounded-full bg-accent" style={{ width }} />
      ))}
    </span>
  ) : (
    <span className="absolute inset-x-0 bottom-0 flex h-[9px] items-center justify-center gap-1" style={{ background: 'rgb(var(--widget-taskbar-rgb) / 0.9)' }}>
      {[0, 1, 2, 3].map((index) => (
        <span key={index} className="block h-[5px] w-[5px] rounded-[1px]" style={{ background: 'var(--widget-taskbar-icon)' }} />
      ))}
    </span>
  );
}

/** One screen, drawn with what is on it. */
function Tile({ screen, on, last, what, needed, state, picture, onToggle }: TileProps) {
  const name = screen.name || 'Built-in screen';
  return (
    <button
      type="button"
      role="switch"
      aria-checked={on}
      aria-label={`${what} ${screen.number}: ${name}`}
      aria-disabled={last}
      title={last ? needed : undefined}
      onClick={() => !last && onToggle()}
      className={cn('flex min-w-[168px] flex-1 flex-col gap-2.5 rounded-[var(--r-md)] border p-3 text-left transition-colors', on ? 'border-[var(--accent)]' : 'border-border hover:bg-[var(--hover)]', last && 'cursor-default')}
      style={{ background: on ? 'rgb(var(--accent-rgb) / 0.08)' : undefined }}
    >
      <span
        className="relative mx-auto block h-[92px] max-w-full overflow-hidden rounded-[8px] border border-border"
        style={{ aspectRatio: `${screen.width} / ${screen.height}`, background: 'var(--surface-sunken)' }}
        aria-hidden
      >
        <span className="absolute inset-0 grid place-items-center font-display text-[26px] font-semibold text-faint">{screen.number}</span>
        {picture}
      </span>
      <span className="min-w-0">
        <span className="block truncate text-[13px] font-semibold text-text">
          Display {screen.number}: {name}
        </span>
        <span className="block text-[11.5px] text-muted">
          {screen.width} × {screen.height}
          {screen.primary && ', main screen'}
        </span>
        <span className={cn('mt-1 block text-[11.5px] font-medium', on ? 'text-accent' : 'text-muted')}>{state}</span>
      </span>
    </button>
  );
}

/** Which screens have the bar. The others keep the taskbar of Windows. */
export function ScreenPicker({ options }: { options: WidgetOptions }) {
  const screens = useWidgetsStore((s) => s.status?.screens);
  const apply = useWidgetsStore((s) => s.apply);
  if (!screens || screens.length === 0) return <p className="text-[12.5px] text-muted">No screen was found.</p>;
  if (screens.length === 1) {
    const [only] = screens;
    return <p className="text-[12.5px] text-muted">Only {only?.name || 'one screen'} is connected. Connect another one to choose where the bar appears.</p>;
  }
  const off = withoutBar(options, screens);
  const bare = screens.filter((screen) => off.includes(screen.key) && !screen.taskbar);
  return (
    <div className="flex flex-col gap-3">
      <div className="flex flex-wrap gap-2.5">
        {screens.map((screen) => {
          const on = !off.includes(screen.key);
          return (
            <Tile
              key={screen.key} screen={screen} on={on} what="Bar on display" needed="At least one screen needs the bar."
              state={on ? 'Shows the widgets' : 'Shows the Windows taskbar'} picture={<Edge on={on} top={options.edge === 'top'} />}
              last={on && off.length === screens.length - 1}
              onToggle={() => apply(toggleScreen(options, screens, screen.key))}
            />
          );
        })}
      </div>
      {bare.length > 0 && (
        <Note tone="warn">
          <div className="flex flex-wrap items-center justify-between gap-x-4 gap-y-2">
            <span className="min-w-[200px] flex-1">
              Windows is set to show its taskbar on the main screen only, so {bare.map((screen) => `display ${screen.number}`).join(' and ')} would have none. Turn on “Show my taskbar on all displays” in Windows.
            </span>
            <Button size="sm" variant="secondary" icon={ExternalLink} onClick={() => openPath('ms-settings:taskbar')}>
              Taskbar settings
            </Button>
          </div>
        </Note>
      )}
    </div>
  );
}

/** Which screens go idle while nobody uses the PC. The others stay as they are. */
export function IdleScreenPicker({ options }: { options: WidgetOptions }) {
  const screens = useWidgetsStore((s) => s.status?.screens);
  const apply = useWidgetsStore((s) => s.apply);
  if (!screens || screens.length === 0) return <p className="text-[12.5px] text-muted">No screen was found.</p>;
  if (screens.length === 1) {
    const [only] = screens;
    return <p className="text-[12.5px] text-muted">Only {only?.name || 'one screen'} is connected. Connect another one to choose which of them go idle.</p>;
  }
  const awake = staysAwake(options.idleScreensOff, screens);
  return (
    <div className="flex flex-col gap-3">
      <div className="flex flex-wrap gap-2.5">
        {screens.map((screen) => {
          const on = !awake.includes(screen.key);
          return (
            <Tile
              key={screen.key} screen={screen} on={on} what="Idle on display" needed="At least one screen goes idle. Switch the settings above off if none should."
              state={on ? 'Goes idle' : 'Stays as it is'}
              picture={on && <Moon size={16} className="absolute right-1.5 top-1.5 text-accent" />}
              last={on && awake.length === screens.length - 1}
              onToggle={() => apply({ idleScreensOff: toggleIdle(options.idleScreensOff, screens, screen.key) })}
            />
          );
        })}
      </div>
      {options.desktopIcons === 'idle' && <p className="text-[12px] text-muted">Windows keeps all icons of the desktop in one window, so they do what the main screen does.</p>}
    </div>
  );
}

/** Where the locked PC shows its cards. Only Windows can change that. */
export function LockScreenPlace() {
  const screens = useWidgetsStore((s) => s.status?.screens);
  const main = screens?.find((screen) => screen.primary);
  if (!screens || !main) return <p className="text-[12.5px] text-muted">No screen was found.</p>;
  if (screens.length === 1) return <p className="text-[12.5px] text-muted">On {main.name || 'the screen of this PC'}, the only one that is connected.</p>;
  return (
    <div className="flex flex-wrap items-center justify-between gap-x-4 gap-y-2 text-[12.5px] text-muted">
      <span className="min-w-[200px] flex-1">
        Display {main.number}: {main.name || 'Built-in screen'}. Windows shows the lock screen on the main screen only and keeps the others dark. To have it on another one, make that the main screen in Windows.
      </span>
      <Button size="sm" variant="secondary" icon={ExternalLink} onClick={() => openPath('ms-settings:display')}>
        Display settings
      </Button>
    </div>
  );
}
