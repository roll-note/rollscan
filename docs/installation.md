# Installing the software

Film Scanner is one app: you install it like any other, and open it from your
applications. It needs **[gphoto2](http://www.gphoto.org/)** next to it, which controls
the camera over USB; the Debian/Ubuntu package installs it for you.

To flash the Arduino you also need **[arduino-cli](https://arduino.github.io/arduino-cli/)**
or the **[Arduino IDE](https://www.arduino.cc/en/software)**.

| Platform | What you install | Status |
|---|---|---|
| [Debian, Ubuntu](#debian-and-ubuntu) | the `.deb` package | Installed and opened on Debian 13; not yet used with the scanner |
| [Other Linux](#other-linux-appimage) | the AppImage | Built; not yet used with the scanner |
| [macOS](#macos) | the `.dmg` | **Untested**: never built or run |
| [Windows](#windows-through-wsl2) | the `.deb`, inside WSL2 | **Untested**: never run |

Download the files from the project's
[releases page](https://forgejo.eliottbidault.fr/eliott/film-scanner/releases), or
[build them yourself](#building-it-yourself).

---

## Debian and Ubuntu

```bash
sudo apt install ./"Film Scanner_0.1.0_amd64.deb"
```

That installs the app, gphoto2, and a rule that lets you use the Arduino's serial port
straight away: no group to join, no logging out. Open **Film Scanner** from your
applications menu.

## Other Linux (AppImage)

1. Install gphoto2 with your package manager:

   ```bash
   sudo pacman -S gphoto2      # Arch
   sudo dnf install gphoto2    # Fedora
   ```

2. Give yourself access to the Arduino's serial port. Download
   [`60-film-scanner.rules`](../packaging/60-film-scanner.rules) and install it:

   ```bash
   sudo cp 60-film-scanner.rules /etc/udev/rules.d/
   sudo udevadm control --reload-rules && sudo udevadm trigger
   ```

3. Make the AppImage runnable and open it:

   ```bash
   chmod +x "Film Scanner_0.1.0_amd64.AppImage"
   ./"Film Scanner_0.1.0_amd64.AppImage"
   ```

## macOS

> ⚠️ **Untested.** I develop and use the scanner on Linux and haven't been able to build
> or try the Mac app. The steps below are what *should* work. If you try, please report
> back, whether it works or not.

1. Install gphoto2 with [Homebrew](https://brew.sh/):

   ```bash
   brew install gphoto2
   ```

2. Open the `.dmg` and drag **Film Scanner** to Applications. The app isn't signed, so
   the first time, right-click it → **Open**.

When it looks for the camera, the app stops the macOS background process that grabs
cameras for Photos and Image Capture (otherwise gphoto2 fails with *"Could not claim the
USB device"*). Also quit Photos, Image Capture and any other app that opens by itself
when the camera is connected.

## Windows (through WSL2)

> ⚠️ **Untested.** I haven't tried any of this on Windows. gphoto2, the camera-control
> tool the scanner relies on, doesn't run on Windows itself. So the scanner runs inside
> **WSL2**, a Linux system built into Windows, and **usbipd-win** passes the camera and
> the Arduino through to it. The app's page is shown in your Windows browser. If you
> try, please report back, whether it works or not.

Flash the Arduino from Windows first (see the
[build guide](build-guide.md#5-flash-the-arduino)): once a USB device is passed through
to WSL2, Windows no longer sees it.

Put these four files from the releases page in one folder: the `.deb` package,
`install-windows.bat`, `install-windows.ps1` and `launch-windows.ps1`. Then double-click
**`install-windows.bat`** and accept the administrator prompt. It installs WSL2 with
Ubuntu (then asks you to restart, open Ubuntu once to create your Linux user, and run it
again), installs usbipd-win, installs the package inside Ubuntu, and puts a
**Film Scanner** shortcut on your Desktop.

The shortcut shares the camera and the Arduino with WSL2 (Windows asks for administrator
rights the first time), starts the app and opens your browser. When you press **Quit**
in the app, the devices are given back to Windows.

Scans are saved in your Windows Pictures folder, under `Film scans`, unless you choose
another folder in the app.

<details>
<summary>The same steps by hand</summary>

In **PowerShell as administrator**:

```powershell
wsl --install -d Ubuntu      # restart when asked, then open Ubuntu once to create your user
winget install usbipd
```

Plug in the camera and the Arduino, list the USB devices and note the `BUSID` of each,
then share and attach them (replace `2-3` with each device's own `BUSID`):

```powershell
usbipd list
usbipd bind --busid 2-3
usbipd attach --wsl --busid 2-3 --auto-attach
```

`--auto-attach` reconnects the device whenever it's unplugged and plugged back in, which
is useful for the X-T5: it sometimes has to be unplugged to recover. Leave that
PowerShell window open while you scan.

In the **Ubuntu** terminal, from the folder the `.deb` is in:

```bash
sudo apt update
sudo apt install ./"Film Scanner_0.1.0_amd64.deb" usbutils
lsusb                        # should list the camera and the Arduino
gphoto2 --auto-detect        # should list the camera
ls /dev/ttyACM*              # the Arduino, usually /dev/ttyACM0
film-scanner --no-window     # then open http://localhost:8765/ in your Windows browser
```

If the Arduino doesn't appear as `/dev/ttyACM0`, your WSL kernel may lack the USB serial
driver. Running `wsl --update` in PowerShell to get a newer kernel is the first thing to
try.

</details>

---

## Updating

Install the newer package the same way. Your settings and calibration are kept: they
live in `~/.config/film-scanner/`, apart from the app.

## From the command line

The app is also a command, `film-scanner`. Everything the buttons do is there:

```bash
film-scanner --help
film-scanner calibrate --format 35mm
film-scanner scan 35mm 36 --name roll42 --out ~/scans/roll42
film-scanner --no-window     # no window: open http://127.0.0.1:8765/ in a browser
```

The `.deb` puts `film-scanner` on your PATH. With the AppImage, run the AppImage file
with the same arguments. On macOS it is
`/Applications/Film Scanner.app/Contents/MacOS/film-scanner`, and the Arduino's port has
another name: find it with `ls /dev/cu.usbmodem*` and pass it with `--port`.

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
git clone https://forgejo.eliottbidault.fr/eliott/film-scanner.git
cd film-scanner
cargo test                   # optional: runs the tests, no hardware needed
cargo run                    # the app, from the clone
cargo install tauri-cli --version "^2" --locked
cargo tauri build            # the packages, in target/release/bundle/
```

`cargo tauri build` makes the `.deb` and the AppImage on Linux, and the `.dmg` on a Mac.
