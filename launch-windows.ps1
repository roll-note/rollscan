# Starts the Film Scanner app inside WSL2 and opens it in the browser (UNTESTED).
# Started by the "Film Scanner" Desktop shortcut that install-windows.ps1 creates.
#
# 1. If the app is already running, just open it again.
# 2. Start the app in WSL2 (usbipd can only attach to a running WSL2).
# 3. Share the Arduino and the camera with WSL2 (usbipd), by USB vendor ID, and ask the
#    app to look for them again; open the browser.
# 4. When the app stops (Quit), give the USB devices back to Windows.

$Distro = "Ubuntu"
$Url = "http://localhost:8765/"
# Arduino (2341, 2a03), CH340 clones (1a86), then camera makers: Fujifilm (04cb, the only one
# tested), Canon, Nikon, Sony, Panasonic, OM System/Olympus, Ricoh/Pentax, Leica.
$Vids = @("2341", "2a03", "1a86", "04cb", "04a9", "04b0", "054c", "04da", "07b4", "25fb", "1a98")

function Test-App {
    try { (Invoke-RestMethod -Uri "${Url}api/ping" -TimeoutSec 1).app -eq "film-scanner" } catch { $false }
}

if (Test-App) { Start-Process $Url; exit }

# ----------------------------------------------------------------- start the app
# Start it first: "usbipd attach --wsl" needs WSL2 to be running already.
# --no-window: the app only serves its page; it is shown in the Windows browser.
$app = Start-Process wsl.exe -WindowStyle Hidden -PassThru -ArgumentList "-d", $Distro, "--",
    "film-scanner", "--no-window"
for ($i = 0; $i -lt 120 -and -not (Test-App); $i++) { Start-Sleep -Milliseconds 500 }

# ----------------------------------------------------------------- share USB devices
$devices = @()
foreach ($line in (usbipd list)) {
    if ($line -match '^\s*(\d+-\d+)\s+([0-9a-fA-F]{4}):[0-9a-fA-F]{4}\s+(.+?)\s{2,}(\S.*)$' -and
        $Vids -contains $Matches[2].ToLower()) {
        $devices += [pscustomobject]@{ BusId = $Matches[1]; Name = $Matches[3]; State = $Matches[4] }
    }
}
$toBind = $devices | Where-Object { $_.State -match "Not shared" }
if ($toBind) {
    # sharing a device with WSL2 needs administrator rights, once per device
    $cmd = ($toBind | ForEach-Object { "usbipd bind --busid $($_.BusId)" }) -join "; "
    Start-Process powershell -Verb RunAs -Wait -WindowStyle Hidden -ArgumentList "-NoProfile", "-Command", $cmd
}
$attachers = @()
foreach ($d in $devices) {
    $attachers += Start-Process usbipd -ArgumentList "attach", "--wsl", "--busid", $d.BusId, "--auto-attach" `
        -WindowStyle Hidden -PassThru
}

# let the devices appear in WSL2, then ask the app to look for them again
Start-Sleep -Seconds 4
try { Invoke-RestMethod -Method Post -Uri "${Url}api/refresh" -TimeoutSec 15 | Out-Null } catch { }
if (Test-App) { Start-Process $Url }

# ----------------------------------------------------------------- after Quit
$app.WaitForExit()
$attachers | ForEach-Object { if (-not $_.HasExited) { Stop-Process -Id $_.Id -Force } }
foreach ($d in $devices) { usbipd detach --busid $d.BusId 2>$null }
