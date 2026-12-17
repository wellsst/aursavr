<#
.SYNOPSIS
Builds the release files without leaking the build machine's paths or user name into the binary.

.DESCRIPTION
A default Rust release build embeds absolute source paths (the user profile's
.cargo registry, the repository folder) in panic messages. This script builds
into <repo>\target-release with those prefixes remapped, then scans the exe for
the user name and the paths and refuses to package it if any are found.

Output in <repo>\dist, each with a .sha256 file:
  aursavr-v<version>-windows-x64.exe  the program alone; double-click to install
  aursavr-v<version>-windows-x64.zip  the program, scripts and licences
Run from anywhere:  powershell -ExecutionPolicy Bypass -File scripts\release.ps1

.PARAMETER SkipBuild
Package the existing target-release\release\aursavr.exe (still scanned).
#>
[CmdletBinding()]
param([switch]$SkipBuild)

$ErrorActionPreference = 'Stop'

function Fail([string]$Message) {
    [Console]::Error.WriteLine("release: $Message")
    exit 1
}

$root = Split-Path -Parent $PSScriptRoot
$cargoToml = Get-Content -LiteralPath (Join-Path $root 'Cargo.toml') -Raw
if ($cargoToml -notmatch '(?m)^version\s*=\s*"([^"]+)"') { Fail 'could not read the version from Cargo.toml.' }
$version = $Matches[1]
$name = "aursavr-v$version-windows-x64"

$targetDir = Join-Path $root 'target-release'
$exe = Join-Path $targetDir 'release\aursavr.exe'
$dist = Join-Path $root 'dist'

if (-not $SkipBuild) {
    $cargo = Get-Command cargo -ErrorAction SilentlyContinue
    if (-not $cargo) { Fail 'cargo was not found on PATH. Install the Rust toolchain from https://rustup.rs.' }
    # CARGO_ENCODED_RUSTFLAGS (flags separated by 0x1f) copes with paths that contain spaces.
    # It takes precedence over RUSTFLAGS, which is left alone.
    $sep = [string][char]0x1f
    $env:CARGO_ENCODED_RUSTFLAGS = @(
        "--remap-path-prefix=$root=/src",
        "--remap-path-prefix=$env:USERPROFILE=/home"
    ) -join $sep
    $env:CARGO_TARGET_DIR = $targetDir
    Write-Host 'run: cargo build --release --locked (path prefixes remapped)'
    & cargo build --release --locked --manifest-path (Join-Path $root 'Cargo.toml')
    if ($LASTEXITCODE -ne 0) { Fail "cargo build failed (exit code $LASTEXITCODE)." }
}
if (-not (Test-Path -LiteralPath $exe -PathType Leaf)) { Fail "$exe was not found." }

# ---- Scan the exe for anything that identifies the build machine -----------
$bytes = [IO.File]::ReadAllBytes($exe)
$text = [Text.Encoding]::GetEncoding(28591).GetString($bytes)  # Latin-1: one char per byte
$needles = [ordered]@{
    'user name'    = $env:USERNAME
    'user profile' = $env:USERPROFILE
    'repository'   = $root
}
$found = $false
foreach ($key in $needles.Keys) {
    $needle = $needles[$key]
    if ([string]::IsNullOrWhiteSpace($needle)) { continue }
    foreach ($variant in @($needle, $needle.Replace('\', '/'))) {
        $at = $text.IndexOf($variant, [StringComparison]::OrdinalIgnoreCase)
        if ($at -ge 0) {
            $ctx = $text.Substring([Math]::Max(0, $at - 20), [Math]::Min(80, $text.Length - [Math]::Max(0, $at - 20))) -replace '[^\x20-\x7e]', '.'
            [Console]::Error.WriteLine("release: the exe contains the $key ('$variant'): ...$ctx...")
            $found = $true
            break
        }
    }
}
if ($found) { Fail 'refusing to package an exe that carries build-machine details.' }
Write-Host 'scan: no user name or build paths found in the exe.'

# ---- Package ---------------------------------------------------------------
$stage = Join-Path $targetDir 'stage'
if (Test-Path -LiteralPath $stage) { Remove-Item -LiteralPath $stage -Recurse -Force }
New-Item -ItemType Directory -Path $stage, $dist -Force | Out-Null
Copy-Item -LiteralPath $exe -Destination $stage
foreach ($f in 'scripts\install.ps1', 'scripts\uninstall.ps1', 'LICENSE-MIT', 'LICENSE-APACHE', 'THIRD-PARTY-LICENSES.md', 'README.md') {
    Copy-Item -LiteralPath (Join-Path $root $f) -Destination $stage
}
$zip = Join-Path $dist "$name.zip"
Remove-Item -LiteralPath $zip -ErrorAction SilentlyContinue
Compress-Archive -Path (Join-Path $stage '*') -DestinationPath $zip
# The program on its own: it installs itself from its settings window and
# carries the licence texts inside it.
$single = Join-Path $dist "$name.exe"
Copy-Item -LiteralPath $exe -Destination $single -Force

Write-Host ''
foreach ($file in $single, $zip) {
    $hash = (Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash.ToLower()
    # LF line ending, no BOM, so `sha256sum -c` accepts it on any system.
    [IO.File]::WriteAllText("$file.sha256", "$hash  $(Split-Path -Leaf $file)`n")
    Write-Host "Built: $file"
    Write-Host "SHA-256: $hash"
}
