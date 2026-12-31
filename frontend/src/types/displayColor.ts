/** Display colours, as `core-color` speaks of them. */

export interface Grade {
  /** 50 to 150, 100 changes nothing. */
  brightness: number;
  contrast: number;
  /** 50 to 200 hundredths; higher makes the middle tones brighter. */
  gamma: number;
  gammaRed: number;
  gammaGreen: number;
  gammaBlue: number;
  /** -100 (cool) to 100 (warm). */
  temperature: number;
  /** -100 (green) to 100 (magenta). */
  tint: number;
  shadows: number;
  midtones: number;
  highlights: number;
  blackLevel: number;
  /** 0 to 100, 50 is the driver's own; null leaves it as it was. */
  vibrance: number | null;
  /** Degrees; null leaves it as it was. */
  hue: number | null;
}

export interface DriverLevel {
  /** The value without this app. */
  was: number;
  default: number;
  min: number;
  max: number;
}

export interface Monitor {
  key: string;
  number: number;
  name: string;
  adapter: string;
  primary: boolean;
  x: number;
  y: number;
  width: number;
  height: number;
  on: boolean;
  grade: Grade;
  /** HDR or automatic colour management: Windows ignores the ramp. */
  advancedColor: boolean;
  vibrance: DriverLevel | null;
  hue: DriverLevel | null;
  driverNote: string | null;
  error: string | null;
}

export interface Preset {
  name: string;
  grade: Grade;
}

export interface DisplayColorState {
  monitors: Monitor[];
  presets: Preset[];
  confirm: { seconds: number; keys: string[] } | null;
}
