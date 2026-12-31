/** What a page of the system is made of (matches `core_control::Page`). */
export interface ControlPageData {
  sections: ControlSection[];
  /** It changes by itself, so it is read again while it is shown. */
  live: boolean;
}

export interface ControlSection {
  title: string;
  note: string;
  rows: ControlRow[];
}

export interface ControlChoice {
  value: string;
  label: string;
}

export interface ControlButton {
  id: string;
  label: string;
  /** What has to be typed first. */
  ask: string;
  secret: boolean;
  /** A question that comes first. */
  sure: string;
  main: boolean;
}

export type ControlKind =
  | { type: 'switch'; on: boolean }
  | { type: 'slider'; value: number; min: number; max: number; step: number; suffix: string }
  | { type: 'choice'; value: string; options: ControlChoice[] }
  | { type: 'text'; value: string; placeholder: string; secret: boolean }
  | { type: 'item'; icon: string; state: string; on: boolean; buttons: ControlButton[]; page: string }
  | { type: 'info'; value: string }
  | { type: 'picture'; svg: string };

export interface ControlRow {
  id: string;
  label: string;
  note: string;
  kind: ControlKind;
}

/** Few and short ones stand next to each other; the others are in a list. */
export const asSegments = (options: ControlChoice[]): boolean =>
  options.length > 1 && options.length <= 4 && options.reduce((sum, { label }) => sum + label.length + 4, 0) <= 52;

/** Digits after the point that a step needs. */
export const stepsOf = (step: number): number => (Number.isInteger(step) ? 0 : (String(step).split('.')[1]?.length ?? 0));
