#!/bin/sh
# Builds the Mac package, Rollscan_X.Y.Z_<arch>.dmg (aarch64 on Apple Silicon), in
# target/release/ (or $CARGO_TARGET_DIR/release/).
#
#   packaging/macos/build.sh
#
# Runs on a Mac with Rust, Apple's command line tools and cargo-packager
# (cargo install cargo-packager --locked).
#
# cargo-packager makes Rollscan.app from Cargo.toml's [package.metadata.packager]. The app
# isn't signed with an Apple certificate, so it is signed "ad hoc" here: without any
# signature over the whole bundle, a downloaded copy is refused as damaged, where an ad hoc
# one can be opened from Privacy & Security. The .dmg is made with hdiutil rather than
# cargo-packager, whose .dmg drives the Finder with AppleScript, which a build machine
# without a session may refuse.
set -eu

root=$(cd "$(dirname "$0")/../.." && pwd)
cd "$root"

cargo packager --release --formats app

out="${CARGO_TARGET_DIR:-$root/target}/release"
app="$out/Rollscan.app"
[ -d "$app" ] || { echo "cargo-packager made no $app" >&2; exit 1; }
codesign --force --deep --sign - "$app"
codesign --verify --deep --strict "$app"

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
case "$(uname -m)" in
    arm64) arch=aarch64 ;;
    *) arch=$(uname -m) ;;
esac
dmg="$out/Rollscan_${version}_${arch}.dmg"

# The app next to a link to Applications, to drag it onto
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
ditto "$app" "$work/Rollscan.app"
ln -s /Applications "$work/Applications"
rm -f "$dmg"
hdiutil create -volname Rollscan -srcfolder "$work" -fs HFS+ -format UDZO -ov "$dmg"

echo "Built $dmg"
