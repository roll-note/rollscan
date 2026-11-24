# Installing the software

Rollscan is one app, installed and opened like any other. It needs
**[gphoto2](http://www.gphoto.org/)** to control the camera over USB: the Debian/Ubuntu
package installs it, and the Windows installer includes it.

Its window is drawn by the graphics card, so the computer needs a working graphics driver:
with **Vulkan** on Linux (Mesa for Intel and AMD, the NVIDIA driver; OpenGL stands in
when there is no Vulkan), **DirectX 11** on Windows, **Metal** on macOS. Without one, the
window can't open ([what to do](troubleshooting.md#the-window-doesnt-open)).

Flashing the Arduino also takes **[arduino-cli](https://arduino.github.io/arduino-cli/)**
or the **[Arduino IDE](https://www.arduino.cc/en/software)**.

| Platform | What you install | Status |
|---|---|---|
| [Debian, Ubuntu](#debian-and-ubuntu) | the `.deb` package | Run on Debian 13 and Ubuntu with the scanner |
| [Other Linux](#other-linux-appimage) | the AppImage | Run with the scanner |
| [macOS](#macos) | the `.dmg`, or the app [built on your Mac](#in-one-command) | **Untested**: never built or run |
| [Windows](#windows) | the `-setup.exe` installer | Run on Windows 11 with the scanner (X-T5, Arduino Uno); not tried on Windows 10 |

Get the files from the [download page](https://scan.roll-note.com/download/) or the
[releases page](https://forgejo.eliottbidault.fr/RollNote/rollscan/releases), or
[build them yourself](#building-it-yourself). On Linux, macOS and Windows, one command can
also [download and install it all](#in-one-command).

## In one command

On **Linux** (x86_64) and **macOS**, in a terminal:

```bash
curl -fsSL https://scan.roll-note.com/install.sh | sh
```

On Debian, Ubuntu and their derivatives, it installs the `.deb`, as
[below](#debian-and-ubuntu). On any other Linux it installs the AppImage as
`~/.local/bin/rollscan` with an entry in your applications menu, installs gphoto2 (with
pacman, dnf, zypper or xbps-install) and gives you the Arduino's serial port, as
[the AppImage steps](#other-linux-appimage) do by hand. It says each command it runs as
root before running it. The script is [`packaging/install.sh`](../packaging/install.sh):
read it first if you like.

On **macOS** there is no Mac build to download yet, so the command builds the app on your
Mac from the latest release's source, and puts it in Applications (`~/Applications` if you
can't write to `/Applications`). First it installs what that needs: Apple's command line
tools (it opens their installer, then asks you to run the command again),
[Homebrew](https://brew.sh/) if you don't have it, gphoto2 with Homebrew, and
[Rust](https://rustup.rs/) in `~/.cargo`. The first build takes several minutes and a few
GB in `~/Library/Caches/rollscan-build`, kept so updates rebuild only what changed: delete
that folder to free the space. Quit Rollscan before updating it.

> **Untested**: written, never run on a Mac (its steps run on Linux with stand-ins for
> the Mac's commands).

On **Windows**, in PowerShell:

```powershell
irm https://scan.roll-note.com/install.ps1 | iex
```

> **Untested**: written, never run on Windows.

It downloads the latest `-setup.exe` and runs it without its windows: installed for you
alone, no administrator rights, gphoto2 included. Quit Rollscan first if it is open. Then
set the camera up as [step 3 below](#windows) says. The script is
[`packaging/windows/install.ps1`](../packaging/windows/install.ps1).

---

## Debian and Ubuntu

```bash
sudo apt install ./"rollscan_0.1.0_amd64.deb"
```

This also installs gphoto2 and a rule giving you the Arduino's serial port at once: no
group to join, no logging out. Open **Rollscan** from your applications menu.

## Other Linux (AppImage)

1. Install gphoto2 with your package manager:

   ```bash
   sudo pacman -S gphoto2      # Arch
   sudo dnf install gphoto2    # Fedora
   ```

2. Allow yourself the Arduino's serial port: download
   [`60-rollscan.rules`](../packaging/60-rollscan.rules) and install it:

   ```bash
   sudo cp 60-rollscan.rules /etc/udev/rules.d/
   sudo udevadm control --reload-rules && sudo udevadm trigger
   ```

3. Make the AppImage runnable and open it:

   ```bash
   chmod +x "rollscan_0.1.0_x86_64.AppImage"
   ./"rollscan_0.1.0_x86_64.AppImage"
   ```

## macOS

> **Untested.** I develop on Linux and haven't been able to build or try the Mac app.
> These steps *should* work; please report back either way.

1. Install gphoto2 with [Homebrew](https://brew.sh/):

   ```bash
   brew install gphoto2
   ```

2. Open the `.dmg` and drag **Rollscan** to Applications. It isn't signed: the first
   time, right-click it → **Open**.

When looking for the camera, the app stops the macOS process that grabs cameras for
Photos and Image Capture; otherwise gphoto2 fails with *"Could not claim the USB
device"*. Also quit Photos, Image Capture and anything that opens when the camera
connects.

## Windows

> Run on Windows 11 with the scanner (X-T5, Arduino Uno, 35mm negatives): installing,
> camera setup, calibration, live view, Check framing, scans and negative conversion.
> Not tried on Windows 10, or with other cameras on Windows.

1. Download `rollscan_X.Y.Z_x64-setup.exe` and open it. It isn't signed: if Windows says
   *"Windows protected your PC"*, click **More info**, then **Run anyway**. It installs
   for you alone, no administrator rights, gphoto2 included.
2. Open **Rollscan** from the Start menu.
3. Plug in the scanner, and the camera in tethered USB mode. The first time, press
   **Set up the camera** and accept the administrator prompt (once per camera).

Setup gives the camera the **WinUSB** driver, using the tool behind
[Zadig](https://zadig.akeo.ie/), because gphoto2 can't use Windows' own camera driver.
Windows' apps (Photos, Explorer) and Fujifilm's (X Acquire, X Webcam) then no longer see
it. To give it back to them:

1. In **Device Manager**, find the camera under *Universal Serial Bus devices*.
2. Right-click it, choose **Uninstall device**, and tick *Attempt to remove the driver
   for this device*.
3. Unplug the camera and plug it back in. Rollscan offers to set it up again next time.

The Arduino shows up as a `COM` port the app finds by itself. A clone with a CH340 chip
needs that chip's driver if Windows doesn't install it.

Scans go to `Film scans` in your Pictures folder, unless you pick another folder.

---

## Updating

When a newer version is out, the app's top bar shows **Version X.Y.Z is out**, opening its
download page. The app asks Forgejo for the latest release each time it opens and sends
nothing else; offline, it stays quiet.

Install it the same way, or run the [same command](#in-one-command) again. Settings and
calibration are kept, in `~/.config/rollscan/` (`%APPDATA%\rollscan` on Windows).

## From the command line

The app is also a command, `rollscan`, that does everything the buttons do:

```bash
rollscan --help
rollscan calibrate --format 35mm
rollscan scan 35mm 36 --name roll42 --out ~/scans/roll42
```

Where it is:

- **`.deb`:** on your PATH.
- **AppImage:** the AppImage file itself, with the same arguments.
- **macOS:** `/Applications/Rollscan.app/Contents/MacOS/rollscan`. Find the Arduino's
  port with `ls /dev/cu.usbmodem*` and pass it with `--port`.
- **Windows:** `%LOCALAPPDATA%\Rollscan\rollscan.exe`, with the Arduino on a `COM` port
  (`--port COM3`).

Without `--port`, the first port that looks like an Arduino is used.

With the camera connected in tethered USB mode, this should list it:

```bash
gphoto2 --auto-detect
```

Then back to the build guide: [set up the camera](build-guide.md#8-set-up-the-camera).

---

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
- **macOS:** `cargo packager --release` makes `Rollscan.app` and the `.dmg`.

The Windows installer bundles gphoto2 and wdi-simple (the camera setup tool), so a script
builds it, on Windows, with Rust, Visual Studio 2022 Build Tools
(*Desktop development with C++*), Git and [MSYS2](https://www.msys2.org/) installed:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File packaging\windows\build.ps1
```

It writes `target\release\rollscan_X.Y.Z_x64-setup.exe`.
