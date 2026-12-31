/**
 * What the app says differently on Linux.
 *
 * There is one source for every system. `vite build --mode linux` puts these words in the place of those for Windows while
 * it reads the files, so nothing about the edition for Windows changes. The longest come first; each is text that people
 * read, never a name in the code.
 */
const PHRASES: [string, string][] = [
  // Whole sentences that are not true there.
  ['Checks every device with Windows Update, Microsoft’s catalog of signed drivers, and NVIDIA, AMD or Intel.', 'Lists every device with its kernel driver and asks fwupd for newer firmware.'],
  ['Compares what is installed with a list of more than 17,000 programs that Microsoft keeps for winget. The comparison happens on this PC.', 'Asks apt, Flatpak and Snap which of your programs have a newer version.'],
  ['Updates are installed by winget from the maker’s own download.', 'Updates are installed by apt, Flatpak and Snap.'],
  ['Runtimes some games need. Nothing is broken if one is missing: install it when a game reports a missing DLL', 'What games need: drivers, launchers and runtimes. Nothing is broken if one is missing: install it when a game asks for it'],
  ['Restarts Windows Audio and the audio endpoint service', 'Restarts PipeWire and WirePlumber'],
  ['Windows, Program Files and ProgramData are left out of the breakdown.', 'The folders of the system, such as /usr and /proc, are left out of the breakdown.'],
  ['The same entries Task Manager shows. Switch one off', 'The entries of your autostart folders. Switch one off'],
  ['Temporary files in %TEMP% for your account.', 'Files in /tmp that nobody has used for three days.'],
  ['Explorer thumbnails and icon cache. Rebuilt on demand.', 'Small pictures of your files. Rebuilt on demand.'],
  ['DirectX, NVIDIA, AMD and Intel shader caches.', 'Shader caches of Mesa and NVIDIA.'],
  ['App crash dumps and Windows Error Reporting files.', 'Reports of crashed programs.'],
  ['Update packages Windows already installed.', 'Packages apt has already installed.'],
  ['Old CBS, DISM and Windows Update logs.', 'Entries of the system journal older than a week.'],
  ['Downloaded updates already installed, servicing logs.', 'Downloaded packages already installed, old system logs.'],
  ['Windows Update downloads', 'Downloaded packages'],
  ['Setup & servicing logs', 'System logs'],
  ['Windows Update & logs', 'Packages & logs'],
  ["Windows' Performance Options, live.", 'The effects of KWin, live.'],
  ['The live values from Windows&rsquo; <span className="code-chip">Performance Options</span>.', 'The live values from the <span className="code-chip">Desktop Effects</span> of Plasma.'],
  ['The other screens keep the Windows taskbar.', 'The other screens have no bar.'],
  ['Shows the Windows taskbar', 'Shows no bar'],
  ['Asks for permission when you open the app.', 'Asks for permission.'],
  ['Icons of Windows on your desktop', 'Icons on your desktop'],
  ['It is hidden while the widgets run', 'They are gone while the widgets run'],
  ["(status.windowsBuild ?? 0) >= 22000 ? 'Windows 11' : 'Windows 10'", "'Plasma'"],
  [' Windows 11 only.', ''],
  ['Glass behind other windows needs Windows 11.', 'KWin decides which windows have glass.'],
  ['telemetry, ads, Copilot, widgets and more', 'telemetry, search indexing, unused services and more'],
  ['Windows system folders are never searched', 'Folders of the system are never searched'],
  ['health counters where Windows exposes them', 'health counters, from UDisks'],
  ['counters may need administrator rights', 'counters come from the drive'],
  ['e.g. Copilot, telemetry, Xbox', 'e.g. animations, telemetry, games'],
  [' Removed plans are backed up first, so you can bring them back.', ''],
  ['Your account · registry', 'Your account · autostart'],
  ['All users · registry', 'All users · autostart'],
  ['Every registry value, service start type and task state', 'Every setting and every service'],
  ['File and registry paths', 'Paths of files and settings'],
  ['Backup before every update', 'Signed firmware only'],
  ['DirectX, Visual C++, .NET, XNA and more.', 'Vulkan, Steam, Wine and more.'],
  ['Official packages via winget.', 'Packages from apt.'],
  ['XNA and OpenAL, for example, are only used by', 'Lutris and Wine, for example, are only needed for'],
  ['Flushes DNS, resets Winsock and TCP/IP, and restarts network adapters that report errors.', 'Flushes DNS, and restarts NetworkManager and network adapters that report errors.'],
  ['You will be offline for a moment. Winsock and TCP/IP are reset to defaults (VPN and custom network settings may need to be set again), and a restart is recommended afterwards.', 'You will be offline for a moment while NetworkManager restarts.'],
  ['Every update, backup and fix, with rollback.', 'Every update and fix.'],
  ['Driver updates keep a backup of the previous driver, so you can roll them back here.', 'What was updated or repaired, and when.'],
  ['Driver updates, backups, restores and fixes will be listed here.', 'Updates and fixes will be listed here.'],
  ["'C:\\\\…\\\\limits.json'", "'/home/…/limits.json'"],
  [' Over programs that run as administrator, it needs this app running as administrator, too.', ''],
  ['Windows&rsquo; reduce-motion', 'The reduce-motion'],
  ["Windows' reduce-motion", 'The reduce-motion'],
  ['Windows’ reduce-motion', 'The reduce-motion'],
  // Names.
  ['Windows services, start types and status.', 'systemd services, start types and status.'],
  ['Windows All-in-One Utility', 'GlassIsle'],
  ['the Windows taskbar and Start', 'the panels of Plasma'],
  ['The Windows taskbar is still hidden.', 'The panels of Plasma are still hidden.'],
  ['brings the Windows taskbar back. It normally returns by itself.', 'brings the panels of Plasma back.'],
  ['Replace the Windows taskbar', 'Replace the panels of Plasma'],
  ['the Windows taskbar', 'the panels of Plasma'],
  ['the taskbar of Windows', 'the panel of Plasma'],
  ['Keep the Windows Start menu', 'Keep the Plasma launcher'],
  ['the Start menu of Windows', 'the launcher of Plasma'],
  ['Left Windows key', 'Left Meta key'],
  ['Right Windows key', 'Right Meta key'],
  ['Windows key', 'Meta key'],
  ['Windows Update not reached', 'fwupd not reached'],
  ['Windows Update said', 'fwupd said'],
  ['Other updates from Windows Update', 'Firmware updates'],
  ["'Windows Update'}", "'fwupd'}"],
  ['Microsoft-signed package from', 'Signed firmware from'],
  ['Move to Recycle Bin', 'Move to Trash'],
  ['the Recycle Bin', 'the trash'],
  ['Recycle Bin', 'Trash'],
  ['Could not open the Windows menu', 'Could not open the file manager'],
  ['Open in File Explorer', 'Open in the file manager'],
  ['Show in File Explorer', 'Show in the file manager'],
  ['in File Explorer', 'in the file manager'],
  ['Could not open File Explorer', 'Could not open the file manager'],
  ['Show more options', 'Show in the file manager'],
  ['winget (App Installer) is not available', 'apt is not available'],
  ['with winget and runs it silently', 'with apt'],
  ['Downloads the official installer', 'Downloads the package'],
  ["accepting the package's license terms", 'after asking for your password'],
  ['winget downloads each installer from its maker and runs it, accepting its license terms.', 'You are asked for your password once.'],
  ['Windows processes', 'System processes'],
  ['Windows process', 'System process'],
  ['Microsoft could not be reached', 'fwupd could not be reached'],
];

/** What is left of the name, where it stands for the desktop. Of names in the code it is always a part of a longer word. */
const DESKTOP = /(?<![\w-])Windows(?! (?:with (?:glass|live)|and games|of these|'98|10|11|7))(?=[’'"”`\s.,;:!?<)&]|$)/gm;

/** Files that show text; not what stands in for Windows in the browser, and not who made what. */
export const speaks = (file: string) =>
  /\/src\/(?:components|types|data|keyboard|lib)\/.*\.tsx?$/.test(file) && !/\.test\.|\/lib\/(?:bridge|driverMocks|credits|edition)\.ts$/.test(file);

export function linuxWords(code: string): string {
  let out = code;
  for (const [windows, linux] of PHRASES) out = out.replaceAll(windows, linux);
  // The key with the logo has the name that Plasma gives it.
  return out.replace(/\bWin(?= \+ |\+[A-Z\d]| with 1)/g, 'Meta').replace(DESKTOP, 'Plasma');
}
