#!/usr/bin/env bash
# Film Scanner installer for Linux (tested on Arch Linux; also used inside WSL2 on Windows).
#
#   ./install.sh            install, or update from a newer download
#   ./install.sh --dry-run  show what it would do, change nothing
#
# It installs gphoto2 and uv if they're missing, copies the scanner to
# ~/.local/share/film-scanner, installs its Python packages there, gives you access to the
# Arduino's serial port, and adds "Film Scanner" to your applications menu.
# Every step that needs your password says so first.
set -euo pipefail

DRY=0
[[ "${1:-}" == "--dry-run" ]] && DRY=1

SRC="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
DEST="${FILM_SCANNER_HOME:-$HOME/.local/share/film-scanner}"
APPS="$HOME/.local/share/applications"

say() { printf '\n==> %s\n' "$*"; }
note() { printf '    %s\n' "$*"; }
run() {
    if ((DRY)); then
        printf '    would run: %s\n' "$*"
    else
        "$@"
    fi
}
die() { printf '\nError: %s\n' "$*" >&2; exit 1; }

is_wsl() { grep -qi microsoft /proc/version 2>/dev/null; }

case "$DEST" in
    "" | "/" | "$HOME" | "$HOME/") die "refusing to install into '$DEST': set FILM_SCANNER_HOME to a folder of its own" ;;
esac

((DRY)) && say "Dry run: nothing will be changed."

# ----------------------------------------------------------------- package manager
if command -v pacman >/dev/null; then
    PM="pacman"; INSTALL=(sudo pacman -S --needed --noconfirm); SERIAL_GROUP="uucp"
elif command -v apt-get >/dev/null; then
    PM="apt"; INSTALL=(sudo apt-get install -y); SERIAL_GROUP="dialout"
elif command -v dnf >/dev/null; then
    PM="dnf"; INSTALL=(sudo dnf install -y); SERIAL_GROUP="dialout"
else
    PM=""; INSTALL=(); SERIAL_GROUP="dialout"
fi

# ----------------------------------------------------------------- gphoto2
say "gphoto2 (controls the camera)"
if command -v gphoto2 >/dev/null; then
    note "already installed"
elif [[ -z "$PM" ]]; then
    die "gphoto2 is missing and this system has no pacman, apt or dnf. Install gphoto2 with your package manager, then run this again."
else
    note "Installing it with $PM. This needs your password (sudo)."
    [[ "$PM" == "apt" ]] && run sudo apt-get update
    run "${INSTALL[@]}" gphoto2
fi

# ----------------------------------------------------------------- uv
say "uv (installs the scanner's Python packages)"
UV="$(command -v uv || true)"
[[ -z "$UV" && -x "$HOME/.local/bin/uv" ]] && UV="$HOME/.local/bin/uv"
if [[ -n "$UV" ]]; then
    note "already installed"
else
    note "Installing it in your home folder with its official installer (no password needed)."
    if ((DRY)); then
        note "would run: curl -LsSf https://astral.sh/uv/install.sh | sh"
    else
        curl -LsSf https://astral.sh/uv/install.sh | sh
    fi
    UV="$HOME/.local/bin/uv"
fi

# ----------------------------------------------------------------- the scanner itself
say "The scanner software, in $DEST"
if [[ "$SRC" == "$DEST" ]]; then
    note "already running from there: nothing to copy"
else
    note "Copying it there (replaces an older version; your settings are kept)."
    run mkdir -p "$DEST"
    # remove the old code but keep .venv, so updating doesn't re-download everything
    run find "$DEST" -mindepth 1 -maxdepth 1 ! -name .venv -exec rm -rf {} +
    if ((DRY)); then
        note "would copy $SRC into $DEST"
    else
        (cd "$SRC" && tar --exclude=.git --exclude=.venv --exclude=.superpowers \
            --exclude=__pycache__ --exclude=.pytest_cache -cf - .) | (cd "$DEST" && tar -xf -)
    fi
fi
note "Installing its Python packages (first time: a minute or two)."
run "$UV" sync --no-dev --project "$DEST"

# ----------------------------------------------------------------- serial port access
say "Access to the Arduino's serial port"
if id -nG "$USER" | tr ' ' '\n' | grep -qx "$SERIAL_GROUP"; then
    note "you're already in the '$SERIAL_GROUP' group"
else
    note "Adding you to the '$SERIAL_GROUP' group. This needs your password (sudo)."
    note "Log out and back in afterwards, or the app won't be able to open the port."
    run sudo usermod -aG "$SERIAL_GROUP" "$USER"
fi

# ----------------------------------------------------------------- launcher
if is_wsl; then
    say "Running inside WSL2"
    note "No menu entry here: on Windows, use the 'Film Scanner' shortcut on your Desktop."
else
    say "Applications menu entry: $APPS/film-scanner.desktop"
    if ((DRY)); then
        note "would write $APPS/film-scanner.desktop"
    else
        mkdir -p "$APPS"
        cat > "$APPS/film-scanner.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Film Scanner
Comment=Scan film with the film-scanner
Exec="$DEST/.venv/bin/film-scanner" app
Icon=camera-photo
Terminal=false
Categories=Graphics;Photography;
EOF
    fi
fi

say "Done."
if is_wsl; then
    note "Start the scanner from the Windows Desktop shortcut."
else
    note "Open 'Film Scanner' from your applications menu, or run:"
    note "  \"$DEST/.venv/bin/film-scanner\" app"
fi
