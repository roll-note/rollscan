# Install the app

Rollscan is one app, installed and opened like any other. Pick your system below.

| Platform | What you install | Status |
|---|---|---|
| [Debian, Ubuntu](#debian-and-ubuntu) | the `.deb` package | Run on Debian 13 and Ubuntu with the scanner |
| [Other Linux](#other-linux-appimage) | the AppImage | Run with the scanner |
| [macOS](#macos) | the `.dmg` (Apple Silicon), or the app [built on your Mac](installing-in-depth.md#in-one-command) | **Untested**: built for Apple Silicon with each release, never run |
| [Windows](#windows) | the `-setup.exe` installer | Run on Windows 11 with the scanner (X-T5, Arduino Uno); not tried on Windows 10 |

Get the files from the [download page](https://scan.roll-note.com/download/) or the
[releases page](https://forgejo.eliottbidault.fr/RollNote/rollscan/releases). One command
can also download and install everything:
[installing in one command](installing-in-depth.md#in-one-command).

The app talks to the camera through **[gphoto2](http://www.gphoto.org/)**, a free
program for controlling cameras over USB. The Debian/Ubuntu package and the Windows
installer bring it along; elsewhere, the steps below install it.

---

## Debian and Ubuntu

Download the `.deb` and install it:

```bash
sudo apt install ./"rollscan_0.1.0_amd64.deb"
```

This also installs gphoto2 and lets you use the Arduino at once. Open **Rollscan** from
your applications menu.

## Other Linux (AppImage)

1. Install gphoto2 with your package manager:

   ```bash
   sudo pacman -S gphoto2      # Arch
   sudo dnf install gphoto2    # Fedora
   ```

2. Allow yourself to use the Arduino (its *serial port*): download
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

2. Open the `.dmg` (Apple Silicon only: on an Intel Mac, use the
   [one command](installing-in-depth.md#in-one-command), which builds the app) and drag
   **Rollscan** to Applications. It isn't signed by Apple: the first time, macOS refuses
   to open it. Open **System Settings → Privacy & Security** and click **Open Anyway**
   next to Rollscan.

Quit Photos, Image Capture and anything that opens when the camera connects: they keep the
camera from the app ([why](installing-in-depth.md#macos-and-the-camera)).

## Windows

1. Download `rollscan_X.Y.Z_x64-setup.exe` and open it. It isn't signed: if Windows says
   *"Windows protected your PC"*, click **More info**, then **Run anyway**. It installs
   for you alone, no administrator rights, gphoto2 included.
2. Open **Rollscan** from the Start menu.
3. Plug in the scanner, and the camera in its tethered USB mode. The first time, press
   **Set up the camera** and accept the administrator prompt (once per camera).

After that, Windows' own apps no longer see the camera; [to give it back to
them](installing-in-depth.md#windows-and-the-camera).

---

## Updating

When a newer version is out, the app's top bar shows **Version X.Y.Z is out**, opening its
download page. Install it the same way: your settings and calibration are kept. More:
[updating](installing-in-depth.md#updating).

---

**Next: [scan a roll](using-the-app.md).**
