#!/bin/sh
# Builds the Linux packages, rollscan_X.Y.Z_amd64.deb and rollscan_X.Y.Z_x86_64.AppImage,
# in target/release/ (or $CARGO_TARGET_DIR/release/).
#
#   packaging/linux/build.sh
#
# Needs Rust, cargo-packager (cargo install cargo-packager --locked), GPUI's libraries
# (docs/installation.md) and ar (binutils). Build the released packages on Debian 13, the
# oldest system they are for: built on a newer one, the app asks for its newer glibc.
#
# cargo-packager makes both packages from Cargo.toml's [package.metadata.packager], but
# gives a .deb no maintainer script: this adds packaging/postinst.sh to the .deb, so that
# the serial port rule counts for an Arduino already plugged in.
set -eu

root=$(cd "$(dirname "$0")/../.." && pwd)
cd "$root"

# cargo-packager gives the AppImage's launcher a mode other users can't run it with, which
# appimagetool refuses. It leaves one already in its cache as it is: put it there first.
tools="${XDG_CACHE_HOME:-$HOME/.cache}/.cargo-packager/AppImage"
mkdir -p "$tools"
[ -f "$tools/AppRun-x86_64" ] || curl -fsSL --retry 3 -o "$tools/AppRun-x86_64" \
    https://github.com/tauri-apps/binary-releases/releases/download/apprun-old/AppRun-x86_64
chmod 755 "$tools/AppRun-x86_64"

# linuxdeploy's own strip is too old for the libraries of a recent system (Arch):
# leave them as they are. linuxdeploy and its plugin are AppImages themselves: unpacked
# rather than mounted, they run without FUSE (in a container).
NO_STRIP=1 APPIMAGE_EXTRACT_AND_RUN=1 cargo packager --release --formats deb,appimage

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
deb="${CARGO_TARGET_DIR:-$root/target}/release/rollscan_${version}_amd64.deb"
[ -f "$deb" ] || { echo "cargo-packager made no $deb" >&2; exit 1; }

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cd "$work"
ar x "$deb"
mkdir control
tar -xzf control.tar.gz -C control
install -m 755 "$root/packaging/postinst.sh" control/postinst
# A pre-release (1.0.0-rc.1) is written 1.0.0~rc.1: dpkg reads what follows a hyphen as a
# Debian revision, and would put 1.0.0 before it; a tilde puts it before 1.0.0.
sed -i 's/^\(Version: [^-]*\)-/\1~/' control/control
tar -czf control.tar.gz --owner=0 --group=0 -C control .
# The members in the order dpkg reads them
rm -f "$deb"
ar rc "$deb" debian-binary control.tar.gz data.tar.gz

echo "Built $deb (with packaging/postinst.sh) and the AppImage next to it"
