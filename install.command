#!/usr/bin/env bash
# Film Scanner installer for macOS. Double-click it in Finder.
#
# UNTESTED: the scanner is developed on Linux; these steps are what should work on a Mac.
# If you try it, please report back, whether it works or not.
#
# Installs Homebrew's gphoto2 and uv if missing, copies the scanner to
# ~/Library/Application Support/film-scanner (running it again updates it), and puts a
# "Film Scanner" launcher on your Desktop.
set -euo pipefail

SRC="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
DEST="$HOME/Library/Application Support/film-scanner"
LAUNCHER="$HOME/Desktop/Film Scanner.command"
LOG="$HOME/Library/Logs/film-scanner.log"

say() { printf '\n==> %s\n' "$*"; }
note() { printf '    %s\n' "$*"; }
finish() { printf '\nPress Return to close this window.'; read -r _; }
trap finish EXIT

say "Film Scanner installer for macOS (untested)"

# ----------------------------------------------------------------- Homebrew
BREW="$(command -v brew || true)"
for candidate in /opt/homebrew/bin/brew /usr/local/bin/brew; do
    [[ -z "$BREW" && -x "$candidate" ]] && BREW="$candidate"
done
if [[ -z "$BREW" ]]; then
    say "Homebrew is needed to install gphoto2 (the camera tool)"
    note "Homebrew is the usual way to install command-line tools on a Mac: https://brew.sh"
    printf '    Install Homebrew now with its official installer? It asks for your password. [y/N] '
    read -r answer
    [[ "$answer" =~ ^[Yy] ]] || { note "Install Homebrew, then double-click this installer again."; exit 1; }
    /bin/bash -c "$(curl -fsSL https://raw.githubusercontent.com/Homebrew/install/HEAD/install.sh)"
    for candidate in /opt/homebrew/bin/brew /usr/local/bin/brew; do
        [[ -x "$candidate" ]] && BREW="$candidate"
    done
fi
eval "$("$BREW" shellenv)"

# ----------------------------------------------------------------- gphoto2 and uv
for pkg in gphoto2 uv; do
    say "$pkg"
    if "$BREW" list "$pkg" >/dev/null 2>&1; then
        note "already installed"
    else
        "$BREW" install "$pkg"
    fi
done

# ----------------------------------------------------------------- the scanner
say "The scanner software, in $DEST"
mkdir -p "$DEST"
find "$DEST" -mindepth 1 -maxdepth 1 ! -name .venv -exec rm -rf {} +
(cd "$SRC" && tar --exclude=.git --exclude=.venv --exclude=.superpowers \
    --exclude=__pycache__ --exclude=.pytest_cache -cf - .) | (cd "$DEST" && tar -xf -)
note "Installing its Python packages (first time: a minute or two)."
uv sync --no-dev --project "$DEST"

# ----------------------------------------------------------------- Desktop launcher
say "Desktop launcher: $LAUNCHER"
cat > "$LAUNCHER" <<EOF
#!/bin/bash
# Starts the Film Scanner app and opens it in your browser. You can close this window.
# macOS grabs cameras for Photos / Image Capture; stop that so gphoto2 can use the camera.
# Homebrew's tools (gphoto2) aren't always on the PATH of a double-clicked script.
export PATH="/opt/homebrew/bin:/usr/local/bin:\$PATH"
killall PTPCamera ptpcamerad 2>/dev/null || true
mkdir -p "\$(dirname "$LOG")"
nohup "$DEST/.venv/bin/film-scanner" app >> "$LOG" 2>&1 &
disown
echo "Film Scanner is starting in your browser. You can close this window."
EOF
chmod +x "$LAUNCHER"

say "Done."
note "Double-click 'Film Scanner' on your Desktop to start it."
note "If something goes wrong, the log is in $LOG"
