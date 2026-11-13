# Installing the software

The scanner software needs three things on your computer:

- **[uv](https://docs.astral.sh/uv/)**, which installs Python and the scanner's
  dependencies for you;
- **[gphoto2](http://www.gphoto.org/)**, which controls the camera over USB;
- **git**, to download this repository (or download it as a zip).

To flash the Arduino you also need **[arduino-cli](https://arduino.github.io/arduino-cli/)**
or the **[Arduino IDE](https://www.arduino.cc/en/software)**.

| Platform | Status |
|---|---|
| [Linux](#linux) | **Tested on Arch Linux** (Fujifilm X-T5); other distributions untested but expected to work |
| [macOS](#macos) | Untested |
| [Windows](#windows-through-wsl2) | Untested; goes through WSL2 |

---

## With the installer (recommended)

Download this project as a zip (on Forgejo: the **⋯ / Download ZIP** button), unzip it,
then:

### Linux (tested on Arch Linux)

```bash
cd film-scanner      # the unzipped folder
./install.sh         # or ./install.sh --dry-run to see what it would do first
```

It installs gphoto2 (through pacman, apt or dnf) and uv if they're missing, copies the
scanner to `~/.local/share/film-scanner`, gives you access to the Arduino's serial port,
and adds **Film Scanner** to your applications menu. Every step that needs your password
says so first. If it added you to the serial-port group, log out and back in once.

### macOS (untested)

> ⚠️ **Untested.** I haven't been able to try the installer on a Mac.

Double-click **`install.command`**. If macOS refuses to open it ("unidentified
developer"), right-click it → **Open**. It installs Homebrew if you agree, then gphoto2
and uv, copies the scanner to `~/Library/Application Support/film-scanner`, and puts a
**Film Scanner** launcher on your Desktop. Starting the launcher opens a Terminal window
for a moment: the app keeps running after you close it.

### Windows (untested)

> ⚠️ **Untested.** I haven't been able to try any of this on Windows.

Double-click **`install-windows.bat`** and accept the administrator prompt. It installs
WSL2 with Ubuntu (then asks you to restart, open Ubuntu once to create your Linux user,
and run it again), installs usbipd-win, installs the scanner inside Ubuntu, and puts a
**Film Scanner** shortcut on your Desktop.

The shortcut shares the camera and the Arduino with WSL2 (Windows asks for administrator
rights the first time), starts the app and opens your browser. When you press **Quit**
in the app, the devices are given back to Windows.

### Updating

Download the newer zip and run the installer again. Your settings and calibration are
kept.

---

## By hand

If an installer doesn't work on your system, these are the steps it automates.

## Linux

```bash
# Arch
sudo pacman -S gphoto2 git arduino-cli
# Debian / Ubuntu (arduino-cli: see https://arduino.github.io/arduino-cli/latest/installation/)
sudo apt install gphoto2 git
# Fedora
sudo dnf install gphoto2 git

# uv (any distribution)
curl -LsSf https://astral.sh/uv/install.sh | sh
```

Give your user access to the Arduino's serial port, then log out and back in:

```bash
sudo usermod -aG uucp $USER       # Arch
sudo usermod -aG dialout $USER    # Debian / Ubuntu / Fedora
```

Then [download and check the software](#download-and-check).

---

## macOS

> ⚠️ **Untested.** I develop and use the scanner on Linux and haven't tried it on
> macOS. The steps below are what *should* work, based on how these tools are normally
> installed there. I can't promise that they do. If you try, please report back, whether
> it works or not.

1. Install [Homebrew](https://brew.sh/) if you don't have it, then:

   ```bash
   brew install gphoto2 uv git arduino-cli
   ```

2. **Stop macOS from grabbing the camera.** When a camera is plugged in, macOS starts a
   background process that takes control of it, and gphoto2 then fails with an error
   like *"Could not claim the USB device"*. Stop it before using the scanner (it comes
   back the next time a camera is connected):

   ```bash
   killall PTPCamera ptpcamerad 2>/dev/null
   ```

   Also quit Photos, Image Capture and any other app that opens automatically when the
   camera is connected.

3. **The Arduino's port has a different name** on macOS. Find it with:

   ```bash
   ls /dev/cu.usbmodem*
   ```

   and pass it to every command, before the command name:

   ```bash
   uv run film-scanner --port /dev/cu.usbmodem14101 calibrate
   ```

Then [download and check the software](#download-and-check).

---

## Windows (through WSL2)

> ⚠️ **Untested.** I haven't tried any of this on Windows, and I can't assume that it
> works. gphoto2, the camera-control tool the scanner relies on, doesn't run on Windows
> itself. The route below runs the scanner inside **WSL2**, a Linux system built into
> Windows, and passes the camera and the Arduino through to it with **usbipd-win**.
> It's the most likely way to make it work, but it has more moving parts than on Linux
> or macOS. If you try, please report back, whether it works or not.

### 1. Flash the Arduino from Windows first

Install the [Arduino IDE](https://www.arduino.cc/en/software), open
`firmware/film_scanner/film_scanner.ino`, install the **Stepper** and **Servo** libraries
from the Library Manager, and upload it to the Uno (see the
[build guide](build-guide.md#5-flash-the-arduino)). Do this before step 4: once a USB
device is passed through to WSL2, Windows no longer sees it.

### 2. Install WSL2 with Ubuntu

In **PowerShell as administrator**:

```powershell
wsl --install -d Ubuntu
```

Restart when asked, then open **Ubuntu** from the Start menu and create your Linux user.

### 3. Install usbipd-win

In **PowerShell as administrator**:

```powershell
winget install usbipd
```

### 4. Pass the camera and the Arduino through to WSL2

Plug both in, then in **PowerShell as administrator**, list the USB devices and note the
`BUSID` of the camera and of the Arduino:

```powershell
usbipd list
```

Share each one (once per device), then attach it to WSL2:

```powershell
usbipd bind --busid 2-3
usbipd attach --wsl --busid 2-3 --auto-attach
```

Replace `2-3` with each device's own `BUSID`. `--auto-attach` reconnects the device
whenever it's unplugged and plugged back in, which is useful for the X-T5: it sometimes
has to be unplugged to recover. Leave that PowerShell window open while you scan.

### 5. Install the scanner's tools inside Ubuntu

In the **Ubuntu** terminal:

```bash
sudo apt update
sudo apt install gphoto2 git usbutils
curl -LsSf https://astral.sh/uv/install.sh | sh
sudo usermod -aG dialout $USER
```

Close the Ubuntu terminal and open it again so the group change applies. Check that both
devices are visible:

```bash
lsusb                        # should list the camera and the Arduino
gphoto2 --auto-detect        # should list the camera
ls /dev/ttyACM*              # the Arduino, usually /dev/ttyACM0
```

If the Arduino doesn't appear as `/dev/ttyACM0`, your WSL kernel may lack the USB serial
driver. Running `wsl --update` in PowerShell to get a newer kernel is the first thing to
try.

Then continue below, **inside the Ubuntu terminal**. Scans are saved in the Linux file
system; from Windows they are under `\\wsl$\Ubuntu\home\<your user>\`.

---

## Download and check

```bash
git clone https://forgejo.eliottbidault.fr/eliott/film-scanner.git
cd film-scanner
uv sync                        # downloads Python and the dependencies
uv run film-scanner --help     # should print the list of commands
uv run pytest                  # optional: runs the tests, no hardware needed
```

With the camera connected and in its tethered USB mode:

```bash
gphoto2 --auto-detect
```

Then go back to the build guide: [set up the camera](build-guide.md#8-set-up-the-camera).
