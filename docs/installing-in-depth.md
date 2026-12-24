# Installing, in depth

What [install the app](installation.md) leaves out: the one command that installs
everything, what the app does to reach the camera on macOS and Windows, updating, and
building the app yourself.

## In one command

On **Linux** (x86_64) and **macOS**, in a terminal:

```bash
curl -fsSL https://scan.roll-note.com/install.sh | sh
```

On Debian, Ubuntu and their derivatives, it installs the `.deb`, as
[the guide does](installation.md#debian-and-ubuntu). On any other Linux it installs the
AppImage as `~/.local/bin/rollscan` with an entry in your applications menu, installs
gphoto2 (with pacman, dnf, zypper or xbps-install) and gives you the Arduino's serial
port, as [the AppImage steps](installation.md#other-linux-appimage) do by hand. It says
each command it runs as root before running it. It checks what it downloads against the
release's `SHA256SUMS` (releases before 1.0.0 have none) and stops on a mismatch, as the
Windows command does. The script is
[`packaging/install.sh`](../packaging/install.sh): read it first if you like.

It installs the newest stable release. To try the next version before it is ready, add
`--pre`: the newest release then counts even when it is a pre-release (`1.0.0-rc.1`).

```bash
curl -fsSL https://scan.roll-note.com/install.sh | sh -s -- --pre
```

On **macOS** it installs [Homebrew](https://brew.sh/) if you don't have it, and gphoto2
with Homebrew. On a Mac with Apple Silicon it then copies the app from the latest
release's `.dmg` to Applications (`~/Applications` if you can't write to `/Applications`).
There is no build for Intel Macs, so on one it builds the app from the latest release's
source and puts it in the same place. That needs Apple's command line tools (it opens
their installer, then asks you to run the command again) and
[Rust](https://rustup.rs/), which it installs in `~/.cargo`. The first build takes several
minutes and a few GB in `~/Library/Caches/rollscan-build`, kept so updates rebuild only
what changed: delete that folder to free the space. Quit Rollscan before updating it.

> **Untested**: written, never run on a Mac (its steps run on Linux with stand-ins for
> the Mac's commands).

On **Windows**, in PowerShell:

```powershell
irm https://scan.roll-note.com/install.ps1 | iex
```

> **Untested**: written, never run on Windows.

It downloads the latest `-setup.exe` and runs it without its windows: installed for you
alone, no administrator rights, gphoto2 included. Quit Rollscan first if it is open. Then
set the camera up as [step 3 of the Windows steps](installation.md#windows) says. The
script is [`packaging/windows/install.ps1`](../packaging/windows/install.ps1).

## macOS and the camera

When looking for the camera, the app stops the macOS process that grabs cameras for
Photos and Image Capture; otherwise gphoto2 fails with *"Could not claim the USB
device"*. Photos, Image Capture and anything that opens when the camera connects can still
take it: quit them.

## Windows and the camera

> Run on Windows 11 with the scanner (X-T5, Arduino Uno, 35mm negatives): installing,
> camera setup, calibration, live view, Check framing, scans and negative conversion.
> Not tried on Windows 10, or with other cameras on Windows.

**Set up the camera** gives the camera the **WinUSB** driver, using the tool behind
[Zadig](https://zadig.akeo.ie/), because gphoto2 can't use Windows' own camera driver.
Windows' apps (Photos, Explorer) and Fujifilm's (X Acquire, X Webcam) then no longer see
it. To give it back to them:

1. In **Device Manager**, find the camera under *Universal Serial Bus devices*.
2. Right-click it, choose **Uninstall device**, and tick *Attempt to remove the driver
   for this device*.
3. Unplug the camera and plug it back in. Rollscan offers to set it up again next time.

The app finds the Arduino by itself. A clone with a CH340 chip needs that chip's driver if
Windows doesn't install it.

Scans go to `Film scans` in your Pictures folder, unless you pick another folder.

## Updating

The app asks Forgejo for the latest release each time it opens, and sends nothing else;
offline, it stays quiet. When a newer version is out, its top bar shows **Version X.Y.Z is
out**, opening that version's download page.

Install it the same way you installed the app, or run the [same command](#in-one-command)
again. Settings and calibration are kept, in `~/.config/rollscan/`
(`%APPDATA%\rollscan` on Windows).

## Building it yourself

You need [Rust](https://rustup.rs/) and, on Linux, the libraries GPUI (what draws the
window) builds against:

```bash
sudo pacman -S base-devel libxkbcommon-x11 fontconfig freetype2 libxcb    # Arch
sudo apt install build-essential pkg-config libxkbcommon-x11-dev \
    libfontconfig-dev libfreetype-dev libxcb1-dev                        # Debian / Ubuntu
sudo dnf install gcc pkgconf-pkg-config libxkbcommon-x11-devel \
    fontconfig-devel freetype-devel libxcb-devel                         # Fedora
```

Then:

```bash
git clone https://forgejo.eliottbidault.fr/RollNote/rollscan.git
cd rollscan
cargo test                   # optional: runs the tests, no hardware needed
cargo run                    # the app, from the clone
cargo run --features simulated -- --simulated    # the app against a simulated scanner
cargo install cargo-packager --locked
```

The packages are made by [cargo-packager](https://docs.crabnebula.dev/packager/), from
`[package.metadata.packager]` in `Cargo.toml`, into `target/release/`:

- **Linux:** `packaging/linux/build.sh` makes the `.deb` and the AppImage. It runs
  `cargo packager --release` and adds to the `.deb` the script that makes the serial port
  rule count at once, which cargo-packager can't add itself. Packages built on a newer
  system than Debian 13 need that system's glibc: the released ones are built on Debian 13.
  `packaging/linux/release.sh` builds them that way on your computer, in a container (it
  needs only Docker).
- **macOS:** `packaging/macos/build.sh` makes `Rollscan.app`, signs it "ad hoc" (with no
  Apple certificate), and puts it in the `.dmg`.

The Windows installer bundles gphoto2 and wdi-simple (the camera setup tool), so a script
builds it, on Windows, with Rust, Visual Studio 2022 Build Tools
(*Desktop development with C++*), Git and [MSYS2](https://www.msys2.org/) installed:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File packaging\windows\build.ps1
```

It writes `target\release\rollscan_X.Y.Z_x64-setup.exe`.

### The released packages

The packages of every release are built on GitHub, by
[`.github/workflows/release.yml`](../.github/workflows/release.yml), on the
[GitHub mirror](https://github.com/roll-note/rollscan) of the repository: from the
release's tag, with the scripts above, on GitHub's Debian 13, Windows and Apple Silicon
machines. Next to them, `SHA256SUMS` lists their checksums. GitHub also records where each
file was built and from which commit: with [GitHub's command](https://cli.github.com/),
check a file you downloaded with

```bash
gh attestation verify rollscan_X.Y.Z_amd64.deb --repo roll-note/rollscan
```
