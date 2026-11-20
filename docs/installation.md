# Installing the software

Rollscan is one app: you install it like any other, and open it from your
applications. It needs **[gphoto2](http://www.gphoto.org/)** next to it, which controls
the camera over USB; the Debian/Ubuntu package installs it for you, and the Windows
installer brings its own.

To flash the Arduino you also need **[arduino-cli](https://arduino.github.io/arduino-cli/)**
or the **[Arduino IDE](https://www.arduino.cc/en/software)**.

| Platform | What you install | Status |
|---|---|---|
| [Debian, Ubuntu](#debian-and-ubuntu) | the `.deb` package | Installed and opened on Debian 13; not yet used with the scanner |
| [Other Linux](#other-linux-appimage) | the AppImage | Built; not yet used with the scanner |
| [macOS](#macos) | the `.dmg` | **Untested**: never built or run |
| [Windows](#windows) | the `-setup.exe` installer | Run on Windows 11 with the scanner (X-T5, Arduino Uno); not tried on Windows 10 |

Download the files from the [download page](https://scan.roll-note.com/download/) or the
project's [releases page](https://forgejo.eliottbidault.fr/RollNote/rollscan/releases), or
[build them yourself](#building-it-yourself).

---

## Debian and Ubuntu

```bash
sudo apt install ./"Rollscan_0.1.0_amd64.deb"
```

That installs the app, gphoto2, and a rule that lets you use the Arduino's serial port
straight away: no group to join, no logging out. Open **Rollscan** from your
applications menu.

## Other Linux (AppImage)

1. Install gphoto2 with your package manager:

   ```bash
   sudo pacman -S gphoto2      # Arch
   sudo dnf install gphoto2    # Fedora
   ```

2. Give yourself access to the Arduino's serial port. Download
   [`60-rollscan.rules`](../packaging/60-rollscan.rules) and install it:

   ```bash
   sudo cp 60-rollscan.rules /etc/udev/rules.d/
   sudo udevadm control --reload-rules && sudo udevadm trigger
   ```

3. Make the AppImage runnable and open it:

   ```bash
   chmod +x "Rollscan_0.1.0_amd64.AppImage"
   ./"Rollscan_0.1.0_amd64.AppImage"
   ```

## macOS

> ⚠️ **Untested.** I develop and use the scanner on Linux and haven't been able to build
> or try the Mac app. The steps below are what *should* work. If you try, please report
> back, whether it works or not.

1. Install gphoto2 with [Homebrew](https://brew.sh/):

   ```bash
   brew install gphoto2
   ```

2. Open the `.dmg` and drag **Rollscan** to Applications. The app isn't signed, so
   the first time, right-click it → **Open**.

When it looks for the camera, the app stops the macOS background process that grabs
cameras for Photos and Image Capture (otherwise gphoto2 fails with *"Could not claim the
USB device"*). Also quit Photos, Image Capture and any other app that opens by itself
when the camera is connected.

## Windows

> Run on Windows 11 with the scanner (X-T5, Arduino Uno, 35mm negatives): installing,
> setting the camera up, calibration, live view, Check framing, scans and negative
> conversion. Not tried on Windows 10, or with other cameras on Windows.

1. Download `Rollscan_X.Y.Z_x64-setup.exe` and open it. The installer isn't signed, so
   Windows may say *"Windows protected your PC"*: click **More info**, then
   **Run anyway**. It installs Rollscan for you alone, without administrator rights,
   with everything it needs: gphoto2 comes with it.
2. Open **Rollscan** from the Start menu.
3. Plug in the scanner and the camera, in its tethered USB mode. The first time, the app
   says the camera needs setting up: press **Set up the camera** and accept Windows'
   administrator prompt. That's once per camera.

Setting the camera up switches it to the **WinUSB** driver, with the tool behind
[Zadig](https://zadig.akeo.ie/). Windows gives cameras a driver of its own, which
gphoto2 can't use. While the camera is on WinUSB, Windows' own apps (Photos, Explorer)
and Fujifilm's (X Acquire, X Webcam) don't see it. To give it back to them, open the
**Device Manager**, find the camera under *Universal Serial Bus devices*, right-click it,
choose **Uninstall device**, tick *Attempt to remove the driver for this device*, then
unplug the camera and plug it back in. Rollscan offers to set it up again the next time.

The Arduino needs nothing: it shows up as a `COM` port and the app finds it. A clone
with a CH340 chip needs that chip's driver, if Windows doesn't find it by itself.

Scans are saved in your Pictures folder, under `Film scans`, unless you choose another
folder in the app.

---

## Updating

When a newer version is out, the app says so in its top bar: **Version X.Y.Z is out**
opens its download page in your browser. To know, the app asks Forgejo for the latest
release once each time it opens; nothing else is sent, and without a network it just
says nothing.

Install the newer package the same way. Your settings and calibration are kept: they
live in `~/.config/rollscan/` (`%APPDATA%\rollscan` on Windows), apart from the app.

## From the command line

The app is also a command, `rollscan`. Everything the buttons do is there:

```bash
rollscan --help
rollscan calibrate --format 35mm
rollscan scan 35mm 36 --name roll42 --out ~/scans/roll42
rollscan --no-window     # no window: open http://127.0.0.1:8765/ in a browser
```

The `.deb` puts `rollscan` on your PATH. With the AppImage, run the AppImage file
with the same arguments. On macOS it is
`/Applications/Rollscan.app/Contents/MacOS/rollscan`, and the Arduino's port has
another name: find it with `ls /dev/cu.usbmodem*` and pass it with `--port`. On
Windows it is `%LOCALAPPDATA%\Rollscan\rollscan.exe`, and the Arduino's port is a
`COM` port (`--port COM3`). Without `--port`, the first port that looks like an
Arduino is used.

With the camera connected and in its tethered USB mode, this should list it:

```bash
gphoto2 --auto-detect
```

Then go back to the build guide: [set up the camera](build-guide.md#8-set-up-the-camera).

---

## Building it yourself

You need [Rust](https://rustup.rs/) and, on Linux, the libraries of the system's web
view:

```bash
sudo pacman -S webkit2gtk-4.1                             # Arch
sudo apt install libwebkit2gtk-4.1-dev build-essential    # Debian / Ubuntu
```

Then, from a clone of this repository:

```bash
git clone https://forgejo.eliottbidault.fr/RollNote/rollscan.git
cd rollscan
cargo test                   # optional: runs the tests, no hardware needed
cargo run                    # the app, from the clone
cargo install tauri-cli --version "^2" --locked
cargo tauri build            # the packages, in target/release/bundle/
```

`cargo tauri build` makes the `.deb` and the AppImage on Linux, and the `.dmg` on a Mac.

The Windows installer needs gphoto2 and wdi-simple (the tool that sets cameras up) in
it, so it is made by a script, on Windows, with Rust, Visual Studio 2022 Build Tools
(*Desktop development with C++*), Git and [MSYS2](https://www.msys2.org/) installed:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File packaging\windows\build.ps1
```

It writes `target\release\bundle\nsis\Rollscan_X.Y.Z_x64-setup.exe`.
