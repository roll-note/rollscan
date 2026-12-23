#!/bin/sh
# Builds the Linux packages of a release, the way the published ones are: on Debian 13, in
# a container, from a commit rather than the files being worked on.
#
#   packaging/linux/release.sh [commit]      (origin/main when not given)
#
# Needs Docker. Everything is built from nothing: count on ten minutes or more. The .deb
# and the AppImage end up in target/linux-release/. CARGO_BUILD_JOBS=4 spares the memory.
set -eu

root=$(cd "$(dirname "$0")/../.." && pwd)
commit=$(git -C "$root" rev-parse --verify "${1:-origin/main}^{commit}")
out="$root/target/linux-release"
echo "Building $(git -C "$root" log -1 --format='%h %s' "$commit")"

rm -rf "$out"
mkdir -p "$out/src"
git -C "$root" archive -o "$out/src.tar" "$commit"
tar -xf "$out/src.tar" -C "$out/src"
rm "$out/src.tar"

# The libraries and the Rust version are those of .forgejo/actions/rust/action.yml.
docker run --rm -i -e CARGO_BUILD_JOBS -e OWNER="$(id -u):$(id -g)" -v "$out/src:/src" \
    debian:13 sh -eu <<'EOF'
trap 'chown -R "$OWNER" /src' EXIT
export DEBIAN_FRONTEND=noninteractive
apt-get update -q </dev/null
apt-get install -y -q --no-install-recommends ca-certificates curl build-essential \
    pkg-config file libxkbcommon-x11-dev libfontconfig-dev libfreetype-dev libxcb1-dev </dev/null
curl --proto '=https' --tlsv1.2 -fsSL -o /tmp/rustup.sh https://sh.rustup.rs
sh /tmp/rustup.sh -y --no-modify-path --profile minimal --default-toolchain 1.100.0 </dev/null
. "$HOME/.cargo/env"
cargo install cargo-packager --locked </dev/null
/src/packaging/linux/build.sh </dev/null
EOF

mv "$out"/src/target/release/rollscan_*_amd64.deb \
    "$out"/src/target/release/rollscan_*_x86_64.AppImage "$out/"
rm -rf "$out/src"
echo "In $out:"
ls -l "$out"
