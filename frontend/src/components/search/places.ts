import type { ViewId } from '../../types/models';
import { SLIDERS } from '../displaycolor/controls';
import { TOOLS } from '../widgets/features';
import { FOUND_SETTINGS } from '../widgets/settings';
import { LINUX, STORE } from '../../lib/edition';
import { isHere } from '../app-shell/routes';

/** One option on a page. The search opens the page and points at the text that reads like `title`. */
export interface Place {
  title: string;
  view: ViewId;
  /** Other words people may look for. */
  words?: string;
}

const on = (view: ViewId, places: [title: string, words?: string][]): Place[] =>
  places.map(([title, words]) => ({ title, view, ...(words ? { words } : {}) }));

/** Options of Driver Updater. */
const DRIVERS: Place[] = [
  ...on('driverScan', [
    ['This PC', 'hardware overview processor graphics card motherboard scan update outdated missing driver'],
  ]),
  ...on('driverTools', [
    ['Fix no sound', 'audio speaker headphones muted driver'],
    ['Fix network failure', 'internet wifi ethernet dns winsock tcp ip reset'],
    ['Fix device errors', 'problem code unknown device restart'],
    ['Fix bad resolution', 'display monitor screen graphics blurry'],
    ['Clean invalid device data', 'ghost disconnected old devices remove'],
    ['Scan for hardware changes', 'new device usb detect rescan'],
    ['System information', 'export report devices drivers text'],
  ]),
  ...on('driverScan', [['Newer at the maker', 'nvidia geforce amd radeon intel graphics chipset wifi newest driver']]),
  ...on('programs', [
    ['Mouse, keyboard and controller', 'logitech g hub razer synapse corsair icue steelseries redragon atk mchose gamesir 8bitdo software'],
    ['Programs', 'winget update all apps outdated newest version'],
  ]),
  ...on('driverBackup', [['Backups', 'export save restore third-party drivers']]),
  ...on('driverHistory', [['History', 'roll back undo previous driver update']]),
];

/** What Game components can install; the names are those of `core-drivers`. */
export const COMPONENTS: Place[] = on('driverComponents', [
  ['DirectX End-User Runtime', 'd3dx9 d3dcompiler xinput dll missing game'],
  ['Visual C++ 2015-2022 (x64)', 'vcruntime140 msvcp140 dll missing redistributable game'],
  ['Visual C++ 2013 (x64)', 'msvcr120 redistributable'],
  ['Visual C++ 2012 (x64)', 'msvcr110 redistributable'],
  ['Visual C++ 2010 (x64)', 'msvcr100 redistributable'],
  ['Visual C++ 2008 (x64)', 'msvcr90 redistributable'],
  ['Visual C++ 2005 (x64)', 'msvcr80 redistributable'],
  ['.NET Desktop Runtime 8', 'dotnet framework'],
  ['.NET Desktop Runtime 9', 'dotnet framework'],
  ['XNA Framework 4.0', 'indie games terraria'],
  ['OpenAL', 'sound games openal32'],
  ['NVIDIA PhysX', 'physics games'],
  ['Vulkan Runtime', 'graphics games'],
]);

/** Options of the widgets: all of them, from the list their pages are made of. */
const WIDGETS: Place[] = [
  ...on('widgets', [
    ['Taskbar missing?', 'bring back restore windows taskbar gone hidden'],
    ['Reset to default', 'start over all options undo restore original'],
    ['Tray icons and Claude Code', 'own window choose pin device names connect'],
  ]),
  ...FOUND_SETTINGS,
  ...TOOLS.map(({ name, what }): Place => ({ title: name, view: 'widgetInside', words: `quick settings tool button ${what}` })),
];

/** Options of Display colours. */
const COLOURS: Place[] = [
  ...SLIDERS.map(({ title, words }): Place => ({ title, view: 'displayColor', words })),
  ...on('displayColor', [
    ['Presets', 'vivid warm evening cool cinema gaming reading neutral save'],
    ['Hold to compare', 'before after original'],
    ['Reset', 'original colours back restore monitor'],
    ['All monitors', 'every screen same colours'],
  ]),
];

/** Options of the keyboard overlay. */
const KEYS: Place[] = on('keyboard', [
  ['Show the mouse', 'mouse buttons on screen'],
  ['Side buttons', 'mouse button 4 5 back forward thumb'],
  ['Wheel', 'scroll middle click'],
  ['Pressed key', 'colour highlight'],
  ['Press a key to add it', 'add remove keys keyboard layout wasd arrows numpad'],
]);

const ADMIN: [string, string][] = [
  ['Elevation', 'administrator admin uac'],
  ['Always start as administrator', 'admin uac elevated'],
];

/** Options of the app itself. */
const SETTINGS: Place[] = on('settings', [
  ['Color mode', 'dark light theme appearance'],
  ['Window backdrop', 'acrylic mica glass transparent'],
  ['Glass intensity', 'transparency cards blur'],
  ['Motion', 'animations reduce'],
  ['Accent theme', 'colour green blue violet'],
  ['Network unit', 'bits bytes mbps speed'],
  ['Metrics interval', 'refresh rate sampler update speed'],
  ['Start minimized', 'tray quiet launch'],
  ['Close to tray', 'background exit quit'],
  ['Start with Windows', 'autostart sign in boot launch'],
  ['Desktop notifications', 'toast alerts'],
  ...(STORE || LINUX ? [] : ADMIN),
  ['Credits', 'fursonek smooth raphire thanks license'],
]);

/** Settings of the system, as they are called on their pages (see `core-control`). */
const LINUX_CONTROLS: Place[] = [
  ...on('control/bluetooth', [['Search for devices', 'pair add new headphones'], ['Others can find this PC', 'visible discoverable']]),
  ...on('control/network', [['Another network', 'hidden ssid join'], ['Add a VPN', 'openvpn wireguard import']]),
  ...on('control/screens', [['Resolution', 'size 1080p 4k'], ['Refresh rate', 'hz 60 120 144'], ['Size of everything', 'scale zoom dpi'], ['Turned', 'rotate portrait']]),
  ...on('control/night', [['Warmth', 'blue light temperature']]),
  ...on('control/battery', [['Protect the battery', 'charge limit 80 threshold'], ['Closing the lid', 'laptop sleep'], ['Power button', 'shutdown'], ['Screen off after', 'idle timeout'], ['Sleep after', 'suspend idle']]),
  ...on('control/mouse', [['Natural scrolling', 'reverse direction'], ['Tap to click', 'touchpad'], ['Open files with', 'single double click']]),
  ...on('control/keyboard', [['Add a language', 'layout tamil hindi'], ['Caps Lock works as', 'escape ctrl remap'], ['Repeat a key that is held', 'delay rate']]),
  ...on('control/looks', [['Accent', 'colour highlight'], ['Icons', 'theme'], ['Pointer', 'cursor theme'], ['Font', 'letters text size'], ['Animations', 'speed motion']]),
  ...on('control/windows', [['Another desktop', 'virtual workspace add'], ['Corners of the screen', 'hot corners edges'], ['New windows open', 'placement centre'], ['Wobbly windows', 'effect']]),
  ...on('control/access', [['Magnify the screen', 'zoom'], ['Sticky keys', 'shift ctrl alt'], ['Screen reader', 'orca blind'], ['Colour blindness', 'filter protanopia']]),
  ...on('control/lock', [['Lock after', 'timeout minutes'], ['Lock now', 'password'], ['Open at sign-in', 'restore session']]),
  ...on('control/time', [['Time zone', 'region clock'], ['Set by itself', 'ntp internet time'], ['Region', 'locale format']]),
  ...on('control/printers', [['Search the network and USB', 'add printer']]),
  ...on('control/users', [['Another person', 'add account user'], ['Sign in without a password', 'automatic login']]),
  ...on('control/firewall', [['Another port', 'open allow'], ['What is allowed', 'rules']]),
  ...on('control/about', [['Name of this PC', 'hostname rename']]),
  ...on('control/hotspot', [['Hotspot', 'tethering share internet']]),
  ...on('control/drives', [['Take it out', 'eject usb stick safely remove']]),
  ...on('control/updates', [['Look for updates', 'apt snap upgrade'], ['Install security updates by itself', 'unattended automatic']]),
  ...on('control/permissions', [['What each program may use', 'snap flatpak camera microphone']]),
  ...on('control/snapshots', [['A new one', 'timeshift restore point backup']]),
  ...on('control/network', [['Private DNS', 'cloudflare quad9 adguard tls']]),
  ...on('control/battery', [['Fans and heat', 'quiet cool performance thermal'], ['Stop charging at', 'limit threshold 80']]),
];

/** The same for Windows, where some of them have other names. */
const WINDOWS_CONTROLS: Place[] = [
  ...on('control/bluetooth', [['Search for devices', 'pair add new headphones']]),
  ...on('control/network', [['Another network', 'hidden ssid join'], ['Add a VPN', 'connect server'], ['Use a proxy', 'internet server'], ['Name servers', 'dns cloudflare google']]),
  ...on('control/screens', [['Resolution', 'size 1080p 4k'], ['Refresh rate', 'hz 60 120 144'], ['Turned', 'rotate portrait']]),
  ...on('control/sound', [['Mute', 'volume speaker microphone']]),
  ...on('control/keyboard', [['Add a language', 'layout tamil hindi'], ['Repeat a held key after', 'delay rate']]),
  ...on('control/looks', [['Accent of the wallpaper', 'colour highlight'], ['Animations', 'motion effects'], ['Another picture', 'wallpaper background']]),
  ...on('control/windows', [['Snap windows to the sides', 'layouts arrange'], ['The window under the pointer takes the keys', 'focus follows mouse']]),
  ...on('control/lock', [['Lock after', 'timeout minutes screen saver'], ['Lock now', 'password']]),
  ...on('control/time', [['Time zone', 'region clock'], ['Set by itself', 'ntp internet time'], ['First day of the week', 'calendar monday sunday']]),
  ...on('control/printers', [['Add a printer', 'network ipp']]),
  ...on('control/users', [['Another person', 'add account user']]),
  ...on('control/firewall', [['Another port', 'open allow']]),
  ...on('control/hotspot', [['Hotspot', 'tethering share internet']]),
  ...on('control/updates', [['Look for updates', 'windows update upgrade']]),
  ...on('control/permissions', [['What programs may use', 'camera microphone location privacy']]),
];

/** What only the Windows app finds: it has these parts, or does this. */
const OF_WINDOWS = ['Clean invalid device data', 'Newer at the maker', 'Mouse, keyboard and controller', ...COMPONENTS.map(({ title }) => title)];
const LINUX_COMPONENTS: Place[] = on('driverComponents', [
  ['Vulkan drivers', 'graphics games mesa'],
  ['Steam', 'games shop'],
  ['Lutris', 'games launcher'],
  ['Wine', 'windows programs games'],
  ['GameMode', 'performance games'],
  ['MangoHud', 'fps frames counter overlay'],
  ['.NET Runtime 8', 'dotnet'],
]);

const EVERYWHERE = [...DRIVERS, ...COMPONENTS, ...WIDGETS, ...COLOURS, ...KEYS, ...SETTINGS];
export const PLACES: Place[] = (LINUX ? [...LINUX_CONTROLS, ...LINUX_COMPONENTS, ...EVERYWHERE.filter(({ title }) => !OF_WINDOWS.includes(title))] : [...WINDOWS_CONTROLS, ...EVERYWHERE]).filter((place) => isHere(place.view));
