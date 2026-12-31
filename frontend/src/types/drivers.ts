/** Mirrors crates/core-drivers (camelCase over IPC). */

export type DriverCategory =
  | 'processor'
  | 'display'
  | 'audio'
  | 'network'
  | 'bluetooth'
  | 'storage'
  | 'system'
  | 'usb'
  | 'input'
  | 'printer'
  | 'camera'
  | 'other';

export interface DeviceDriver {
  deviceId: string;
  name: string;
  category: DriverCategory;
  class: string;
  manufacturer: string;
  provider: string;
  version: string;
  date: string | null;
  inf: string;
  signed: boolean;
  signer: string;
  hardwareIds: string[];
  problemCode: number;
  problem: string | null;
  /** Software-only device (VPN/WAN miniport, Hyper-V, …); hidden by default. */
  isVirtual: boolean;
}

export interface DriverOffer {
  updateId: string;
  title: string;
  provider: string;
  manufacturer: string;
  model: string;
  hardwareId: string;
  class: string;
  version: string | null;
  date: string | null;
  sizeBytes: number | null;
  description: string;
  source: 'windowsUpdate' | 'catalog';
}

/** A newer driver on the page of its maker; installed from there. */
export interface MakerUpdate {
  id: string;
  maker: string;
  name: string;
  device: string;
  installed: string;
  latest: string;
  date: string | null;
  size: string | null;
  url: `https://${string}`;
  ignored: boolean;
}

/** A place that was asked for updates. */
export interface SourceState {
  name: string;
  ok: boolean;
  error: string | null;
}

/** `unchecked`: shown from the instant device list before a scan (frontend only). */
export type DriverStatus = 'outdated' | 'missing' | 'problem' | 'upToDate' | 'unchecked';

export interface ScanItem {
  device: DeviceDriver;
  status: DriverStatus;
  offer: DriverOffer | null;
  ignored: boolean;
}

export interface ScanReport {
  scannedAtMs: number;
  items: ScanItem[];
  unmatchedOffers: DriverOffer[];
  online: boolean;
  offerError: string | null;
  makerUpdates: MakerUpdate[];
  sources: SourceState[];
}

export interface Program {
  /** winget's id. */
  id: string;
  name: string;
  publisher: string;
  installed: string;
  latest: string;
  outdated: boolean;
  ignored: boolean;
}

export type GearStatus = 'outdated' | 'upToDate' | 'notInstalled' | 'noList';

/** The software of a maker of mice, keyboards or controllers. */
export interface GearItem {
  maker: string;
  connected: boolean;
  program: string | null;
  installed: string | null;
  latest: string | null;
  date: string | null;
  status: GearStatus;
  /** Set when winget can install the newest version. */
  wingetId: string | null;
  page: `https://${string}`;
}

export interface ProgramsReport {
  checkedAtMs: number;
  /** How many programs the list of versions follows. */
  tracked: number;
  programs: Program[];
  /** Programs here that the list doesn't know. */
  unknown: number;
  gear: GearItem[];
  /** A mouse or keyboard whose maker can't be told. */
  unnamedGear: boolean;
  wingetAvailable: boolean;
  error: string | null;
}

export interface ProgramResult {
  id: string;
  ok: boolean;
  message: string;
}

export interface InstallResult {
  updateId: string;
  title: string;
  ok: boolean;
  message: string;
}

export interface InstallOutcome {
  results: InstallResult[];
  rebootRequired: boolean;
}

export type HistoryKind = 'install' | 'backup' | 'restore' | 'rollback' | 'component' | 'program' | 'fix';

export interface HistoryEntry {
  id: string;
  atMs: number;
  kind: HistoryKind;
  title: string;
  detail: string;
  ok: boolean;
  deviceId: string | null;
  oldVersion: string | null;
  newVersion: string | null;
  backupId: string | null;
  oldInf: string | null;
  newInf: string | null;
  rolledBack: boolean;
}

export interface BackupDriver {
  deviceName: string;
  deviceId: string;
  inf: string;
  version: string;
  date: string | null;
  provider: string;
  folder: string;
}

export interface BackupManifest {
  id: string;
  createdMs: number;
  label: string;
  drivers: BackupDriver[];
  failed: string[];
  sizeBytes: number;
}

export interface RestoreResult {
  inf: string;
  deviceName: string;
  ok: boolean;
  message: string;
}

export interface GameComponent {
  id: string;
  name: string;
  group: string;
  description: string;
  wingetId: string;
  installed: boolean;
  version: string | null;
}

export interface ComponentsReport {
  wingetAvailable: boolean;
  components: GameComponent[];
}

export interface ComponentResult {
  id: string;
  ok: boolean;
  message: string;
}

export interface FixStep {
  label: string;
  ok: boolean;
  detail: string;
}

export interface FixReport {
  title: string;
  steps: FixStep[];
  restartRecommended: boolean;
  suggestUpdate: DriverCategory | null;
}

export interface GhostDevice {
  deviceId: string;
  name: string;
  class: string;
  category: DriverCategory;
}

export interface DisplayStatus {
  adapters: string[];
  basicDriver: boolean;
  problems: string[];
}
