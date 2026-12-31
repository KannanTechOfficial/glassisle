# GlassIsle on Linux

The same app as on Windows, from the same source. What is below the interface is chosen when it is built. Made for KDE Plasma 6
on Wayland (Ubuntu); other desktops with a layer shell may show the bar, but have no list of windows and no previews.

## Install

`sudo apt install ./glassisle_*_amd64.deb` from the [releases](https://github.com/KannanTechOfficial/glassisle/releases). It needs
Plasma 6 on Wayland, so Ubuntu 24.10 or newer.

## Build

```sh
npm --prefix frontend ci     # or pnpm install in frontend, and NPM=pnpm for the next line
scripts/package-linux.sh     # the bar, the utility window and dist/glassisle_VERSION_amd64.deb
```

It needs the headers of WebKitGTK 4.1, libsoup 3 and libayatana-appindicator. For work on the bar alone:

```sh
cd vendor/smooth && cargo build --profile linux -p smooth-shell --bin smooth-linux --features linux
```

`build:linux` in `frontend` puts the words for Linux in the place of those for Windows (`frontend/linux-words.ts`).

## Use

| Command | What it does |
|---|---|
| `glassisle --install` | puts it among the applications, so that KWin says which windows are open |
| `glassisle --replace-kde` | takes the place of the panels and pop-ups of Plasma, now and after signing in |
| `glassisle --restore-kde` | gives them back |
| `glassisle --show home` | opens a panel of the running bar; also `start`, `quick`, `day`, `clips`, `settings`, `tasks` |
| `glassisle --quit`, `--reload`, `--arrange` | what the utility window asks of it |

In the settings of the bar:

- **Dock and top bar**: only the apps stay at the lower edge, as a dock. The greeting goes to the top left, everything else to the
  top right. Off at first, so the bar looks as it does on Windows.
- **Icon size**: 16 to 64 on Linux. The dock grows with it.
- **Size**: the whole interface. With “Make room for all of them” it gets smaller by itself when the bar is full.
- **Hide by itself**: never, when a window is in the way, or always. With “Dock and top bar” each of the two goes and comes for
  itself: the edge of the screen it stands at brings it back, and maximised windows get the whole screen.

Should the bar ever end by a mistake, it is started again. Only when that fails several times does Plasma get its panels back.

## What is different, and why

| Feature | On Linux |
|---|---|
| Icons, fonts | Fluent System Icons and the fonts of the system, since those of Windows may not be passed on |
| Glass behind the windows of other programs | only an effect inside KWin can do that, so its page is left out |
| Glass of the bar | “Live” is blurred by KWin. To be seen, it needs the surface “Glass”: pure white and black let nothing through |
| Cards on the lock screen | painted onto its picture. The one from before comes back when they are switched off or the bar ends |
| Icons on the desktop | hidden by a filter in the folder view of Plasma, and shown again when the bar ends. They do not fade |
| Several monitors | a bar on each, or only on those chosen. The bar of every further screen is a program of its own (about 40 MB), started by the first. To-dos, appointments, notifications, screen time and the clipboard list are the same on all. Shortcuts and the cards on the desktop are on the main one |
| Fractional scale | drawn at the next whole scale and made to fit by KWin |
| Screen readers | the bar and its panels are there for Orca (AT-SPI), and can be used with Tab, the arrow keys and Enter. The island and the cards are read as well |
| Live captions | Plasma has none |
| Settings of the system | on the pages under “System” of the utility window (`glassisle-utility --page control/network`). A few of Plasma alone, such as those for a drawing tablet, still open its own settings |
| Keys and mouse on the screen | read from `/dev/input`, since Wayland shows no program the keys that are meant for another one. Your account has to be in the group `input` (`sudo usermod -aG input $USER`, then sign in again), and every program you start can read the keys then. A tap on a touchpad is no button there, only a press. The letters are those of a US keyboard |
| Frames per second of a game | counted by [MangoHud](https://github.com/flightlessmango/MangoHud) (`sudo apt install mangohud`), which works inside the game: no service of the system counts them as on Windows. While the overlay shows FPS, the bar starts games, and launchers such as Steam, through it, with nothing of MangoHud on the screen. Whatever ran before has to be started again. Games in Flatpak or Snap are not counted. Some games with anti-cheat software may not allow it: start those while FPS is switched off |
| Drivers | part of the kernel: the page lists devices with their driver, and offers firmware through fwupd. No backup of drivers |
| Program updates | apt, Flatpak and Snap in place of winget |
| Game components | drivers, launchers and runtimes from apt in place of DirectX and Visual C++ |
| Debloat | a list of its own (`crates/core-debloat/data/linux.json`): settings of KDE, units of systemd, packages |
| Services, startup, power plans, visual effects | systemd, autostart folders, power-profiles-daemon, effects of KWin |
| Display colours | a colour profile for each monitor, set through KScreen. Vibrance and hue work with every graphics card |
| Disk health | UDisks |
| Restore point | Timeshift, if it is installed |
| Administrator | nothing runs as one. Each step that needs the password asks for it through polkit |
| Updates of the app | not from within the app: they come with a new package |

## What it changes on your system

`--replace-kde` moves the panels of Plasma out of `plasma-org.kde.plasma.desktop-appletsrc`, turns the pop-ups of Plasma off and
starts `glassisle.service`. A copy of everything lies in `~/.local/share/Smooth/kde-before`, and `--restore-kde` puts it back.
