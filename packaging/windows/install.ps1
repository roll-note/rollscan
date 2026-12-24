# Installs Rollscan on Windows, or updates it to the latest release. In PowerShell:
#
#   irm https://scan.roll-note.com/install.ps1 | iex
#
# Downloads the newest rollscan_X.Y.Z_x64-setup.exe from Forgejo and runs it silently. It
# installs for you alone, gphoto2 included, with no administrator prompt. Setting the
# camera up (once per camera, with an administrator prompt) stays in the app.
#
# Everything sits in one script block: a download cut short runs nothing, and an error
# ends the block, not the PowerShell window it was pasted into.
& {
    $ErrorActionPreference = 'Stop'
    # Windows PowerShell 5.1's progress bar slows downloads down many times over.
    $ProgressPreference = 'SilentlyContinue'
    # Windows PowerShell 5.1 on an older Windows 10 may not offer TLS 1.2 by itself.
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

    $api = 'https://forgejo.eliottbidault.fr/api/v1/repos/RollNote/rollscan'
    $docs = 'https://scan.roll-note.com/docs/installation/#windows'

    Write-Host 'Note: this command is untested on Windows. Please report how it goes.'

    if (-not [Environment]::Is64BitOperatingSystem) {
        Write-Host "Rollscan: only 64-bit Windows has an installer. See $docs" -ForegroundColor Red
        return
    }
    # The installer can't replace the app while it runs, and closing it could stop a scan.
    if (Get-Process -Name rollscan -ErrorAction SilentlyContinue) {
        Write-Host 'Rollscan: Rollscan is open. Quit it, then run this again.' -ForegroundColor Red
        return
    }

    # The newest release that has an installer: releases come newest first, without
    # pre-releases (the download page offers the same). Many have no files at all: look
    # further back, page by page, until an empty page.
    $asset = $null
    for ($page = 1; -not $asset; $page++) {
        $releases = Invoke-RestMethod -UseBasicParsing -Uri "$api/releases?limit=20&page=$page&pre-release=false"
        if (-not $releases) { break }
        foreach ($release in $releases) {
            $asset = $release.assets | Where-Object { $_.name -like '*_x64-setup.exe' } | Select-Object -First 1
            if ($asset) {
                $sums = $release.assets | Where-Object { $_.name -eq 'SHA256SUMS' } | Select-Object -First 1
                break
            }
        }
    }
    if (-not $asset) {
        Write-Host "Rollscan: no release has a Windows installer to download. See $docs" -ForegroundColor Red
        return
    }

    $setup = Join-Path ([IO.Path]::GetTempPath()) $asset.name
    Write-Host "Downloading $($asset.name)"
    Invoke-WebRequest -UseBasicParsing -Uri $asset.browser_download_url -OutFile $setup
    try {
        # Releases before 1.0.0 have no SHA256SUMS: those are only noted.
        if ($sums) {
            $text = (Invoke-WebRequest -UseBasicParsing -Uri $sums.browser_download_url).Content
            if ($text -is [byte[]]) { $text = [Text.Encoding]::UTF8.GetString($text) }
            # One line per file: "<sha256>  <name>"
            $want = $text -split "`n" | ForEach-Object {
                if ($_ -match '^([0-9a-fA-F]{64}) [ *](.+?)\s*$' -and $Matches[2] -eq $asset.name) { $Matches[1] }
            } | Select-Object -First 1
            if (-not $want) {
                Write-Host "Rollscan: SHA256SUMS does not list $($asset.name). See $docs" -ForegroundColor Red
                return
            }
            if ((Get-FileHash -Algorithm SHA256 -LiteralPath $setup).Hash -ne $want) {
                Write-Host "Rollscan: $($asset.name) is not the file the release published (its SHA256 differs). Nothing was installed: run the command again, and report it if it keeps happening." -ForegroundColor Red
                return
            }
            Write-Host "  Checked against the release's SHA256SUMS."
        } else {
            Write-Host "  This release has no SHA256SUMS: the download is not checked."
        }
        Write-Host 'Installing it'
        $run = Start-Process -FilePath $setup -ArgumentList '/S' -Wait -PassThru
        if ($run.ExitCode -ne 0) {
            Write-Host "Rollscan: the installer stopped with code $($run.ExitCode). Try running $($asset.name) yourself: $docs" -ForegroundColor Red
            return
        }
    } finally {
        Remove-Item -LiteralPath $setup -Force -ErrorAction SilentlyContinue
    }

    Write-Host ''
    Write-Host 'Rollscan is installed: open it from the Start menu.' -ForegroundColor Green
    Write-Host 'The first time, plug in the scanner and the camera, and press "Set up the camera".'
}
