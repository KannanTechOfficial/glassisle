<p align="center">
  <img src="assets/brand/glassisle-icon.png" alt="" width="112">
</p>

<h1 align="center">GlassIsle</h1>

<p align="center">
  A dock, a top bar and an island of glass for your desktop,<br>
  and one fast window that cleans, monitors and looks after the computer.<br>
  For <b>Linux</b> (KDE Plasma 6) and <b>Windows</b> (10 and 11). Free and open source, written in Rust.
</p>

<p align="center">
  <a href="https://github.com/KannanTechOfficial/glassisle/releases/latest"><b>Download</b></a> &nbsp;·&nbsp;
  <a href="docs/linux.md">Linux guide</a> &nbsp;·&nbsp;
  <a href="docs/user-guide.md">User guide</a> &nbsp;·&nbsp;
  <a href="CHANGELOG.md">Changelog</a> &nbsp;·&nbsp;
  <a href="https://github.com/KannanTechOfficial/glassisle/issues">Report a bug</a>
</p>

<p align="center">
  <img alt="Linux, KDE Plasma 6" src="https://img.shields.io/badge/Linux-KDE%20Plasma%206-1d99f3?style=flat-square&logo=linux&logoColor=white">
  <img alt="Windows 10 and 11" src="https://img.shields.io/badge/Windows-10%20%7C%2011-0078D4?style=flat-square">
  <img alt="Rust" src="https://img.shields.io/badge/Rust-Tauri%202-dea584?style=flat-square&logo=rust&logoColor=white">
  <a href="LICENSE"><img alt="Apache 2.0" src="https://img.shields.io/badge/license-Apache%202.0%20%2B%20GPL--3.0-6d5dfc?style=flat-square"></a>
</p>

<p align="center">
  <img src="assets/screenshots/linux-desktop.webp" alt="GlassIsle on KDE Plasma: the top bar, quick settings and the dock" width="96%">
</p>

## Supported systems

| System | State | What you get |
|---|---|---|
| **Linux**: KDE Plasma 6 on Wayland, 64-bit, Ubuntu 24.10 or newer | Works, a few features are still missing (below) | `.deb` with the bar and the utility window |
| **Windows**: 10 and 11, 64-bit | Every feature. The bar is made for Windows 11 and limited on 10 | Installer and portable zip |
| **macOS** | Planned | |
| GNOME and other desktops on Linux | Not supported: they show neither the list of windows nor previews to the bar | |

It is one source for both. What is different on Linux, and why, is in [docs/linux.md](docs/linux.md).

**Only on Windows:** glass behind the windows of other programs, and live captions. The FPS counter needs MangoHud on Linux.

<table>
  <tr>
    <td width="50%"><img src="assets/screenshots/linux-start.webp" alt="Start on Linux: search, recent files and all apps"></td>
    <td width="50%"><img src="assets/screenshots/linux-light.webp" alt="The light mode on Linux"></td>
  </tr>
  <tr>
    <td><img src="assets/screenshots/linux-utility.webp" alt="The utility window on Linux: health, processor, memory, storage and network"></td>
    <td><img src="assets/screenshots/linux-settings.webp" alt="The settings of the bar on Linux"></td>
  </tr>
</table>

## What it does

This list is written for Windows, where all of it is there. On Linux the same pages use what belongs there: apt, Flatpak and Snap,
systemd, fwupd, UDisks and KWin.

One window replaces a cleaner, a debloat script, a disk analyzer, Task Manager
and a driver updater. It has four sections, switched at the top of the sidebar:

**Utility** looks after the PC day to day.

- **Dashboard**: a 0 to 100 health score, the issues behind it and a fix for
  each, next to live CPU, GPU, memory, storage and network.
- **Cleaner**: 17 categories (browser and GPU caches, Windows Update leftovers,
  crash dumps, developer caches and more). Files go to a **quarantine for 30
  days** instead of being deleted.
- **Debloat**: Light, Balanced and Aggressive presets or single tweaks for
  telemetry, Copilot, Recall, ads and widgets, plus 159 removable Store apps.
  Each item shows its live state on this PC (active, removed or failed, with
  the reason), and each tweak saves the exact original value so it can be
  reverted.
- **Space analyzer and duplicates**: a parallel Rust scanner with list and
  treemap views, the Windows right-click menu, and a BLAKE3 duplicate finder.
  Deleting always uses the Recycle Bin.
- **Processes, services and startup**: end tasks, change priorities, start and
  stop services with exact revert, and control what launches at sign-in.
- **Display colours**: grade each monitor on its own: brightness, contrast,
  gamma, temperature, tint, shadows, midtones, highlights, black level and, with
  NVIDIA or AMD, digital vibrance and hue. A before and after preview, presets,
  and Reset puts the original colours back. [How it works](docs/display-colours.md).
- **Performance**: per-core CPU, memory, GPU, disk activity and network, with
  history kept on your PC.
- **Overlay**: on the monitors you choose, or the one your mouse is on: live FPS, GPU and CPU names, usage, temperatures, clocks,
  power, fan, VRAM, RAM, disk and network on top of games and apps,
  click-through. FPS needs administrator rights and never touches the game;
  CPU temperature comes from MSI Afterburner where Windows doesn't have it.
  Stacked, linear or double layout anywhere on screen. Press **Alt+W** (or
  any shortcut you record) to open its controls from the left edge.
- **Keyboard**: the keys you choose and the mouse, side buttons included, on
  top of games and apps, lighting up as you press them, with a dot for your
  microphone in a call. Off until you switch it on; no hooks, nothing is logged. [How it works](docs/keyboard-overlay.md).
- **Disk health**: SMART read straight from each drive, with a health
  percentage for SSDs, temperature, power-on hours and bad sectors.

**System** has the settings of the computer itself, so that you need not open those of Windows or Plasma: Bluetooth with pairing,
Wi-Fi, cable, VPN and proxy, sound for each program, screens, night light, power, mouse, keyboard, looks, how windows behave,
accessibility, lock screen, time, printers, users, firewall and the name of the PC. A change of a screen goes back by itself if you
do not keep it. Which programs open what is there on Linux only: Windows lets no program change that.

It also has a hotspot, drives, updates, app permissions, containers and, on Linux, restore points. **Automations** put all of it
together: when the charger is pulled out, a Wi-Fi is joined, a program starts or it is 22:00, GlassIsle does what you chose.

**Driver Updater** keeps hardware working.

- **Scan**: every device in the PC and the driver it uses, checked against Windows
  Update, Microsoft's catalog of signed drivers (Realtek, AMD, Intel, MediaTek and
  many more), and the newest drivers of NVIDIA, AMD and Intel.
- **Update** one driver or all of them. The old driver is backed up first and
  can be rolled back from History; a restore point is optional.
- **Program updates**: your programs compared with a list of more than 17,000, and
  updated with one click. Also the software of mice, keyboards and controllers, such
  as Logitech, Razer, Corsair, ATK, MCHOSE and GameSir.
- **Game components**: DirectX, Visual C++ 2005-2022, .NET, XNA, OpenAL, PhysX
  and Vulkan, detected locally and installed from the official packages.
- **Backup and restore** every third-party driver.
- **Fix tools**: no sound, network failure, device errors, leftover devices
  that are no longer connected, and a missing graphics driver.

**Widgets** give the desktop a new look, in place of the taskbar and Start.

- A floating glass bar with apps, date, weather, memory, CPU, graphics card and disks, and a
  home panel with music, timer, to-do list, notifications and calendar.
- Start and search, quick settings, a clipboard list, and a window switcher as a grid,
  as Flip 3D or as Cover flow.
- Several widgets in one pill, if you like: disks, memory and processor, for example. Click
  one and its panel grows out of the pill.
- Badges on the icons for unread messages, a line for how far a copy is, and a ring around
  your browser that fills with a download.
- Downloads of Steam, Epic, the Microsoft Store, browsers and more on the bar, with
  speed and time left; a voice chat button while you are on Discord or in another call;
  and a search button that opens your browser in a small window.
- **Motion island** at the top of the screen, if you switch it on: music with its volume,
  calls, downloads, messages, timer, headphones and more, up to four at once, and only
  while they go on.
- Cards on your desktop and lock screen: clock, calendar, to-dos, notes, weather, photos
  and more, arranged in an editor that shows your screen.
- **A calm screen while you are away**: your icons step aside, the cards come in and the rest
  is blurred. One touch brings everything back exactly where it was. Each part has its own
  switch.
- Your Steam games with their covers, also those you have played and removed.
- Behind a maximised app the bar takes that app's colour, or one you pick.
- The same blurred glass behind File Explorer, Settings, classic right-click
  menus and any other app you choose, with a switch for each app you have used.
  You decide how much glass there is and how clear the text stays. Games are left
  alone, and nothing is loaded into other programs.
- Put as much on the bar as you like: when it is full, the app offers to make
  everything a little smaller so that all of it fits.
- New tray icons show up on the bar by themselves, and one you switch off stays
  off.
- A task manager with processes, hardware graphs, startup apps, users, details and
  services, and the right-click menu you know from Windows.
- Several monitors? Choose which ones get the bar. The others keep the Windows
  taskbar.
- They come back after a restart if they were on.
- **Minimal control** has a few big choices on one page, **Advanced control** every
  option, with a search, Undo and a way back to default. All of it shows on the
  desktop right away. In 38 languages. Try them beside your taskbar first; it comes back when
  you turn them off.
- They are made from the open-source program
  [Smooth](https://github.com/fursonek/smooth) (GPL-3.0) with our own additions, whose source is in
  [`vendor/smooth`](vendor/smooth). Made for Windows 11, limited on Windows 10.
  See [docs/widgets.md](docs/widgets.md).

### Pictures from Windows

They were taken before the app got its new name and icon.

<p align="center">
  <img src="assets/screenshots/widgets-desktop-dark.webp" alt="The widgets on a desktop: quick settings, the home panel with music, timer, clipboard and calendar, Start, and the floating bar" width="100%">
</p>

<table>
  <tr>
    <td width="50%"><img src="assets/screenshots/idle.webp" alt="Nobody touches the mouse: icons, keys and statistics fade out, the background is blurred and the widgets come in. One move brings everything back"></td>
    <td width="50%"><img src="assets/screenshots/motion-island.webp" alt="Motion island: it grows when something is new and opens when you point at it"></td>
  </tr>
  <tr>
    <td><img src="assets/screenshots/widget-cards-dark.webp" alt="The editor for the cards on the desktop, with a preview of the screen"></td>
    <td><img src="assets/screenshots/widget-idle-light.webp" alt="One card for everything that happens while you are away"></td>
  </tr>
  <tr>
    <td><img src="assets/screenshots/keyboard-light.webp" alt="The keyboard overlay: which keys, how they look and where they are"></td>
    <td><img src="assets/screenshots/display-colours-dark.webp" alt="Display colours with a before and after preview"></td>
  </tr>
  <tr>
    <td width="50%"><img src="assets/screenshots/driver-scan-light.webp" alt="Driver Updater scan results with the This PC hardware overview"></td>
    <td width="50%"><img src="assets/screenshots/cleaner-light.webp" alt="Cleaner with sizes per category"></td>
  </tr>
  <tr>
    <td><img src="assets/screenshots/debloat-dark.webp" alt="Debloat categories with live status: active, failed and removed items"></td>
    <td><img src="assets/screenshots/driver-tools-dark.webp" alt="Driver Updater fix tools in dark mode"></td>
  </tr>
  <tr>
    <td><img src="assets/screenshots/overlay-dark.webp" alt="Overlay settings with a live preview, layouts, position, style and shortcut"></td>
    <td><img src="assets/screenshots/disks-light.webp" alt="Disk health with the SMART health percentage"></td>
  </tr>
  <tr>
    <td><img src="assets/screenshots/widgets-light.webp" alt="Minimal control of the widgets: a live preview, four styles and a few big choices"></td>
    <td><img src="assets/screenshots/widget-bar-dark.webp" alt="Choosing what is on the bar, in which order, and where it sits"></td>
  </tr>
  <tr>
    <td><img src="assets/screenshots/widget-advanced-light.webp" alt="Advanced control of the widgets: a card for each page that says how it is set"></td>
    <td><img src="assets/screenshots/widget-inside-dark.webp" alt="Everything the widgets can do: tools such as the colour picker, and widgets for the bar"></td>
  </tr>
  <tr>
    <td><img src="assets/screenshots/analyzer-light.webp" alt="Space analyzer treemap"></td>
    <td><img src="assets/screenshots/performance-dark.webp" alt="Performance charts in dark mode"></td>
  </tr>
</table>

## Download

Everything is under [Releases](https://github.com/KannanTechOfficial/glassisle/releases/latest).

### Linux

```sh
sudo apt install ./glassisle_*_amd64.deb
glassisle                  # try the bar beside your panels
glassisle --replace-kde    # let it take the place of the panels, now and after signing in
glassisle --restore-kde    # and back
```

The utility window is **GlassIsle Utility** among your apps. Before you remove the package, run `glassisle --restore-kde`.
Compare the download with `SHA256SUMS-linux`: `sha256sum -c SHA256SUMS-linux`.

### Windows

| | Installer (`…-setup.exe`) | Portable (`…-portable.zip`) |
|---|---|---|
| Admin rights to install | Not needed (installs for your user) | Not needed |
| Where it lives | `%LOCALAPPDATA%\Programs\WindowsAllInOneUtility` | Any folder, even a USB drive |
| Your data | `%APPDATA%\com.rafatahmed210907.windowsallinoneutility` | The `data` folder next to the exe |
| Remove it | Settings > Apps > Installed apps, or `utility-uninstaller.exe` | Run `utility-uninstaller.exe` in its folder |

The folders still have the name of the app GlassIsle is made from, so it takes the place of an installed *Windows All-in-One Utility*
and keeps its settings. The files are not signed with a certificate, so SmartScreen may ask first; some scanners may
[flag them by mistake](docs/false-positives.md). WebView2 is part of Windows 11 and current Windows 10.

```powershell
Get-FileHash .\windows-all-in-one-utility-*-setup.exe -Algorithm SHA256
```

## Safety

System tools should be careful. These rules apply to every feature:

- Nothing changes until you confirm it, and you see what will change first.
- Cleaned files are quarantined for 30 days; explorer deletions go to the
  Recycle Bin (the trash on Linux).
- Registry values, service start types and scheduled tasks are backed up
  exactly before they change, so every tweak can be reverted.
- Drivers are backed up before an update and can be rolled back.
- Actions that need administrator rights say so and fail without changing
  anything when the app isn't elevated.
- Every privileged action is written to an audit log you can read in the app.
- Updates are verified with an Ed25519 signature before they run. Unsigned
  builds are never installed automatically.
- No telemetry leaves the PC. The network is used for the update check and, in
  Driver Updater, to ask Microsoft, NVIDIA, AMD, Intel and makers of mice and
  controllers for the newest versions. Which programs you have is compared on the
  PC and never sent. Weather, calendars, GitHub activity and lyrics in the widgets use the
  internet once you switch them on.

## Privacy

There is no account, no telemetry and no advertising. The programs contact other
computers only for what you use: [PRIVACY.md](PRIVACY.md) lists each of them.

## Code signing policy

The programs are not signed with a certificate yet. How releases are built, who may
approve one and what is planned is in [docs/code-signing.md](docs/code-signing.md).

## Updates

On Linux, install the package of the new version over the old one. On Windows the app looks at the releases of this repository when it
starts (you can turn this off) and shows what changed. It installs a version by itself only if that is signed; otherwise it opens the
release page. See [docs/utility-updater.md](docs/utility-updater.md).

## Build from source

**Linux** (Rust, Node.js 24, and the headers of WebKitGTK 4.1, libsoup 3 and libayatana-appindicator):

```sh
git clone https://github.com/KannanTechOfficial/glassisle.git && cd glassisle
npm --prefix frontend ci
scripts/package-linux.sh        # makes dist/glassisle_VERSION_amd64.deb
```

**Windows** (Rust with the MSVC toolchain, Node.js 24, Visual Studio C++ build tools):

```powershell
git clone https://github.com/KannanTechOfficial/glassisle.git
cd glassisle\frontend
npm ci
npm run build
cd ..\vendor\smooth
cargo build --release -p smooth-shell   # the bar
cd ..\..
cargo build --release --features custom-protocol
```

The checks to run before a change are in [CONTRIBUTING.md](CONTRIBUTING.md).

## How it's built

| Part | Linux | Windows |
|---|---|---|
| Bar, dock and island | Rust, Wayland layer shell, painted by the processor | Rust, DirectComposition |
| Utility window | [Tauri 2](https://tauri.app/) with WebKitGTK | Tauri 2 with WebView2 |
| Interface of that window | React 19, Tailwind CSS 4, in [`frontend/`](frontend) | the same |
| System work | systemd, UDisks, NetworkManager, PipeWire, KWin, fwupd, apt, Flatpak, Snap | Service Control Manager, SetupAPI, Windows Update Agent |
| Releases | GitHub Actions builds the `.deb` | GitHub Actions builds the installer and the zip |

More: [docs/architecture.md](docs/architecture.md), [docs/driver-updater.md](docs/driver-updater.md) and
[docs/widgets.md](docs/widgets.md).

## Contributing

Bug reports and pull requests are welcome. Please include your system and its version
and the steps to reproduce. See [CONTRIBUTING.md](CONTRIBUTING.md), the
[code of conduct](CODE_OF_CONDUCT.md), and [SECURITY.md](SECURITY.md) for
reporting security issues privately.

## Credits and license

GlassIsle is made by [KannanTechOfficial](https://github.com/KannanTechOfficial) from
[Windows All-in-One Utility](https://github.com/rafatahmed210907/desktopsoftware-claude) 1.6.2 by
[Tahsan Ahmed Rafat](https://github.com/rafatahmed210907) and contributors. **Thank you** for making it public.

**Thank you, [fursonek](https://github.com/fursonek)**, for making the source of
[Smooth](https://github.com/fursonek/smooth) public. The widgets and their smooth
motion are that work.

| Part | By | License |
| --- | --- | --- |
| Widgets: [Smooth](https://github.com/fursonek/smooth) | [fursonek](https://github.com/fursonek) | GPL-3.0 |
| Fast way into the Recycle Bin: [RustyFiles](https://github.com/gelenmedya/rustyfiles) | [Özer Güzel (gelenmedya)](https://github.com/gelenmedya) | MIT |
| Lyrics of songs: [LRCLIB](https://github.com/tranxuanthang/lrclib) (its free service, no code) | [tranxuanthang](https://github.com/tranxuanthang) | MIT |
| Debloat list: [Win11Debloat](https://github.com/Raphire/Win11Debloat) | [Raphire](https://github.com/Raphire) | MIT |
| List of program versions: [winget-pkgs](https://github.com/microsoft/winget-pkgs) | [Microsoft](https://github.com/microsoft) and contributors | MIT |
| Names and layouts of NVIDIA's colour functions: [NvAPIWrapper](https://github.com/falahati/NvAPIWrapper) (facts only, no code) | [falahati](https://github.com/falahati) | LGPL-3.0 |
| AMD's colour functions: [Display Library SDK](https://github.com/GPUOpen-LibrariesAndSDKs/display-library) | [AMD (GPUOpen)](https://github.com/GPUOpen-LibrariesAndSDKs) | MIT |
| Screen readers on Linux: [AccessKit](https://github.com/AccessKit/accesskit) | AccessKit contributors | MIT or Apache-2.0 |
| Original idea | [phenomenal911](https://github.com/phenomenal911) | |


### What you may do with it

This app is free and open source, for everybody. You may:

- use it on as many PCs as you like, at home, at school and at work
- read and change the code
- share it, and what you made from it, also in products you sell

What the license asks for: keep the license and the notices, and say what you changed. There is no
warranty. The full text counts, not this summary.

Released under the [Apache 2.0 license](LICENSE). Third-party notices are in
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md). The bar
(`glassisle` on Linux, `utility-widgets.exe` on Windows, source in `vendor/smooth`) are a separate program under
the GPL-3.0. Not affiliated with
Microsoft; Windows is a trademark of Microsoft Corporation.

