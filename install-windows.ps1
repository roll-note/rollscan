# Film Scanner installer for Windows. Run through install-windows.bat (as administrator).
#
# UNTESTED: the scanner is developed on Linux and has never been run on Windows.
# gphoto2 (the camera tool) doesn't exist for Windows, so the scanner runs inside WSL2
# (Linux built into Windows), and usbipd-win hands the camera and the Arduino over to it.
# If you try it, please report back, whether it works or not.

$ErrorActionPreference = "Stop"
$Distro = "Ubuntu"
$AppDir = Join-Path $env:LOCALAPPDATA "film-scanner"

function Say($text) { Write-Host ""; Write-Host "==> $text" -ForegroundColor Cyan }
function Note($text) { Write-Host "    $text" }
function Finish { Write-Host ""; Read-Host "Press Enter to close this window" | Out-Null; exit }

function Main {
Say "Film Scanner installer for Windows (untested)"

# ----------------------------------------------------------------- WSL2 + Ubuntu
Say "WSL2 with $Distro"
$distros = @(wsl.exe -l -q) -replace "`0", "" | ForEach-Object { $_.Trim() } | Where-Object { $_ }
if (-not ($distros -contains $Distro)) {
    Note "Installing WSL2 and $Distro. This can take a while."
    wsl.exe --install -d $Distro
    Note "When it's done: restart Windows, open '$Distro' from the Start menu once to create"
    Note "your Linux user name and password, then double-click install-windows.bat again."
    Finish
}
Note "already installed"

# ----------------------------------------------------------------- usbipd-win
Say "usbipd-win (hands USB devices over to WSL2)"
if (Get-Command usbipd -ErrorAction SilentlyContinue) {
    Note "already installed"
} else {
    winget install --exact --id dorssel.usbipd-win --accept-source-agreements --accept-package-agreements
    $env:Path = [Environment]::GetEnvironmentVariable("Path", "Machine") + ";" + [Environment]::GetEnvironmentVariable("Path", "User")
}

# ----------------------------------------------------------------- the scanner, inside Ubuntu
Say "The scanner software, inside $Distro"
$deb = Get-ChildItem -Path $PSScriptRoot -Filter "*.deb" | Sort-Object LastWriteTime -Descending | Select-Object -First 1
if (-not $deb) {
    Note "The Film Scanner package (a file ending in .deb) isn't in this folder."
    Note "Download it from the releases page, put it next to this installer, and run it again."
    Finish
}
Note "Installing $($deb.Name). Linux asks for the password of your $Distro user (for sudo)."
# -e: no shell in between (a shell would eat the backslashes); wslpath accepts C:/... too
$src = "$(wsl.exe -d $Distro -e wslpath -u ($deb.FullName -replace '\\', '/'))".Trim()
if (-not $src) { Note "Couldn't find this folder from inside $Distro."; Finish }
# Copied into Linux first, where apt's own user can read it.
# The package brings gphoto2 with it, and the rule that gives access to the camera and the Arduino.
wsl.exe -d $Distro -- bash -lc "cp '$src' /tmp/film-scanner.deb && sudo apt-get update && sudo apt-get install -y /tmp/film-scanner.deb"
if ($LASTEXITCODE -ne 0) { Note "The Linux part of the installation failed (see above)."; Finish }

# ----------------------------------------------------------------- Desktop shortcut
Say "Desktop shortcut"
New-Item -ItemType Directory -Force -Path $AppDir | Out-Null
Copy-Item -Force (Join-Path $PSScriptRoot "launch-windows.ps1") $AppDir
$shell = New-Object -ComObject WScript.Shell
$link = $shell.CreateShortcut((Join-Path ([Environment]::GetFolderPath("Desktop")) "Film Scanner.lnk"))
$link.TargetPath = "powershell.exe"
$link.Arguments = "-NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File `"$AppDir\launch-windows.ps1`""
$link.WorkingDirectory = $AppDir
$link.Description = "Start the Film Scanner app"
$link.Save()
Note "created 'Film Scanner' on your Desktop"

Say "Done."
Note "Plug in the camera and the scanner, then double-click 'Film Scanner' on your Desktop."
Note "The first time, Windows asks for administrator rights to share them with WSL2."
Finish
}

try { Main }
catch {
    Write-Host ""
    Write-Host "The installation stopped: $($_.Exception.Message)" -ForegroundColor Red
    Finish
}
