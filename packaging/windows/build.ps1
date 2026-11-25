# Builds the Windows installer, target\release\rollscan_X.Y.Z_x64-setup.exe.
#
#   powershell -NoProfile -ExecutionPolicy Bypass -File packaging\windows\build.ps1
#
# Runs on Windows 10 or 11 (x64) with Rust (rustup, MSVC toolchain), Visual Studio 2022
# Build Tools with "Desktop development with C++", Git, and MSYS2 in C:\msys64 (or in
# $env:MSYS2_ROOT). It installs the rest itself: packages inside MSYS2, and cargo-packager.
#
# 1. gphoto2 with its DLLs and its camera and port drivers, from MSYS2's UCRT64 packages.
# 2. wdi-simple.exe, built from libwdi's source: libwdi only releases Zadig. The app runs
#    it to switch a camera to the WinUSB driver gphoto2 needs (src/winusb.rs).
# 3. cargo packager, with Cargo.toml's [package.metadata.packager], which puts both in the
#    installer's tools\ folder, next to the app (process::bundled_tools). The app's icon
#    goes inside the .exe (build.rs, with the Windows SDK's rc.exe).

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

$Root = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$Tools = Join-Path $Root 'target\windows-tools'
$Msys = if ($env:MSYS2_ROOT) { $env:MSYS2_ROOT } else { 'C:\msys64' }
$Ucrt = Join-Path $Msys 'ucrt64'

# libwdi: the tag, and the commit it must still point to
$LibwdiVersion = '1.5.1'
$LibwdiCommit = '9b23b82a2dd1cbffc16d46c212f92c6bf8c0c602'
# The WinUSB co-installers libwdi embeds: Microsoft's WDK 8.0 redistributables
$WdkUrl = 'https://download.microsoft.com/download/0/5/F/05FD6919-6250-425B-86ED-9B095E54065A/wdfcoinstaller.msi'
$WdkSha256 = '29314207814ce9d5d73695f7e9239539cf37c79e750b9d5ea5a5ef5487a583d6'

function Say($text) { Write-Host "==> $text" -ForegroundColor Cyan }

function Run([string]$What, [scriptblock]$Command) {
    & $Command
    if ($LASTEXITCODE -ne 0) { throw "$What failed (exit $LASTEXITCODE)" }
}

# A command in MSYS2's shell; what it printed
function Msys([string]$Command) {
    $out = & (Join-Path $Msys 'usr\bin\bash.exe') -lc $Command
    if ($LASTEXITCODE -ne 0) { throw "MSYS2: '$Command' failed (exit $LASTEXITCODE)" }
    $out
}

# C:\msys64\ucrt64\bin\x.dll -> /ucrt64/bin/x.dll
function MsysPath([string]$Path) { $Path.Substring($Msys.Length).Replace('\', '/') }

foreach ($tool in 'cargo', 'git') {
    if (-not (Get-Command $tool -ErrorAction SilentlyContinue)) { throw "$tool is not installed" }
}
if (-not (Test-Path (Join-Path $Msys 'usr\bin\bash.exe'))) { throw "MSYS2 is not in $Msys (set MSYS2_ROOT)" }

if (Test-Path $Tools) { Remove-Item -Recurse -Force $Tools }
$camlibsOut = Join-Path $Tools 'camlibs'
$iolibsOut = Join-Path $Tools 'iolibs'
$licenses = Join-Path $Tools 'licenses'
New-Item -ItemType Directory -Force -Path $camlibsOut, $iolibsOut, $licenses | Out-Null

# ----------------------------------------------------------------- 1. gphoto2
Say 'gphoto2, from MSYS2'
Msys 'pacman -S --noconfirm --needed mingw-w64-ucrt-x86_64-gphoto2 mingw-w64-ucrt-x86_64-ntldd' | Out-Host
$gphoto2 = Join-Path $Ucrt 'bin\gphoto2.exe'
$camlibs = @(Get-ChildItem (Join-Path $Ucrt 'lib\libgphoto2\*\*.dll'))
$iolibs = @(Get-ChildItem (Join-Path $Ucrt 'lib\libgphoto2_port\*\*.dll'))
if (-not $camlibs -or -not $iolibs) { throw "gphoto2's camera or port drivers aren't in $Ucrt\lib" }
Copy-Item $gphoto2 $Tools
Copy-Item $camlibs.FullName $camlibsOut
Copy-Item $iolibs.FullName $iolibsOut

# Every DLL of MSYS2's that gphoto2 and its drivers load, found by following their
# imports; Windows' own DLLs stay where they are.
$bin = (Join-Path $Ucrt 'bin').ToLowerInvariant()
$dlls = @{}
foreach ($file in @($gphoto2) + $camlibs.FullName + $iolibs.FullName) {
    foreach ($line in (& (Join-Path $Ucrt 'bin\ntldd.exe') -R $file)) {
        if ($line -match '=>\s+(.+?\.dll)\s+\(0x' -and $Matches[1].ToLowerInvariant().StartsWith($bin)) {
            $dlls[$Matches[1].ToLowerInvariant()] = $Matches[1]
        }
    }
}
if (-not $dlls.Count) { throw 'ntldd found no DLLs for gphoto2' }
Copy-Item @($dlls.Values) $Tools
Say "gphoto2: $($dlls.Count) DLLs, $($camlibs.Count) camera drivers, $($iolibs.Count) port drivers"

# Their licences (LGPL for libgphoto2 and libusb), and where their source is
$files = @($gphoto2, $camlibs[0].FullName, $iolibs[0].FullName) + @($dlls.Values) | ForEach-Object { MsysPath $_ }
$packages = @(Msys "pacman -Qqo $($files -join ' ')") | Sort-Object -Unique
$versions = Msys "pacman -Q $($packages -join ' ')"
foreach ($package in $packages) {
    $name = $package -replace '^mingw-w64-ucrt-x86_64-', ''
    $text = Join-Path $Ucrt "share\licenses\$name"
    if (Test-Path $text) { Copy-Item -Recurse $text (Join-Path $licenses $name) }
}
@(
    'gphoto2 and the libraries in this folder are MSYS2 UCRT64 packages, unmodified:',
    '',
    $versions,
    '',
    'Their source: https://packages.msys2.org/ (each package page links to it).',
    'Their licences are in the folders next to this file.'
) | Set-Content -Encoding UTF8 (Join-Path $licenses 'README.txt')

# ----------------------------------------------------------------- 2. wdi-simple
Say "wdi-simple, from libwdi $LibwdiVersion"
$work = Join-Path ([IO.Path]::GetTempPath()) "rollscan-wdi-$([Guid]::NewGuid().ToString('N'))"
$src = Join-Path $work 'libwdi'
New-Item -ItemType Directory -Force -Path $src | Out-Null
try {
    Run 'git init' { git -C $src init -q }
    Run 'git fetch' { git -C $src fetch -q --depth 1 https://github.com/pbatard/libwdi.git "refs/tags/v$LibwdiVersion" }
    $commit = (git -C $src rev-parse 'FETCH_HEAD^{commit}').Trim()
    if ($commit -ne $LibwdiCommit) { throw "libwdi v$LibwdiVersion is $commit, expected $LibwdiCommit" }
    Run 'git checkout' { git -C $src checkout -q $commit }

    # the WDK redistributables, unpacked without installing anything (msiexec /a)
    $msi = Join-Path $work 'wdfcoinstaller.msi'
    Invoke-WebRequest -UseBasicParsing -Uri $WdkUrl -OutFile $msi
    $hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $msi).Hash.ToLowerInvariant()
    if ($hash -ne $WdkSha256) { throw "wdfcoinstaller.msi is $hash, expected $WdkSha256" }
    $wdkOut = Join-Path $work 'wdk'
    $msiexec = Start-Process msiexec.exe -ArgumentList '/a', "`"$msi`"", '/qn', "TARGETDIR=`"$wdkOut`"" -Wait -PassThru
    if ($msiexec.ExitCode -ne 0) { throw "msiexec /a failed (exit $($msiexec.ExitCode))" }
    $wdk = Join-Path $wdkOut 'Windows Kits\8.0'

    # msvc/config.h: where the WDK is; libusb-win32, libusbK and the ARM64 installer left
    # out (Rollscan only installs WinUSB, on x64)
    $configPath = Join-Path $src 'msvc\config.h'
    $config = [IO.File]::ReadAllText($configPath)
    $edits = @(
        @('#define WDK_DIR "C:/Program Files (x86)/Windows Kits/8.0"', "#define WDK_DIR `"$($wdk.Replace('\', '/'))`""),
        @('#define LIBUSB0_DIR "D:/libusb-win32"', '/* libusb-win32 is not embedded */'),
        @('#define LIBUSBK_DIR "D:/libusbK/bin"', '/* libusbK is not embedded */'),
        @('#define OPT_ARM', '/* the ARM64 installer is not embedded */')
    )
    foreach ($edit in $edits) {
        if (-not $config.Contains($edit[0])) { throw "libwdi's msvc/config.h has no line: $($edit[0])" }
        $config = $config.Replace($edit[0], $edit[1])
    }
    [IO.File]::WriteAllText($configPath, $config)

    # installer_arm64 out of the build: it needs Visual Studio's ARM64 tools
    $slnPath = Join-Path $src 'libwdi.sln'
    $sln = [IO.File]::ReadAllText($slnPath)
    if ($sln -notmatch '"installer_arm64", "[^"]+", "(\{[0-9A-Fa-f-]+\})"') { throw 'libwdi.sln has no installer_arm64 project' }
    $build = "(?m)^\s*$([regex]::Escape($Matches[1]))\.[^\r\n=]+\.Build\.0 = [^\r\n]+\r?\n"
    [IO.File]::WriteAllText($slnPath, [regex]::Replace($sln, $build, ''))
    $reference = '(?s)\s*<ProjectReference Include="installer_arm64\.vcxproj">.*?</ProjectReference>'
    foreach ($project in Get-ChildItem -LiteralPath (Join-Path $src 'libwdi\.msvc') -Filter '*.vcxproj') {
        $text = [IO.File]::ReadAllText($project.FullName)
        if ($text -match $reference) { [IO.File]::WriteAllText($project.FullName, [regex]::Replace($text, $reference, '')) }
    }

    $vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
    $msbuild = & $vswhere -latest -products * -requires Microsoft.Component.MSBuild -find 'MSBuild\**\Bin\MSBuild.exe' | Select-Object -First 1
    if (-not $msbuild) { throw 'MSBuild not found: install Visual Studio 2022 Build Tools' }
    Run 'msbuild libwdi' { & $msbuild $slnPath /m /nologo /v:minimal '/p:Configuration=Release,Platform=x64' }
    $wdiSimple = Join-Path $src 'x64\Release\examples\wdi-simple.exe'
    if (-not (Test-Path $wdiSimple)) { throw 'wdi-simple.exe was not built' }
    Copy-Item $wdiSimple $Tools

    $wdiLicenses = Join-Path $licenses 'libwdi'
    New-Item -ItemType Directory -Force -Path $wdiLicenses | Out-Null
    Copy-Item (Join-Path $src 'COPYING'), (Join-Path $src 'COPYING-LGPL') $wdiLicenses
    Copy-Item (Join-Path $wdk 'redist\wdf\License.rtf') (Join-Path $wdiLicenses 'WDK-License.rtf')
    @(
        "wdi-simple.exe: libwdi $LibwdiVersion, https://github.com/pbatard/libwdi (commit $LibwdiCommit),",
        'LGPL-3.0-or-later. Built by packaging/windows/build.ps1 in the Rollscan repository, which only',
        'changes msvc/config.h and the solution to leave out libusb-win32, libusbK and ARM64.',
        'It embeds the WinUSB co-installers of the Microsoft WDK 8.0 redistributables (WDK-License.rtf).'
    ) | Set-Content -Encoding UTF8 (Join-Path $wdiLicenses 'README.txt')
} finally {
    Remove-Item -Recurse -Force -LiteralPath $work -ErrorAction SilentlyContinue
}

# ----------------------------------------------------------------- 3. the installer
Say 'The installer'
Push-Location $Root
try {
    if (-not (Get-Command cargo-packager -ErrorAction SilentlyContinue)) {
        Run 'cargo install cargo-packager' { cargo install cargo-packager --locked }
    }
    Run 'cargo packager' { cargo packager --release --formats nsis }
} finally {
    Pop-Location
}
$installer = Get-ChildItem (Join-Path $Root 'target\release\*_x64-setup.exe') |
    Sort-Object LastWriteTime -Descending | Select-Object -First 1
Say "Built $($installer.FullName)"
