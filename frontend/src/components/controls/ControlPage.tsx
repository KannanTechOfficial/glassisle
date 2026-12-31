import {
  AppWindow, ArrowLeft, Bluetooth, Cable, ChevronRight, CircleArrowUp, Container, File, Gamepad2, HardDrive, Headphones, Key, Keyboard, Laptop, Lock, Monitor, Mouse, Phone, Plus,
  Printer, QrCode, RefreshCw, Search, Shield, Smartphone, Trash2, Usb, User, Volume2, Wifi, Workflow,
} from 'lucide-react';
import { useCallback, useEffect, useId, useRef, useState } from 'react';
import type { ComponentType, CSSProperties, FormEvent } from 'react';
import { cn } from '../../lib/cn';
import { invoke } from '../../lib/bridge';
import { notify } from '../../stores/notificationStore';
import type { ControlId } from '../../types/models';
import { Button, ConfirmDialog, Dialog, GlassCard, IconButton, SegmentedControl, Skeleton, Switch } from '../ui';
import type { ControlButton, ControlPageData, ControlRow, ControlSection } from './model';
import { asSegments, stepsOf } from './model';

const ICONS: Record<string, ComponentType<{ size?: number; className?: string; 'aria-hidden'?: boolean }>> = {
  add: Plus, bluetooth: Bluetooth, cable: Cable, desktop: Monitor, file: File, headphones: Headphones, key: Key, keyboard: Keyboard, lock: Lock,
  mouse: Mouse, phone: Smartphone, printer: Printer, screen: Monitor, search: Search, shield: Shield, user: User, vpn: Shield, wifi: Wifi, call: Phone,
  app: AppWindow, automation: Workflow, container: Container, disk: HardDrive, eject: Usb, gamepad: Gamepad2, laptop: Laptop, qr: QrCode, refresh: RefreshCw,
  remove: Trash2, speaker: Volume2, update: CircleArrowUp,
};

/** How often a page that changes by itself is read again. */
const LIVE_MS = 1500;

type Act = (row: string, action: string, value: string) => Promise<boolean>;

const messageOf = (error: unknown) => (error instanceof Error ? error.message : String(error));

/**
 * One page of the system. What is on it comes from the backend
 * (`core-control`), which describes every row; here they are only drawn.
 */
export function ControlPage({ id }: { id: ControlId }) {
  // A thing on the page that has one of its own, as a saved network.
  const [inside, setInside] = useState<{ page: string; label: string } | null>(null);
  const shown = inside?.page ?? id;
  const [data, setData] = useState<ControlPageData | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  // Only the answer to the last question counts.
  const asked = useRef(0);

  const load = useCallback(async () => {
    const turn = (asked.current += 1);
    try {
      const next = await invoke<ControlPageData>('control_page', { id: shown });
      if (turn !== asked.current) return;
      setData(next);
      setError(null);
    } catch (reason) {
      if (turn !== asked.current) return;
      setError(messageOf(reason));
    }
  }, [shown]);

  useEffect(() => {
    setData(null);
    setError(null);
    void load();
    // Something else may have changed it while the window was behind.
    const again = () => void load();
    window.addEventListener('focus', again);
    return () => {
      asked.current += 1;
      window.removeEventListener('focus', again);
    };
  }, [load]);

  const live = data?.live ?? false;
  useEffect(() => {
    if (!live) return;
    const timer = window.setInterval(() => {
      if (!document.hidden) void load();
    }, LIVE_MS);
    return () => window.clearInterval(timer);
  }, [live, load]);

  const act: Act = async (row, action, value) => {
    setBusy(row);
    try {
      const said = await invoke<string>('control_act', { page: shown, row, action, value });
      if (said) notify('low', said);
      return true;
    } catch (reason) {
      notify('high', 'That did not work', messageOf(reason));
      return false;
    } finally {
      await load();
      setBusy(null);
    }
  };

  return (
    <div className="flex max-w-[860px] flex-col gap-4">
      {inside && (
        <div className="flex items-center gap-2">
          <IconButton icon={ArrowLeft} label="Back" onClick={() => setInside(null)} />
          <h2 className="truncate text-[15px] font-semibold text-text">{inside.label}</h2>
        </div>
      )}
      {error !== null && (
        <GlassCard>
          <p role="alert" className="text-[13px] text-text">{error}</p>
          <Button icon={RefreshCw} className="mt-3 self-start" onClick={() => void load()}>Try again</Button>
        </GlassCard>
      )}
      {data === null && error === null && <Skeleton className="h-48 w-full" />}
      {error === null && data?.sections.map((section, index) => (
        <SectionCard key={`${index}:${section.title}`} section={section} busy={busy} act={act} onOpen={(page, label) => setInside({ page, label })} />
      ))}
    </div>
  );
}

/** The component of a route: it keeps its page while it fades out. */
export const controlPage = (id: ControlId) => () => <ControlPage id={id} />;

function SectionCard({ section, busy, act, onOpen }: { section: ControlSection; busy: string | null; act: Act; onOpen: (page: string, label: string) => void }) {
  return (
    <GlassCard {...(section.title ? { title: section.title } : { 'aria-label': 'Settings' })} {...(section.note ? { subtitle: section.note } : {})}>
      <ul className="flex flex-col divide-y divide-[var(--border)]">
        {section.rows.map((row, index) => (
          <li key={row.id || `${index}:${row.label}`} className={cn('py-3 first:pt-0 last:pb-0 transition-opacity', busy !== null && busy === row.id && 'opacity-60')}>
            <RowView row={row} busy={busy !== null} act={act} onOpen={onOpen} />
          </li>
        ))}
      </ul>
    </GlassCard>
  );
}

function RowView({ row, busy, act, onOpen }: { row: ControlRow; busy: boolean; act: Act; onOpen: (page: string, label: string) => void }) {
  const { kind } = row;
  const take = (value: string) => void act(row.id, '', value);
  switch (kind.type) {
    case 'switch':
      return <Line row={row}><SwitchRow label={row.label} on={kind.on} busy={busy} onChange={take} /></Line>;
    case 'slider':
      return <Line row={row}><SliderRow label={row.label} {...kind} onTake={take} /></Line>;
    case 'choice':
      return (
        <Line row={row}>
          {asSegments(kind.options) ? (
            <SegmentedControl size="sm" label={row.label} options={kind.options} value={kind.value} onChange={take} />
          ) : (
            <select className="field h-8 w-[260px] max-w-full text-[12.5px]" aria-label={row.label} value={kind.value} disabled={busy} onChange={(event) => take(event.target.value)}>
              {kind.options.map((option) => <option key={option.value} value={option.value}>{option.label}</option>)}
            </select>
          )}
        </Line>
      );
    case 'text':
      return <Line row={row}><TextRow key={kind.value} label={row.label} {...kind} busy={busy} onTake={(value) => act(row.id, '', value)} /></Line>;
    case 'info':
      return <Line row={row}><span className="select-text text-right text-[12.5px] text-muted">{kind.value}</span></Line>;
    case 'picture':
      return (
        <div className="flex flex-col items-start gap-2">
          <Label row={row} />
          {/* As a picture, so that nothing in it can run. */}
          <img src={`data:image/svg+xml;utf8,${encodeURIComponent(kind.svg)}`} alt={row.label} className="h-48 w-48 rounded-[14px] bg-white p-3" />
        </div>
      );
    case 'item':
      return <ItemRow row={row} kind={kind} busy={busy} act={act} onOpen={onOpen} />;
  }
}

function Label({ row }: { row: ControlRow }) {
  return (
    <div className="min-w-0">
      <p className="truncate text-[13px] font-medium text-text">{row.label}</p>
      {row.note && <p className="text-[11.5px] leading-snug text-muted">{row.note}</p>}
    </div>
  );
}

function Line({ row, children }: { row: ControlRow; children: React.ReactNode }) {
  return (
    <div className="flex min-h-[30px] flex-wrap items-center justify-between gap-x-4 gap-y-2">
      <Label row={row} />
      <div className="ml-auto flex min-w-0 max-w-full items-center">{children}</div>
    </div>
  );
}

/** Shows the new state at once, and goes back if the system says otherwise. */
function SwitchRow({ label, on, busy, onChange }: { label: string; on: boolean; busy: boolean; onChange: (value: string) => void }) {
  const [wanted, setWanted] = useState<boolean | null>(null);
  useEffect(() => {
    if (!busy) setWanted(null);
  }, [busy, on]);
  const shown = wanted ?? on;
  return (
    <Switch
      label={label} checked={shown} disabled={busy}
      onChange={() => {
        setWanted(!shown);
        onChange(String(!shown));
      }}
    />
  );
}

function SliderRow({ label, value, min, max, step, suffix, onTake }: {
  label: string; value: number; min: number; max: number; step: number; suffix: string; onTake: (value: string) => void;
}) {
  const [moved, setMoved] = useState<number | null>(null);
  useEffect(() => setMoved(null), [value]);
  const shown = moved ?? value;
  const commit = () => {
    if (moved !== null && moved !== value) onTake(String(moved));
  };
  const at = `${((shown - min) / (max - min)) * 100}%`;
  const text = `${shown.toFixed(stepsOf(step))}${suffix}`;
  return (
    <div className="flex w-[260px] max-w-full items-center gap-3">
      <input
        type="range" min={min} max={max} step={step} value={shown} aria-label={label} aria-valuetext={text}
        className="grade-range min-w-0 flex-1" style={{ '--from': '0%', '--to': at } as CSSProperties}
        onChange={(event) => setMoved(Number(event.target.value))}
        onPointerUp={commit} onKeyUp={commit} onBlur={commit}
      />
      <span className="tabular w-[58px] shrink-0 text-right text-[12.5px] font-semibold text-text">{text}</span>
    </div>
  );
}

/** Nothing is taken before Save or Enter: some of it asks for a password. */
function TextRow({ label, value, placeholder, secret, busy, onTake }: {
  label: string; value: string; placeholder: string; secret: boolean; busy: boolean; onTake: (value: string) => Promise<boolean>;
}) {
  const [typed, setTyped] = useState(value);
  const changed = typed !== value;
  const submit = (event: FormEvent) => {
    event.preventDefault();
    if (changed && !busy) void onTake(typed);
  };
  return (
    <form onSubmit={submit} className="flex w-[320px] max-w-full items-center gap-2">
      <input
        className="field h-8 min-w-0 flex-1 text-[12.5px]" aria-label={label} type={secret ? 'password' : 'text'} autoComplete="off" spellCheck={false}
        value={typed} placeholder={placeholder}
        onChange={(event) => setTyped(event.target.value)}
        onKeyDown={(event) => {
          if (event.key === 'Escape') setTyped(value);
        }}
      />
      {changed && <Button type="submit" size="sm" variant="primary" disabled={busy}>Save</Button>}
    </form>
  );
}

function ItemRow({ row, kind, busy, act, onOpen }: {
  row: ControlRow; kind: Extract<ControlRow['kind'], { type: 'item' }>; busy: boolean; act: Act; onOpen: (page: string, label: string) => void;
}) {
  const [asking, setAsking] = useState<ControlButton | null>(null);
  const [sure, setSure] = useState<ControlButton | null>(null);
  const Icon = ICONS[kind.icon] ?? Monitor;
  const press = (button: ControlButton) => {
    if (button.sure) setSure(button);
    else if (button.ask) setAsking(button);
    else void act(row.id, button.id, '');
  };
  return (
    <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
      <span
        className={cn('grid h-9 w-9 shrink-0 place-items-center rounded-[11px]', kind.on ? 'text-accent' : 'text-muted')}
        style={{ background: kind.on ? 'rgb(var(--accent-rgb) / 0.14)' : 'var(--surface-sunken)' }}
      >
        <Icon size={17} aria-hidden />
      </span>
      <div className="min-w-0 flex-1 basis-[180px]">
        <p className="truncate text-[13px] font-medium text-text">{row.label}</p>
        {(kind.state || row.note) && <p className="text-[11.5px] leading-snug text-muted">{[kind.state, row.note].filter(Boolean).join(' · ')}</p>}
      </div>
      <div className="flex flex-wrap items-center justify-end gap-1.5">
        {kind.buttons.map((button) => (
          <Button key={button.id} size="sm" variant={button.main ? 'primary' : 'ghost'} disabled={busy} onClick={() => press(button)} aria-label={`${button.label}: ${row.label}`}>
            {button.label}
          </Button>
        ))}
        {kind.page && <IconButton icon={ChevronRight} label={`More: ${row.label}`} onClick={() => onOpen(kind.page, row.label)} />}
      </div>
      {asking && (
        <AskDialog
          button={asking} about={row.label} onClose={() => setAsking(null)}
          onTake={(value) => {
            setAsking(null);
            void act(row.id, asking.id, value);
          }}
        />
      )}
      <ConfirmDialog
        open={sure !== null} title={sure?.label ?? ''} body={sure?.sure ?? ''} confirmLabel={sure?.label ?? ''} tone="danger"
        onCancel={() => setSure(null)}
        onConfirm={() => {
          if (sure) void act(row.id, sure.id, '');
          setSure(null);
        }}
      />
    </div>
  );
}

function AskDialog({ button, about, onClose, onTake }: { button: ControlButton; about: string; onClose: () => void; onTake: (value: string) => void }) {
  const [typed, setTyped] = useState('');
  const field = useRef<HTMLInputElement>(null);
  const form = useId();
  return (
    <Dialog
      open onClose={onClose} title={about} width="sm" initialFocusRef={field}
      footer={
        <>
          <Button variant="ghost" onClick={onClose}>Cancel</Button>
          <Button variant="primary" type="submit" form={form} disabled={typed === ''}>{button.label}</Button>
        </>
      }
    >
      <form
        id={form}
        onSubmit={(event) => {
          event.preventDefault();
          if (typed !== '') onTake(typed);
        }}
      >
        <label className="flex flex-col gap-1.5 text-[12.5px] text-muted">
          {button.ask}
          <input ref={field} className="field h-9 text-[13px]" type={button.secret ? 'password' : 'text'} autoComplete="off" spellCheck={false} value={typed} onChange={(event) => setTyped(event.target.value)} />
        </label>
      </form>
    </Dialog>
  );
}
