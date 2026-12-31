export type ThemeName = 'midnight' | 'blue' | 'violet' | 'cyan' | 'ember' | 'lime' | 'amber';
export type ColorMode = 'light' | 'dark' | 'system';
export type GlassIntensity = 'off' | 'subtle' | 'normal' | 'vivid';
export type MotionLevel = 'full' | 'reduced' | 'off';
export type BackdropKind = 'mica' | 'acrylic' | 'glass' | 'none';

export interface AppSettings {
  theme: ThemeName;
  mode: ColorMode;
  glassIntensity: GlassIntensity;
  motionLevel: MotionLevel;
  backdrop: BackdropKind;
  desktopNotifications: boolean;
  closeToTray: boolean;
  updateChannel: 'stable' | 'beta' | 'off';
  autoCheckUpdates: boolean;
  skippedVersion: string;
  autoHideSidebar: boolean;
  sidebarCollapsed: boolean;
  metricsIntervalMs: 1000 | 2000 | 5000;
  networkUnit: 'bits' | 'bytes';
  startMinimized: boolean;
  startWithWindows: boolean;
  alwaysStartAsAdmin: boolean;
  logLevel: 'error' | 'warn' | 'info' | 'debug';
}

export interface ReadyInfo {
  version: string;
  platform: string;
  /** Mica is part of Windows 11. */
  micaAvailable?: boolean;
}

/** The settings of the system on pages of the app (matches `core_control::PAGES`). */
export const CONTROL_IDS = [
  'bluetooth', 'network', 'sound', 'screens', 'night', 'battery', 'mouse', 'keyboard', 'printers',
  'looks', 'windows', 'access', 'users', 'lock', 'firewall', 'defaults', 'time', 'about',
  'hotspot', 'drives', 'updates', 'permissions', 'containers', 'snapshots', 'automations',
] as const;
export type ControlId = (typeof CONTROL_IDS)[number];

export type ViewId =
  | `control/${ControlId}`
  | 'dashboard'
  | 'performance'
  | 'overlay'
  | 'keyboard'
  | 'processes'
  | 'services'
  | 'disks'
  | 'analyzer'
  | 'largefiles'
  | 'cleaner'
  | 'quarantine'
  | 'debloat'
  | 'startup'
  | 'power'
  | 'effects'
  | 'displayColor'
  | 'notifications'
  | 'audit'
  | 'updater'
  | 'changelog'
  | 'driverScan'
  | 'programs'
  | 'driverComponents'
  | 'driverBackup'
  | 'driverTools'
  | 'driverHistory'
  | 'widgets'
  | 'widgetLook'
  | 'widgetBar'
  | 'widgetPanels'
  | 'widgetKeys'
  | 'widgetWindows'
  | 'widgetAlerts'
  | 'widgetAccounts'
  | 'widgetDesktop'
  | 'widgetNotch'
  | 'widgetInside'
  | 'settings';
