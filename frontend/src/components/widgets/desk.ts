import {
  BatteryMedium, CalendarDays, Clock, CloudSun, Cpu, FolderOpen, Image, ListTodo, MicVocal, Music, Power, StickyNote, Type,
} from 'lucide-react';
import type { LucideIcon } from 'lucide-react';
import type { DeskAnchor, DeskItem, DeskKind, DeskSize, DeskStyle, WidgetScreen } from '../../types/widgets';

/*
 * Cards on the desktop and the lock screen: what there is, and where a card
 * lies. The widgets work it out in the same way (core/src/desk.rs), so what
 * the editor shows is what the desktop shows. Everything here is in pixels of
 * the screen.
 */

export interface Box {
  x: number;
  y: number;
  w: number;
  h: number;
}

/** Places are kept in ten-thousandths of the free part of the screen. */
const WHOLE = 10_000;
/** The free part of the screen the sizes are meant for. */
export const MEANT = { w: 1920, h: 1000 };
const GAP = 12;
const GRID = 12;
/** From how far away a card is drawn to a line. */
const PULL = 9;
export const MOST_CARDS = 40;
export const TEXT_MOST = 2000;

export interface KindInfo {
  id: DeskKind;
  label: string;
  hint: string;
  icon: LucideIcon;
  /** Windows has its own clock there, and nothing can be clicked. */
  lock: boolean;
  /** Anybody who sees the lock screen can read it. */
  personal?: boolean;
}

export const KINDS: KindInfo[] = [
  { id: 'title', label: 'Title', hint: 'The day of the week, or your own words, in very large letters', icon: Type, lock: true },
  { id: 'clock', label: 'Clock', hint: 'Time and date, with seconds if you like', icon: Clock, lock: false },
  { id: 'calendar', label: 'Calendar', hint: 'This month, with a dot for days with plans', icon: CalendarDays, lock: true },
  { id: 'todo', label: 'To do', hint: 'Your list from the home panel, to tick off', icon: ListTodo, lock: true, personal: true },
  { id: 'note', label: 'Note', hint: 'Click it and write', icon: StickyNote, lock: true, personal: true },
  { id: 'weather', label: 'Weather', hint: 'For your town', icon: CloudSun, lock: true },
  { id: 'music', label: 'Music', hint: 'What is playing, with buttons', icon: Music, lock: false },
  { id: 'system', label: 'System', hint: 'Processor, memory and disk', icon: Cpu, lock: false },
  { id: 'batteries', label: 'Batteries', hint: 'This PC and your wireless devices', icon: BatteryMedium, lock: true },
  { id: 'power', label: 'Power buttons', hint: 'Shut down, sleep and restart', icon: Power, lock: false },
  { id: 'picture', label: 'Photo', hint: 'A picture from your PC', icon: Image, lock: false },
  { id: 'folder', label: 'App folder', hint: 'Apps in a group, as on a phone, as large as an icon. Drag shortcuts onto it on the desktop, or right-click an app in Start', icon: FolderOpen, lock: false },
  { id: 'lyrics', label: 'Lyrics', hint: 'The words of the song in large letters, word by word. Nothing of it is there while nothing is sung', icon: MicVocal, lock: false },
];
export const kindInfo = (kind: DeskKind): KindInfo => KINDS.find(({ id }) => id === kind) ?? KINDS[0]!;

const ANCHORS: DeskAnchor[] = ['top-left', 'top', 'top-right', 'left', 'middle', 'right', 'bottom-left', 'bottom', 'bottom-right'];

/** Units of a card on a screen of `MEANT`. A title is as wide as its text; the painted picture says how wide. */
export function sizeOf(kind: DeskKind, size: DeskSize): [number, number] {
  const [one, two] = [168, 348];
  const sizes: Record<DeskSize, [number, number]> = (() => {
    switch (kind) {
      case 'title': return { small: [500, 66], medium: [780, 108], large: [1230, 172] };
      case 'clock': return { small: [one, 108], medium: [two, one], large: [528, 258] };
      case 'calendar': return { small: [one, one], medium: [258, 258], large: [two, two] };
      case 'music': return { small: [one, one], medium: [two, 132], large: [two, two] };
      case 'system': return { small: [one, one], medium: [two, one], large: [two, 258] };
      case 'power': return { small: [40, 120], medium: [54, 162], large: [74, 222] };
      case 'lyrics': return { small: [460, 132], medium: [720, 176], large: [1040, 232] };
      // Its name stands below it.
      // The small one is as large as an icon of Windows.
      case 'folder': return { small: [76, 99], medium: [one, one + 26], large: [two, one + 26] };
      case 'picture': return { small: [one, one], medium: [two, 258], large: [528, two] };
      default: return { small: [one, one], medium: [two, one], large: [two, two] };
    }
  })();
  return sizes[size];
}

/** Pixels for one unit of a card. `dpi`: the scale of Windows on that screen; 96 is 100 %. */
export function unitOf(area: Box, dpi = 96): number {
  const scale = dpi / 96;
  return scale * Math.max(0.5, Math.min(2, area.w / scale / MEANT.w, area.h / scale / MEANT.h));
}

/** The free part of a screen, seen from its corner. On the lock screen there are no bars. */
export function areaOf(screen: Pick<WidgetScreen, 'x' | 'y' | 'width' | 'height' | 'work'>, lock: boolean): Box {
  if (lock || !screen.work) return { x: 0, y: 0, w: screen.width, h: screen.height };
  const [x, y, w, h] = screen.work;
  return { x: x - screen.x, y: y - screen.y, w, h };
}

/** Which part of the way from left to right and from top to bottom an anchor is at. */
function along(anchor: DeskAnchor): [number, number] {
  const n = Math.max(0, ANCHORS.indexOf(anchor));
  return [(n % 3) / 2, Math.floor(n / 3) / 2];
}

/** Moved as little as it takes to be in `area`. */
export function inside(box: Box, area: Box): Box {
  return {
    ...box,
    x: Math.max(area.x, Math.min(box.x, area.x + area.w - box.w)),
    y: Math.max(area.y, Math.min(box.y, area.y + area.h - box.h)),
  };
}

/** Where a card of this size lies. */
export function place(item: Pick<DeskItem, 'anchor' | 'x' | 'y'>, [w, h]: [number, number], area: Box): Box {
  const [ax, ay] = along(item.anchor);
  return inside({ x: area.x + (area.w - w) * ax + (item.x / WHOLE) * area.w, y: area.y + (area.h - h) * ay + (item.y / WHOLE) * area.h, w, h }, area);
}

/** A card was moved to `box`: it belongs to whatever is nearest now. */
export function put(box: Box, area: Box): Pick<DeskItem, 'anchor' | 'x' | 'y'> {
  const third = (middle: number, from: number, length: number) => Math.min(2, Math.max(0, Math.floor(((middle - from) / length) * 3)));
  const anchor = ANCHORS[third(box.y + box.h / 2, area.y, area.h) * 3 + third(box.x + box.w / 2, area.x, area.w)]!;
  const [ax, ay] = along(anchor);
  const share = (distance: number, length: number) => Math.max(-WHOLE, Math.min(WHOLE, Math.round((distance / length) * WHOLE))) || 0;
  return { anchor, x: share(box.x - area.x - (area.w - box.w) * ax, area.w), y: share(box.y - area.y - (area.h - box.h) * ay, area.h) };
}

/** Draws a card that is being moved to the edges and middles of the others and of the screen, or else to a grid. */
export function snap(box: Box, others: Box[], area: Box, unit: number): Box {
  const gap = GAP * unit;
  const axis = (at: number, length: number, start: number, room: number, lines: number[]) => {
    const grid = GRID * unit;
    const near = lines.filter((line) => Math.abs(line - at) <= PULL * unit).sort((a, b) => Math.abs(a - at) - Math.abs(b - at))[0];
    const to = near ?? start + Math.round((at - start) / grid) * grid;
    return Math.max(start, Math.min(to, start + room - length));
  };
  const xs = others.flatMap((o) => [o.x, o.x + o.w - box.w, o.x + o.w + gap, o.x - gap - box.w, o.x + (o.w - box.w) / 2]);
  const ys = others.flatMap((o) => [o.y, o.y + o.h - box.h, o.y + o.h + gap, o.y - gap - box.h, o.y + (o.h - box.h) / 2]);
  return {
    ...box,
    x: axis(box.x, box.w, area.x, area.w, [area.x + (area.w - box.w) / 2, ...xs]),
    y: axis(box.y, box.h, area.y, area.h, [area.y + (area.h - box.h) / 2, ...ys]),
  };
}

/** A place for a new card that covers as little of the others as possible, looking from the middle outwards. */
export function freePlace([w, h]: [number, number], others: Box[], area: Box): Box {
  const middle = { x: area.x + (area.w - w) / 2, y: area.y + (area.h - h) / 2, w, h };
  const step = area.w / 24;
  let best = { cost: Infinity, box: inside(middle, area) };
  for (let row = -8; row <= 8; row += 1) {
    for (let column = -12; column <= 12; column += 1) {
      const box = inside({ ...middle, x: middle.x + column * step, y: middle.y + row * step }, area);
      const covered = others.reduce((sum, o) => sum + Math.max(0, Math.min(box.x + w, o.x + o.w) - Math.max(box.x, o.x)) * Math.max(0, Math.min(box.y + h, o.y + o.h) - Math.max(box.y, o.y)), 0);
      const cost = covered * 1000 + Math.hypot(box.x - middle.x, box.y - middle.y);
      if (cost < best.cost) best = { cost, box };
    }
  }
  return best.box;
}

/** A new card, without a place yet. */
export function newItem(kind: DeskKind, lock: boolean, screen: string): DeskItem {
  const style: DeskStyle = kind === 'title' || kind === 'power' || kind === 'lyrics' ? 'plain' : kind === 'folder' ? 'glass' : 'dark';
  return { kind, lock, screen, anchor: 'middle', x: 0, y: 0, size: kind === 'folder' ? 'small' : 'medium', style, text: '', file: '', seconds: kind === 'clock', edited: 0, apps: [] };
}

/** What a text field may hold; the widgets refuse other signs. */
export function cleanText(text: string): string {
  return Array.from(text.replace(/\r\n?/g, '\n').replace(/\t/g, ' '))
    .filter((sign) => sign === '\n' || !/\p{Cc}/u.test(sign))
    .slice(0, TEXT_MOST)
    .join('');
}

/** Now, as the widgets write it down: seconds on the user's own clock. */
export const localSeconds = (now = new Date()) => Math.floor(now.getTime() / 1000) - now.getTimezoneOffset() * 60;

/** The cards as they come, but with the notes the user has written. */
export function startOver(items: DeskItem[], defaults: DeskItem[]): DeskItem[] {
  const written = items.filter(({ kind, text }) => kind === 'note' && text.trim() !== '');
  const first = written.findIndex(({ lock }) => !lock);
  const kept = written.filter((_, index) => index !== first);
  const cards = defaults.map((item) => (item.kind === 'note' && first >= 0 ? { ...item, text: written[first]!.text, edited: written[first]!.edited } : item));
  return [...cards, ...kept].slice(0, MOST_CARDS);
}
