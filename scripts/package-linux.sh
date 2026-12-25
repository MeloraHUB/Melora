#!/bin/bash
# Builds Linux release assets (deb, rpm, Arch package, AppImage, tar.gz and a
# raw binary for the in-app updater). Works on Ubuntu/Debian runners.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
VERSION="${VERSION:-$(grep '^version = "' "$ROOT/Cargo.toml" | head -1 | cut -d'"' -f2)}"
# Debian, RPM and Arch package metadata do not accept Cargo's hyphen prerelease form.
DEB_VERSION="${VERSION//-/\~}"
RPM_VERSION="${VERSION%%-*}"
RPM_RELEASE=1
if [[ "$VERSION" == *-* ]]; then
    RPM_RELEASE="0.${VERSION#*-}"
    RPM_RELEASE="${RPM_RELEASE//-/.}"
fi
ARCH_VERSION="${VERSION//-/.}"
GLIBC_MIN="${GLIBC_MIN:-2.39}"
TARGET="${CARGO_TARGET_DIR:-$ROOT/target}"
BIN="${1:-$TARGET/release/Melora}"
CLI="${2:-$TARGET/release/melora-cli}"
OUT="${OUT:-$ROOT/dist/linux}"

test -f "$BIN" || { echo "missing binary: $BIN"; exit 1; }
test -f "$CLI" || { echo "missing CLI: $CLI"; exit 1; }
mkdir -p "$OUT"
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
COMMON="$WORK/common"
mkdir -p "$COMMON/usr/bin" "$COMMON/usr/share/applications" \
         "$COMMON/usr/share/icons/hicolor/scalable/apps" \
         "$COMMON/usr/share/metainfo" \
         "$COMMON/usr/share/doc/melora"

install -m 755 "$BIN" "$COMMON/usr/bin/melora"
install -m 755 "$CLI" "$COMMON/usr/bin/melora-cli"
strip --strip-unneeded "$COMMON/usr/bin/melora" "$COMMON/usr/bin/melora-cli" 2>/dev/null || true
install -m 755 "$COMMON/usr/bin/melora" "$OUT/Melora-${VERSION}-linux-x86_64"
for icon in "$ROOT"/packaging/linux/hicolor/*/apps/melora.png; do
    [[ -f "$icon" ]] || continue
    size="$(basename "$(dirname "$(dirname "$icon")")")"
    install -D -m 644 "$icon" "$COMMON/usr/share/icons/hicolor/$size/apps/melora.png"
done
install -m 644 "$ROOT/packaging/linux/hicolor/scalable/apps/melora.svg" "$COMMON/usr/share/icons/hicolor/scalable/apps/melora.svg"
install -m 644 "$ROOT/packaging/linux/io.github.melorahub.Melora.desktop" "$COMMON/usr/share/applications/io.github.melorahub.Melora.desktop"
install -m 644 "$ROOT/packaging/linux/io.github.melorahub.Melora.metainfo.xml" "$COMMON/usr/share/metainfo/io.github.melorahub.Melora.metainfo.xml"
install -m 644 "$ROOT/README.md" "$COMMON/usr/share/doc/melora/README.md"
install -m 644 "$ROOT/LINUX.md" "$COMMON/usr/share/doc/melora/LINUX.md"
install -m 644 "$ROOT/LICENSE" "$COMMON/usr/share/doc/melora/LICENSE"
install -m 644 "$ROOT/ATTRIBUTION.md" "$COMMON/usr/share/doc/melora/ATTRIBUTION.md"
if [ -f "$ROOT/crates/rustify-playplay/src/data/NOTICE.md" ]; then
    install -m 644 "$ROOT/crates/rustify-playplay/src/data/NOTICE.md" "$COMMON/usr/share/doc/melora/PLAYPLAY_NOTICE.md"
fi

cat > "$COMMON/usr/share/doc/melora/copyright" <<EOF
Melora ${VERSION}
Copyright (c) 2026 Rustify contributors; Melora contributors

MIT License (full text in /usr/share/doc/melora/LICENSE)

Third-party notices:
The compiled binary embeds PlayPlay clean-room resources derived from
SpotiRip-Lossless (https://github.com/mcbabel/SpotiRip-Lossless), licensed
CC BY-NC-SA 4.0 (https://creativecommons.org/licenses/by-nc-sa/4.0/).
See PLAYPLAY_NOTICE.md.
EOF

# Debian / Ubuntu
cp -a "$COMMON" "$WORK/deb"
mkdir -p "$WORK/deb/DEBIAN"
SIZE=$(du -sk "$COMMON" | cut -f1)
cat > "$WORK/deb/DEBIAN/control" <<EOF
Package: melora
Version: ${DEB_VERSION}
Section: sound
Priority: optional
Architecture: amd64
Maintainer: Melora <melora@localhost>
Installed-Size: ${SIZE}
Depends: libc6 (>= ${GLIBC_MIN}), libasound2t64, libssl3t64, libgcc-s1, libzstd1, zlib1g, libxkbcommon0, libx11-6, libwayland-client0, libvulkan1
Recommends: xdg-utils, zenity | kdialog, mesa-vulkan-drivers
Description: Independent Spotify client with Liquid Glass UI
 Melora is a native Spotify client built in Rust with its own playback engine.
 It supports browsing, search, library, playlists, queue/autoplay, lyrics,
 equalizer with effects, local files and Discord Rich Presence.
EOF
dpkg-deb --build --root-owner-group "$WORK/deb" "$OUT/melora_${VERSION}_amd64.deb" >/dev/null

# RPM
mkdir -p "$WORK/rpm-src/melora-${VERSION}" "$WORK/rpmbuild/SPECS" "$WORK/rpmbuild/SOURCES"
cp -a "$COMMON/." "$WORK/rpm-src/melora-${VERSION}/"
tar -C "$WORK/rpm-src" -czf "$WORK/rpmbuild/SOURCES/melora-${VERSION}.tar.gz" "melora-${VERSION}"
cat > "$WORK/rpmbuild/SPECS/melora.spec" <<EOF
%global debug_package %{nil}
Name: melora
Version: ${RPM_VERSION}
Release: ${RPM_RELEASE}
Summary: Independent Spotify client with Liquid Glass UI
License: MIT AND CC-BY-NC-SA-4.0
BuildArch: x86_64
Source0: melora-${VERSION}.tar.gz
Requires: glibc >= ${GLIBC_MIN}, alsa-lib, openssl-libs, libgcc, zstd, zlib, libxkbcommon, libX11, wayland-client, vulkan-loader
%description
melora is a native Spotify client built in Rust with its own playback engine.
It supports browsing, search, library, playlists, queue/autoplay, lyrics,
equalizer with effects, local files and Discord Rich Presence.
%prep
%setup -q -n melora-${VERSION}
%build
%install
mkdir -p %{buildroot}/usr/bin %{buildroot}/usr/share/applications %{buildroot}/usr/share/metainfo %{buildroot}/usr/share/icons/hicolor/scalable/apps %{buildroot}/usr/share/doc/melora
install -m 0755 usr/bin/melora %{buildroot}/usr/bin/melora
install -m 0755 usr/bin/melora-cli %{buildroot}/usr/bin/melora-cli
install -m 0644 usr/share/applications/io.github.melorahub.Melora.desktop %{buildroot}/usr/share/applications/io.github.melorahub.Melora.desktop
install -m 0644 usr/share/metainfo/io.github.melorahub.Melora.metainfo.xml %{buildroot}/usr/share/metainfo/io.github.melorahub.Melora.metainfo.xml
install -m 0644 usr/share/icons/hicolor/scalable/apps/melora.svg %{buildroot}/usr/share/icons/hicolor/scalable/apps/melora.svg
cp -a usr/share/doc/melora/. %{buildroot}/usr/share/doc/melora/
%files
/usr/bin/melora
/usr/bin/melora-cli
/usr/share/applications/io.github.melorahub.Melora.desktop
/usr/share/metainfo/io.github.melorahub.Melora.metainfo.xml
/usr/share/icons/hicolor/scalable/apps/melora.svg
/usr/share/doc/melora
%changelog
* Sun Dec 20 2026 Melora contributors <melora@localhost> - ${RPM_VERSION}-${RPM_RELEASE}
- Rustify ${VERSION}
EOF
rpmbuild --define "_topdir $WORK/rpmbuild" -bb "$WORK/rpmbuild/SPECS/melora.spec" > "$WORK/rpmbuild.log" 2>&1 || { tail -60 "$WORK/rpmbuild.log"; exit 1; }
cp "$(find "$WORK/rpmbuild/RPMS" -name '*.rpm' | head -1)" "$OUT/melora-${VERSION}-1.x86_64.rpm"

# Portable tar.gz
mkdir -p "$WORK/tar/melora-${VERSION}-linux-x86_64"
cp "$COMMON/usr/bin/melora" "$COMMON/usr/bin/melora-cli" "$ROOT/packaging/linux/hicolor/scalable/apps/melora.svg" \
   "$COMMON/usr/share/metainfo/io.github.melorahub.Melora.metainfo.xml" \
   "$ROOT/README.md" "$ROOT/LINUX.md" "$ROOT/LICENSE" "$ROOT/ATTRIBUTION.md" "$COMMON/usr/share/doc/melora/copyright" \
   "$WORK/tar/melora-${VERSION}-linux-x86_64/"
if [ -f "$COMMON/usr/share/doc/melora/PLAYPLAY_NOTICE.md" ]; then
    cp "$COMMON/usr/share/doc/melora/PLAYPLAY_NOTICE.md" "$WORK/tar/melora-${VERSION}-linux-x86_64/"
fi
cat > "$WORK/tar/melora-${VERSION}-linux-x86_64/install.sh" <<'EOF'
#!/bin/sh
set -eu
DIR="$(cd "$(dirname "$0")" && pwd)"
PREFIX="${PREFIX:-$HOME/.local}"
BIN="$PREFIX/bin"
DATA="${XDG_DATA_HOME:-$PREFIX/share}"
mkdir -p "$BIN" "$DATA/applications" "$DATA/metainfo" "$DATA/icons/hicolor/scalable/apps"
install -m 755 "$DIR/melora" "$BIN/melora"
install -m 755 "$DIR/melora-cli" "$BIN/melora-cli"
install -m 644 "$DIR/melora.svg" "$DATA/icons/hicolor/scalable/apps/melora.svg"
install -m 644 "$DIR/io.github.melorahub.Melora.metainfo.xml" "$DATA/metainfo/io.github.melorahub.Melora.metainfo.xml"
cat > "$DATA/applications/io.github.melorahub.Melora.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=melora
GenericName=Music Player
Comment=Independent Spotify client
Exec="$BIN/melora"
Icon=io.github.melorahub.Melora
Terminal=false
Categories=AudioVideo;Audio;Player;
Keywords=music;spotify;player;streaming;
StartupNotify=true
StartupWMClass=melora
DESKTOP
chmod 644 "$DATA/applications/io.github.melorahub.Melora.desktop"
echo "Installed: $BIN/melora"
EOF
chmod 755 "$WORK/tar/melora-${VERSION}-linux-x86_64/melora" "$WORK/tar/melora-${VERSION}-linux-x86_64/melora-cli" "$WORK/tar/melora-${VERSION}-linux-x86_64/install.sh"
tar -C "$WORK/tar" -czf "$OUT/melora-${VERSION}-linux-x86_64.tar.gz" "melora-${VERSION}-linux-x86_64"

# AppImage
APPDIR="$WORK/AppDir"
mkdir -p "$APPDIR/usr/bin" "$APPDIR/usr/share/applications" "$APPDIR/usr/share/icons/hicolor/scalable/apps" "$APPDIR/usr/share/metainfo" "$APPDIR/usr/share/doc/melora"
cp -a "$COMMON/." "$APPDIR/"
cp "$COMMON/usr/share/applications/io.github.melorahub.Melora.desktop" "$APPDIR/io.github.melorahub.Melora.desktop"
cp "$ROOT/packaging/linux/hicolor/scalable/apps/melora.svg" "$APPDIR/melora.svg"
cp "$ROOT/packaging/linux/hicolor/scalable/apps/melora.svg" "$APPDIR/.DirIcon"
printf '#!/bin/sh\nset -e\nHERE="$(dirname "$(readlink -f "$0")")"\nexec "$HERE/usr/bin/melora" "$@"\n' > "$APPDIR/AppRun"
chmod 755 "$APPDIR/AppRun"
TOOLS="${TOOLS:-$ROOT/dist/.cache-tools}"
mkdir -p "$TOOLS"
APPIMAGETOOL="${APPIMAGETOOL:-$TOOLS/appimagetool-x86_64.AppImage}"
if [ ! -x "$APPIMAGETOOL" ]; then
    curl -L --fail --retry 3 -m 180 -o "$APPIMAGETOOL" \
        "https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-x86_64.AppImage"
    chmod +x "$APPIMAGETOOL"
fi
ARCH=x86_64 APPIMAGE_EXTRACT_AND_RUN=1 "$APPIMAGETOOL" --no-appstream "$APPDIR" "$OUT/Melora-${VERSION}-x86_64.AppImage" > "$WORK/appimagetool.log" 2>&1 || { cat "$WORK/appimagetool.log"; exit 1; }

# Arch Linux
AROOT="$WORK/arch"
mkdir -p "$AROOT/usr/bin" "$AROOT/usr/share/applications" "$AROOT/usr/share/metainfo" "$AROOT/usr/share/icons/hicolor/scalable/apps" "$AROOT/usr/share/doc/melora"
cp "$COMMON/usr/bin/melora" "$COMMON/usr/bin/melora-cli" "$AROOT/usr/bin/"
cp "$COMMON/usr/share/applications/io.github.melorahub.Melora.desktop" "$AROOT/usr/share/applications/"
cp "$COMMON/usr/share/metainfo/io.github.melorahub.Melora.metainfo.xml" "$AROOT/usr/share/metainfo/"
cp "$COMMON/usr/share/icons/hicolor/scalable/apps/melora.svg" "$AROOT/usr/share/icons/hicolor/scalable/apps/"
cp -a "$COMMON/usr/share/doc/melora/." "$AROOT/usr/share/doc/melora/"
BUILDDATE=$(date +%s)
SIZE=$(du -sb "$AROOT" | cut -f1)
cat > "$AROOT/.PKGINFO" <<EOF
# Generated by package script
pkgname = melora
pkgbase = melora
pkgver = ${ARCH_VERSION}-1
pkgdesc = Independent Spotify client with Liquid Glass UI
builddate = ${BUILDDATE}
packager = Melora <melora@localhost>
size = ${SIZE}
arch = x86_64
license = MIT
license = CC-BY-NC-SA-4.0
depend = glibc>=${GLIBC_MIN}
depend = alsa-lib
depend = openssl
depend = gcc-libs
depend = zstd
depend = zlib
depend = libxkbcommon
depend = libx11
depend = wayland
depend = vulkan-icd-loader
optdepend = xdg-utils: open links in browser
optdepend = zenity: folder picker
optdepend = kdialog: folder picker
optdepend = mesa: software Vulkan fallback
EOF
cat > "$AROOT/.BUILDINFO" <<EOF
format = 2
pkgname = melora
pkgbase = melora
pkgver = ${ARCH_VERSION}-1
pkgarch = x86_64
packager = Melora <melora@localhost>
builddate = ${BUILDDATE}
builddir = /build
EOF
(cd "$AROOT" && LC_ALL=C.UTF-8 bsdtar --format=mtree --options='!all,use-set,type,uid,gid,mode,time,size,md5,sha256,link' --uid 0 --gid 0 -czf "$WORK/mtree" .)
mv "$WORK/mtree" "$AROOT/.MTREE"
tar --zstd --numeric-owner --owner=0 --group=0 -cf "$OUT/melora-${VERSION}-1-x86_64.pkg.tar.zst" -C "$AROOT" .PKGINFO .BUILDINFO .MTREE usr

(
  cd "$OUT"
  sha256sum "melora_${VERSION}_amd64.deb" \
            "melora-${VERSION}-1.x86_64.rpm" \
            "melora-${VERSION}-1-x86_64.pkg.tar.zst" \
            "melora-${VERSION}-linux-x86_64.tar.gz" \
            "Melora-${VERSION}-x86_64.AppImage" \
            "Melora-${VERSION}-linux-x86_64" > SHA256SUMS.txt
)
ls -lh "$OUT" | tail -12
