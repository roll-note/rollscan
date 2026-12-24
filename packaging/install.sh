#!/bin/sh
# Installs Rollscan on Linux or macOS, or updates it to the latest release:
#
#   curl -fsSL https://scan.roll-note.com/install.sh | sh
#
# With --pre, pre-releases (1.0.0-rc.1) count too:
#
#   curl -fsSL https://scan.roll-note.com/install.sh | sh -s -- --pre
#
# Debian, Ubuntu and their derivatives get the .deb package (gphoto2 and the serial port
# rule come with it). Any other Linux gets the AppImage in ~/.local/bin, with a menu entry,
# gphoto2 from its package manager and the serial port rule. Every command run as root is
# announced first.
#
# A Mac with Apple Silicon gets the .dmg's app in Applications. An Intel Mac, for which no
# build is published, builds the app itself, from the latest release's source, with Rust.
# gphoto2 comes from Homebrew.
set -eu

REPO_URL="https://forgejo.eliottbidault.fr/RollNote/rollscan"
API="https://forgejo.eliottbidault.fr/api/v1/repos/RollNote/rollscan"
DOCS="https://scan.roll-note.com/docs/installation/"

say() { printf '%s\n' "$*"; }
fail() { printf 'Rollscan: %s\n' "$*" >&2; exit 1; }

# Runs a command as root, saying so first. sudo asks for the password on the terminal,
# not on the standard input, which is this script when it is piped into sh.
as_root() {
    say "  As root: $*"
    if [ "$(id -u)" -eq 0 ]; then
        "$@"
    elif command -v sudo >/dev/null 2>&1; then
        sudo "$@"
    else
        fail "this needs root and sudo is missing. Run it as root, or install sudo."
    fi
}

download() { curl -fsSL --retry 3 -o "$2" "$1"; }

# Checks a file downloaded from $1 against the SHA256SUMS of the same release. Releases
# before 1.0.0 have none: those are only noted.
verify() {
    if ! download "${1%/*}/SHA256SUMS" "$work/SHA256SUMS" 2>/dev/null; then
        say "  This release has no SHA256SUMS: the download is not checked."
        return
    fi
    want=$(awk -v name="${1##*/}" '$2 == name || $2 == "*" name { print $1 }' "$work/SHA256SUMS")
    [ -n "$want" ] || fail "SHA256SUMS does not list ${1##*/}. See $DOCS"
    if command -v sha256sum >/dev/null 2>&1; then
        got=$(sha256sum "$2" | cut -d ' ' -f 1)
    else
        got=$(shasum -a 256 "$2" | cut -d ' ' -f 1)
    fi
    [ "$got" = "$want" ] \
        || fail "${1##*/} is not the file the release published (its SHA256 differs). Nothing was installed: run the command again, and report it if it keeps happening."
    say "  Checked against the release's SHA256SUMS."
}

# One page of the releases, newest first, without pre-releases (the download page offers
# the same) unless --pre was given.
fetch_releases() {
    download "$API/releases?limit=20&page=$1$stable_only" "$work/releases.json" \
        || fail "could not reach Forgejo to find the latest release."
}

# The newest release that has the file this system needs. Many releases have no files at
# all: look further back, page by page, until an empty page. Prints nothing if none has it.
latest_url() {
    page=1
    while :; do
        fetch_releases "$page"
        found=$(grep -o '"browser_download_url":"[^"]*"' "$work/releases.json" \
            | sed 's/^"browser_download_url":"//; s/"$//' \
            | grep -E "$1" \
            | head -n 1)
        if [ -n "$found" ]; then
            say "$found"
            return
        fi
        grep -q '"tag_name":' "$work/releases.json" || return 0
        page=$((page + 1))
    done
}

install_deb() {
    url=$(latest_url '_amd64\.deb$')
    [ -n "$url" ] || fail "no release has a .deb to download. See $DOCS"
    file="$work/${url##*/}"
    say "Downloading ${url##*/}"
    download "$url" "$file"
    verify "$url" "$file"
    # apt reads the package as its own unprivileged user: let it.
    chmod 755 "$work"
    chmod 644 "$file"
    say "Installing it, with gphoto2 and the serial port rule:"
    as_root apt-get install -y "$file"
    say ""
    say "Rollscan is installed: open it from your applications menu, or run 'rollscan'."
}

install_gphoto2() {
    if command -v gphoto2 >/dev/null 2>&1; then
        return
    fi
    say "Installing gphoto2, which controls the camera:"
    if command -v pacman >/dev/null 2>&1; then
        as_root pacman -S --needed --noconfirm gphoto2
    elif command -v dnf >/dev/null 2>&1; then
        as_root dnf install -y gphoto2
    elif command -v zypper >/dev/null 2>&1; then
        as_root zypper --non-interactive install gphoto2
    elif command -v xbps-install >/dev/null 2>&1; then
        as_root xbps-install -y gphoto2
    else
        say "  Your package manager isn't one this script knows: install gphoto2 yourself."
    fi
}

# Gives every user the Arduino's serial port, as the .deb does.
install_udev_rule() {
    rule=/etc/udev/rules.d/60-rollscan.rules
    download "$REPO_URL/raw/tag/$tag/packaging/60-rollscan.rules" "$work/60-rollscan.rules"
    if [ -f "$rule" ] && [ "$(cat "$rule")" = "$(cat "$work/60-rollscan.rules")" ]; then
        return
    fi
    say "Allowing you the Arduino's serial port (a udev rule):"
    as_root install -D -m 644 "$work/60-rollscan.rules" "$rule"
    # As packaging/postinst.sh: never fails the install (a container without udev is fine).
    if command -v udevadm >/dev/null 2>&1; then
        as_root udevadm control --reload-rules 2>/dev/null || true
        as_root udevadm trigger 2>/dev/null || true
    fi
}

install_appimage() {
    # x86_64 as cargo-packager names it, amd64 in the releases Tauri built
    url=$(latest_url '_(x86_64|amd64)\.AppImage$')
    [ -n "$url" ] || fail "no release has an AppImage to download. See $DOCS"
    tag=${url%/*}
    tag=${tag##*/}

    install_gphoto2
    install_udev_rule

    bin="$HOME/.local/bin"
    apps="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
    icons="${XDG_DATA_HOME:-$HOME/.local/share}/icons/hicolor/128x128/apps"
    mkdir -p "$bin" "$apps" "$icons"

    say "Downloading ${url##*/} to $bin/rollscan"
    # Both downloads first: one that fails leaves the installed app as it was.
    download "$url" "$work/rollscan"
    verify "$url" "$work/rollscan"
    download "$REPO_URL/raw/tag/$tag/icons/128x128.png" "$work/rollscan.png"
    chmod 755 "$work/rollscan"
    mv -f "$work/rollscan" "$bin/rollscan"
    mv -f "$work/rollscan.png" "$icons/rollscan.png"
    cat >"$apps/rollscan.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Rollscan
Comment=Scan film with a 3D-printed scanner and a tethered camera
Exec="$bin/rollscan"
Icon=rollscan
Categories=Graphics;Photography;
Terminal=false
StartupWMClass=rollscan
EOF
    if command -v update-desktop-database >/dev/null 2>&1; then
        update-desktop-database "$apps" 2>/dev/null || true
    fi

    say ""
    say "Rollscan $tag is installed: open it from your applications menu."
    case ":$PATH:" in
        *":$bin:"*) say "As a command: rollscan" ;;
        *) say "As a command: $bin/rollscan ($bin is not on your PATH)" ;;
    esac
}

# Finds Homebrew, which isn't on the PATH of a shell that never loaded its shellenv.
find_brew() {
    brew=$(command -v brew 2>/dev/null || true)
    for candidate in /opt/homebrew/bin/brew /usr/local/bin/brew; do
        if [ -z "$brew" ] && [ -x "$candidate" ]; then
            brew=$candidate
        fi
    done
}

install_brew_gphoto2() {
    find_brew
    if [ -z "$brew" ]; then
        say "Installing Homebrew, which installs gphoto2 (https://brew.sh):"
        # Its installer asks questions and the password: give it the terminal, not this
        # script's standard input.
        script=$(curl -fsSL --retry 3 https://raw.githubusercontent.com/Homebrew/install/HEAD/install.sh) \
            || fail "could not download Homebrew's installer."
        /bin/bash -c "$script" </dev/tty || fail "Homebrew didn't install. See https://brew.sh"
        find_brew
        [ -n "$brew" ] || fail "Homebrew installed, but brew can't be found."
    fi
    if "$brew" list --formula gphoto2 >/dev/null 2>&1; then
        return
    fi
    say "Installing gphoto2, which controls the camera:"
    "$brew" install gphoto2
}

# rustup's own environment file, which puts ~/.cargo/bin on the PATH.
# shellcheck source=/dev/null
install_rust() {
    if [ -f "$HOME/.cargo/env" ]; then
        . "$HOME/.cargo/env"
    fi
    if ! command -v cargo >/dev/null 2>&1; then
        say "Installing Rust (rustup, in ~/.cargo), which builds the app:"
        curl --proto '=https' --tlsv1.2 -fsSL --retry 3 https://sh.rustup.rs \
            | sh -s -- -y --profile minimal --no-modify-path \
            || fail "Rust didn't install. See https://rustup.rs"
        . "$HOME/.cargo/env"
    fi
    if ! cargo packager --version >/dev/null 2>&1; then
        say "Installing the packaging tool (cargo install cargo-packager), the first time only:"
        cargo install cargo-packager --locked
    fi
}

# /Applications, or ~/Applications for someone who can't write there.
applications() {
    dest=/Applications
    if [ ! -w "$dest" ]; then
        dest="$HOME/Applications"
        mkdir -p "$dest"
    fi
}

install_macos() {
    say "Note: this command is untested on a Mac. Please report how it goes."
    if pgrep -x rollscan >/dev/null 2>&1; then
        fail "Rollscan is open: quit it, then run this command again."
    fi
    url=
    if [ "$(uname -m)" = arm64 ]; then
        url=$(latest_url '_aarch64\.dmg$')
    fi
    if [ -n "$url" ]; then
        install_macos_dmg
    else
        install_macos_source
    fi
}

install_macos_dmg() {
    tag=${url%/*}
    tag=${tag##*/}

    install_brew_gphoto2

    say "Downloading ${url##*/}"
    download "$url" "$work/rollscan.dmg"
    verify "$url" "$work/rollscan.dmg"
    mkdir "$work/dmg"
    hdiutil attach -nobrowse -readonly -mountpoint "$work/dmg" "$work/rollscan.dmg" >/dev/null \
        || fail "could not open ${url##*/}."
    applications
    rm -rf "$dest/Rollscan.app"
    if ! ditto "$work/dmg/Rollscan.app" "$dest/Rollscan.app"; then
        hdiutil detach "$work/dmg" >/dev/null 2>&1 || true
        fail "could not copy Rollscan.app to $dest."
    fi
    hdiutil detach "$work/dmg" >/dev/null 2>&1 || true

    say ""
    say "Rollscan $tag is installed in $dest: open it from Launchpad or Spotlight."
    say "As a command: $dest/Rollscan.app/Contents/MacOS/rollscan"
}

install_macos_source() {
    if ! xcode-select -p >/dev/null 2>&1; then
        say "Building Rollscan needs Apple's command line tools. Opening their installer:"
        xcode-select --install 2>/dev/null || true
        fail "once they are installed, run this command again."
    fi

    fetch_releases 1
    tag=$(grep -o '"tag_name":"[^"]*"' "$work/releases.json" \
        | sed 's/^"tag_name":"//; s/"$//' \
        | head -n 1)
    [ -n "$tag" ] || fail "no release found. See $DOCS"

    install_brew_gphoto2
    install_rust

    say "Downloading Rollscan $tag's source"
    download "$REPO_URL/archive/$tag.tar.gz" "$work/source.tar.gz"
    mkdir "$work/source"
    tar -xzf "$work/source.tar.gz" -C "$work/source" --strip-components 1

    # Kept between runs, so an update only rebuilds what changed.
    CARGO_TARGET_DIR="$HOME/Library/Caches/rollscan-build"
    export CARGO_TARGET_DIR
    say "Building Rollscan $tag: several minutes the first time."
    (cd "$work/source" && cargo packager --release --formats app)
    app="$CARGO_TARGET_DIR/release/Rollscan.app"
    [ -d "$app" ] || fail "the build made no Rollscan.app. See $DOCS"

    applications
    rm -rf "$dest/Rollscan.app"
    ditto "$app" "$dest/Rollscan.app"

    say ""
    say "Rollscan $tag is installed in $dest: open it from Launchpad or Spotlight."
    say "As a command: $dest/Rollscan.app/Contents/MacOS/rollscan"
    say "The build files are kept in $CARGO_TARGET_DIR for the next update; delete them"
    say "to free the space."
}

main() {
    stable_only="&pre-release=false"
    for option in "$@"; do
        case "$option" in
            --pre) stable_only="" ;;
            *) fail "unknown option $option: there is only --pre, to install a pre-release." ;;
        esac
    done
    case "$(uname -s)" in
        Linux)
            case "$(uname -m)" in
                x86_64 | amd64) ;;
                *) fail "only x86_64 Linux has a build. Build the app yourself, as $DOCS explains." ;;
            esac
            ;;
        Darwin) ;;
        *) fail "this script is for Linux and macOS. See $DOCS" ;;
    esac
    command -v curl >/dev/null 2>&1 || fail "curl is missing: install it first."

    work=$(mktemp -d)
    trap 'rm -rf "$work"' EXIT
    trap 'exit 130' INT TERM

    if [ "$(uname -s)" = Darwin ]; then
        install_macos
    elif command -v apt-get >/dev/null 2>&1 && command -v dpkg >/dev/null 2>&1; then
        install_deb
    else
        install_appimage
    fi
}

# Everything runs from here: a download cut short runs nothing.
main "$@"
