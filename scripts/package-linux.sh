#!/bin/sh
# Copyright 2026 KannanTechOfficial and contributors
# SPDX-License-Identifier: Apache-2.0
#
# Builds dist/glassisle_VERSION_amd64.deb: the bar and the utility window.
# Usage: scripts/package-linux.sh [--packed]   (--packed: both programs are built already)
set -eu
cd "$(dirname "$0")/.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
target=${CARGO_TARGET_DIR:-target}
if [ "${1:-}" != --packed ]; then
  (cd vendor/smooth && GLASSISLE_VERSION="$version" CARGO_TARGET_DIR=target cargo build --locked --profile final -p smooth-shell --bin smooth-linux --features linux)
  (cd frontend && "${NPM:-npm}" run build:linux)
  cargo build --locked --release -p windows-all-in-one-utility --features custom-protocol
fi
stage=dist/deb
rm -rf dist/deb
mkdir -p $stage/DEBIAN $stage/usr/bin $stage/usr/share/applications $stage/usr/share/doc/glassisle
install -m 755 vendor/smooth/target/final/smooth-linux $stage/usr/bin/glassisle
install -m 755 "$target/release/windows-all-in-one-utility" $stage/usr/bin/glassisle-utility
for size in 32x32:32x32 128x128:128x128 128x128@2x:256x256 icon:512x512; do
  folder=$stage/usr/share/icons/hicolor/${size#*:}/apps
  mkdir -p "$folder"
  install -m 644 "crates/app/icons/${size%%:*}.png" "$folder/glassisle.png"
  install -m 644 "crates/app/icons/${size%%:*}.png" "$folder/glassisle-utility.png"
done
# KWin gives the list of windows and their pictures only to programs whose file has these keys.
cat > $stage/usr/share/applications/glassisle.desktop <<'END'
[Desktop Entry]
Type=Application
Name=GlassIsle
Comment=A floating bar of glass islands
Exec=/usr/bin/glassisle
Icon=glassisle
Categories=Utility;
X-KDE-Wayland-Interfaces=org_kde_plasma_window_management,org_kde_plasma_virtual_desktop_management,org_kde_kwin_fake_input
X-KDE-DBUS-Restricted-Interfaces=org.kde.KWin.ScreenShot2
END
cat > $stage/usr/share/applications/glassisle-utility.desktop <<'END'
[Desktop Entry]
Type=Application
Name=GlassIsle Utility
Comment=Look after the computer: monitor, clean up, widgets and settings
Exec=/usr/bin/glassisle-utility
Icon=glassisle-utility
Categories=Utility;
StartupWMClass=glassisle-utility
END
cat > $stage/usr/share/doc/glassisle/copyright <<'END'
/usr/bin/glassisle-utility: Apache-2.0, see LICENSE.
/usr/bin/glassisle: GPL-3.0, made from Smooth by fursonek (https://github.com/fursonek/smooth), see BAR-LICENSE.
  Its source is in vendor/smooth of https://github.com/KannanTechOfficial/glassisle
Both: see THIRD_PARTY_NOTICES.md.
END
install -m 644 LICENSE NOTICE THIRD_PARTY_NOTICES.md $stage/usr/share/doc/glassisle/
install -m 644 vendor/smooth/LICENSE $stage/usr/share/doc/glassisle/BAR-LICENSE
cat > $stage/DEBIAN/control <<END
Package: glassisle
Version: $version
Architecture: amd64
Maintainer: KannanTechOfficial <noreply@github.com>
Installed-Size: $(du -sk $stage/usr | cut -f1)
Section: utils
Priority: optional
Homepage: https://github.com/KannanTechOfficial/glassisle
Depends: libc6 (>= 2.39), libgtk-3-0t64 | libgtk-3-0, libwebkit2gtk-4.1-0, libsoup-3.0-0, libdbus-1-3, libxkbcommon0, libayatana-appindicator3-1, libsqlite3-0, pulseaudio-utils, network-manager, kde-spectacle | spectacle, kscreen, pciutils
Recommends: plasma-desktop (>= 4:6), playerctl, fwupd, udisks2, power-profiles-daemon, mangohud
Description: Dock, top bar, island and system tools for KDE Plasma 6
 A dock, a top bar and an island of glass in place of the panels of Plasma,
 with Start, quick settings, notifications, a clipboard list and previews of
 windows, and a window with tools that look after the computer.
END
dpkg-deb --root-owner-group --build $stage "dist/glassisle_${version}_amd64.deb"
rm -rf dist/deb
