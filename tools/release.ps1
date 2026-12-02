# Builds Everything Search (was Rust Seek & Date; the light edition of Rust Taskbar) and writes
# ..\..\Executables\<ID>-<version>-setup.exe.
# Every name and the version come from core\src\seekname.rs (one place): a rename is a change there, plus the
# [[bin]] name in bar\Cargo.toml (checked below). It never builds or packs Rust Taskbar's own setup.
# Usage: powershell -File tools\release.ps1 [-OutDir DIR]
param([string]$OutDir = "", [string]$EverythingSetup = "Everything-1.4.1.1032.x64-Setup.exe")
$ErrorActionPreference = "Stop"
$src = Split-Path -Parent $PSScriptRoot
$out = if ($OutDir) { $OutDir } else { Join-Path (Split-Path -Parent $src) "Executables" }
$nsis = @(
  (Join-Path $env:LOCALAPPDATA "tauri\NSIS\makensis.exe"),
  (Join-Path $env:LOCALAPPDATA "tauri\NSIS\Bin\makensis.exe"),
  "C:\Program Files (x86)\NSIS\makensis.exe",
  "C:\Program Files\NSIS\makensis.exe"
) | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $nsis) { throw "makensis.exe (NSIS) not found" }

# the names, from the one place
$names = Get-Content -Raw -Encoding UTF8 (Join-Path $src "core\src\seekname.rs")
function Get-Seek([string]$key) {
  $m = [regex]::Match($names, "pub const $key\s*:\s*&str\s*=\s*""([^""]*)""")
  if (-not $m.Success) { throw "core\src\seekname.rs has no $key" }
  $m.Groups[1].Value
}
$appName = Get-Seek "SEEK_NAME"
$id = Get-Seek "SEEK_ID"
$dir = Get-Seek "SEEK_DIR"
$appId = Get-Seek "SEEK_APPID"
$ver = Get-Seek "SEEK_VERSION"
# the names before the rename: the setup takes that install over
$oldName = Get-Seek "SEEK_OLD_NAME"
$oldId = Get-Seek "SEEK_OLD_ID"
$oldDir = Get-Seek "SEEK_OLD_DIR"
$oldAppId = Get-Seek "SEEK_OLD_APPID"
$cargo = Get-Content -Raw (Join-Path $src "bar\Cargo.toml")
if ($cargo -notmatch "name = ""$id""") { throw "bar\Cargo.toml has no [[bin]] named $id (it must equal SEEK_ID)" }

Push-Location $src
& cargo build --release --offline -p rustbar --bin $id
if ($LASTEXITCODE -ne 0) { Pop-Location; throw "cargo build failed" }
Pop-Location

# a build directory moved elsewhere (CARGO_TARGET_DIR, e.g. when E: is full) is where the new exe is
$bin = if ($env:CARGO_TARGET_DIR) { Join-Path $env:CARGO_TARGET_DIR "release" } else { Join-Path $src "target\release" }
$exe = Join-Path $bin "$id.exe"
if (((Get-Date) - (Get-Item $exe).LastWriteTime).TotalMinutes -gt 30) { Write-Warning "$exe is older than 30 minutes" }
$stage = Join-Path $env:TEMP "rsd-stage"
New-Item -ItemType Directory -Force $stage | Out-Null
Copy-Item $exe $stage -Force
Copy-Item (Join-Path $src "installer\LICENSES.txt") $stage -Force
$icon = Join-Path $src "installer\everythingsearch.ico"
$nsi = Join-Path $src "installer\everythingsearch.nsi"

# Everything (voidtools, MIT): installed by the setup when missing; the same signed file Rust Taskbar's setup ships
$ev = Join-Path $src "installer\third-party\$EverythingSetup"
if (-not (Test-Path $ev)) {
  # the same signed file next door (Sajjad's PC: the Rust WinTools folder holds the sibling apps)
  $apps = Split-Path -Parent (Split-Path -Parent $src)
  $cands = @(
    (Join-Path $apps "Rust File Explorer - Opus 5.5\Source Code\installer\third-party\$EverythingSetup"),
    (Join-Path $apps "Rust Taskbar taskbar and search - Opus 5.5\Source Code\installer\third-party\$EverythingSetup")
  ) | Where-Object { Test-Path $_ } | Select-Object -First 1
  if (-not $cands) { throw "missing $ev" }
  New-Item -ItemType Directory -Force (Split-Path -Parent $ev) | Out-Null
  Copy-Item $cands $ev
}
$sig = Get-AuthenticodeSignature $ev
if ($sig.Status -ne "Valid" -or $sig.SignerCertificate.Subject -notlike "CN=voidtools*") { throw "Everything setup signature is not voidtools: $($sig.Status)" }

New-Item -ItemType Directory -Force $out | Out-Null
$setup = Join-Path $out ("{0}-{1}-setup.exe" -f $id, $ver)
$amp = $appName.Replace("&", "&&")
& $nsis /V2 "/DVERSION=$ver" "/DSTAGE=$stage" "/DOUTFILE=$setup" "/DICON=$icon" "/DEVERYTHING=$ev" "/DAPPNAME=$appName" "/DAPPNAME_AMP=$amp" "/DEXE=$id" "/DAPPID=$appId" "/DDIRNAME=$dir" "/DOLDNAME=$oldName" "/DOLDEXE=$oldId" "/DOLDDIR=$oldDir" "/DOLDAPPID=$oldAppId" $nsi
if ($LASTEXITCODE -ne 0) { throw "makensis failed" }
Get-Item $setup | Select-Object Name, Length, LastWriteTime | Format-Table -AutoSize
