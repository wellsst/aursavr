<#
.SYNOPSIS
Builds aursavr and installs it as the active Windows screensaver.

.DESCRIPTION
Per-user by default (no admin): copies target\release\aursavr.exe to
%LOCALAPPDATA%\aursavr\aursavr.scr and points HKCU:\Control Panel\Desktop
SCRNSAVE.EXE at it. Running it again overwrites the previous install.

.PARAMETER NoBuild
Skip `cargo build --release --locked` and use the existing target\release\aursavr.exe.
Implied when aursavr.exe sits next to this script (the release zip layout).

.PARAMETER Timeout
Idle time in minutes (1-9999) before the saver starts. Left unchanged when
omitted.

.PARAMETER System
Install to %WINDIR%\System32\aursavr.scr instead. Only the file copy is
elevated (UAC prompt); the registry is still set for the current user.

.PARAMETER DryRun
Print every action that would be taken and change nothing.

.PARAMETER Destination
Install into this directory instead (for testing). The registry is left alone
unless -SetActive is also given.

.PARAMETER SetActive
With -Destination: also set the registry values.
#>
[CmdletBinding()]
param(
    [switch]$NoBuild,
    [ValidateRange(1, 9999)][int]$Timeout,
    [switch]$System,
    [switch]$DryRun,
    [ValidateNotNullOrEmpty()][string]$Destination,
    [switch]$SetActive
)

$ErrorActionPreference = 'Stop'

$DesktopKey = 'HKCU:\Control Panel\Desktop'
$prefix = if ($DryRun) { '[dry-run] would ' } else { '' }

function Fail([string]$Message) {
    [Console]::Error.WriteLine("install: $Message")
    exit 1
}

function Get-RegValue([string]$Name) {
    $item = Get-ItemProperty -Path $DesktopKey -Name $Name -ErrorAction SilentlyContinue
    if ($null -eq $item) { return $null }
    return $item.$Name
}

function Show-Old([object]$Old) {
    if ($null -eq $Old) { '(not set)' } else { "'$Old'" }
}

# Copies elevated through a UAC prompt, for the System32 install only.
function Copy-Elevated([string]$From, [string]$To) {
    $q = { param($s) "'" + $s.Replace("'", "''") + "'" }
    $cmd = "try { Copy-Item -LiteralPath $(& $q $From) -Destination $(& $q $To) -Force -ErrorAction Stop } catch { exit 1 }"
    $encoded = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($cmd))
    try {
        $p = Start-Process -FilePath 'powershell.exe' -Verb RunAs -Wait -PassThru -WindowStyle Hidden `
            -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-EncodedCommand', $encoded
    } catch {
        Fail "the elevated copy was cancelled or could not start: $($_.Exception.Message)"
    }
    if ($p.ExitCode -ne 0) { Fail "the elevated copy to $To failed. If the saver or Screen Saver Settings is running, close it and try again." }
}

# ---- Resolve paths ---------------------------------------------------------
$repoRoot = Split-Path -Parent $PSScriptRoot
$targetDir = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $repoRoot 'target' }
$sourceExe = Join-Path $targetDir 'release\aursavr.exe'
# A release zip ships aursavr.exe next to this script: install that and skip the build.
$bundledExe = Join-Path $PSScriptRoot 'aursavr.exe'
if (Test-Path -LiteralPath $bundledExe -PathType Leaf) { $sourceExe = $bundledExe; $NoBuild = $true }

$customDest = $PSBoundParameters.ContainsKey('Destination')
if ($customDest) {
    $installDir = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Destination)
} elseif ($System) {
    if (-not $env:WINDIR) { Fail 'WINDIR is not set.' }
    $installDir = Join-Path $env:WINDIR 'System32'
} else {
    if (-not $env:LOCALAPPDATA) { Fail 'LOCALAPPDATA is not set; use -Destination.' }
    $installDir = Join-Path $env:LOCALAPPDATA 'aursavr'
}
$destScr = Join-Path $installDir 'aursavr.scr'
$touchRegistry = (-not $customDest) -or $SetActive
$needsElevation = $System -and -not $customDest

if ($PSBoundParameters.ContainsKey('Timeout') -and -not $touchRegistry) {
    Write-Host 'note: -Timeout is ignored because the registry is not being changed (see -SetActive).'
}

# ---- Build -----------------------------------------------------------------
if (-not $NoBuild) {
    $cargo = Get-Command cargo -ErrorAction SilentlyContinue
    if (-not $cargo) {
        if ($DryRun) { Write-Host 'warning: cargo was not found on PATH; a real run would fail here.' }
        else { Fail 'cargo was not found on PATH. Install the Rust toolchain from https://rustup.rs, or build elsewhere and use -NoBuild.' }
    }
    if (-not (Test-Path -LiteralPath (Join-Path $repoRoot 'Cargo.toml') -PathType Leaf)) {
        $why = "there is no aursavr.exe next to this script and no source checkout above it (no Cargo.toml in $repoRoot). If this is an unzipped release, it is missing aursavr.exe; download it again."
        if ($DryRun) { Write-Host "warning: $why" } else { Fail $why }
    }
    Write-Host "${prefix}run: cargo build --release --locked --manifest-path `"$repoRoot\Cargo.toml`""
    if (-not $DryRun) {
        & cargo build --release --locked --manifest-path (Join-Path $repoRoot 'Cargo.toml')
        if ($LASTEXITCODE -ne 0) { Fail "cargo build failed (exit code $LASTEXITCODE)." }
    }
}

if (-not (Test-Path -LiteralPath $sourceExe -PathType Leaf)) {
    if ($DryRun) { Write-Host "warning: $sourceExe does not exist yet; a real run would fail unless the build creates it." }
    else { Fail "$sourceExe was not found. Run without -NoBuild, or run 'cargo build --release' first." }
}

# ---- Copy ------------------------------------------------------------------
Write-Host "${prefix}copy: $sourceExe -> $destScr"
if (-not $DryRun) {
    if ($needsElevation) {
        $isAdmin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole(
            [Security.Principal.WindowsBuiltInRole]::Administrator)
        if ($isAdmin) {
            $needsElevation = $false
        } else {
            Write-Host 'Elevating (UAC prompt) to copy into System32...'
            Copy-Elevated $sourceExe $destScr
        }
    }
    if (-not $needsElevation) {
        try {
            if (-not (Test-Path -LiteralPath $installDir)) { New-Item -ItemType Directory -Path $installDir -Force | Out-Null }
            Copy-Item -LiteralPath $sourceExe -Destination $destScr -Force
        } catch {
            Fail "could not write $destScr : $($_.Exception.Message)`nIf the saver or the Screen Saver Settings window is running, it holds the file open. Close it and run this again."
        }
    }
}

# ---- Registry --------------------------------------------------------------
$plan = [ordered]@{
    'SCRNSAVE.EXE'    = $destScr
    'ScreenSaveActive' = '1'
}
if ($PSBoundParameters.ContainsKey('Timeout')) { $plan['ScreenSaveTimeOut'] = [string]($Timeout * 60) }

if ($touchRegistry) {
    foreach ($name in $plan.Keys) {
        $old = Get-RegValue $name
        Write-Host "${prefix}set: $DesktopKey\$name  $(Show-Old $old) -> '$($plan[$name])'"
        if (-not $DryRun) {
            Set-ItemProperty -Path $DesktopKey -Name $name -Value $plan[$name] -Type String
        }
    }
    # Best effort: tell the system (and an open Screen Saver Settings dialog) that the setting changed.
    if (-not $DryRun) {
        try {
            Add-Type -Namespace Aursavr -Name Native -MemberDefinition @'
[System.Runtime.InteropServices.DllImport("user32.dll", SetLastError = true)]
public static extern bool SystemParametersInfo(uint uiAction, uint uiParam, System.IntPtr pvParam, uint fWinIni);
'@
            # SPI_SETSCREENSAVEACTIVE = 0x11; SPIF_UPDATEINIFILE | SPIF_SENDCHANGE = 3
            [void][Aursavr.Native]::SystemParametersInfo(0x11, 1, [IntPtr]::Zero, 3)
        } catch {
            Write-Host "note: could not broadcast the change ($($_.Exception.Message)); reopen Screen Saver Settings to see it."
        }
        if ($PSBoundParameters.ContainsKey('Timeout')) {
            try {
                # SPI_SETSCREENSAVETIMEOUT = 0x0F, uiParam = seconds. Makes the new timeout take effect now.
                [void][Aursavr.Native]::SystemParametersInfo(0x0F, [uint32]($Timeout * 60), [IntPtr]::Zero, 3)
            } catch {
                Write-Host "note: could not broadcast the new timeout ($($_.Exception.Message)); it applies after you sign out and in."
            }
        }
    }
} else {
    Write-Host "skip: registry left unchanged because -Destination was given without -SetActive"
}

# ---- Warm up ---------------------------------------------------------------
# Building the graphics shader takes most of a minute the first time. Do it now,
# so the screensaver's first start does not sit on a black screen for that long.
Write-Host "${prefix}run: `"$destScr`" /warm"
if (-not $DryRun) {
    Write-Host 'Preparing the graphics for first use; this can take a few minutes...'
    try {
        # Started directly: opening a .scr through the shell would run it full screen.
        $info = New-Object System.Diagnostics.ProcessStartInfo $destScr, '/warm'
        $info.UseShellExecute = $false
        $warm = [System.Diagnostics.Process]::Start($info)
        $warm.WaitForExit()
        if ($warm.ExitCode -ne 0) {
            Write-Host "note: that did not work (see aursavr.log); the screensaver will prepare itself when first run."
        }
    } catch {
        Write-Host "note: could not run it ($($_.Exception.Message)); the screensaver will prepare itself when first run."
    }
}

# ---- Summary ---------------------------------------------------------------
$appData = if ($env:APPDATA) { Join-Path $env:APPDATA 'aursavr' } else { '%APPDATA%\aursavr' }
Write-Host ''
Write-Host $(if ($DryRun) { 'Dry run complete; nothing was changed.' } else { "Installed: $destScr" })
if ($touchRegistry) {
    Write-Host "  Try it:    open Screen Saver Settings, or run:  `"$destScr`" /s"
    Write-Host "  Settings:  Screen Saver Settings > Settings, or run:  `"$destScr`" /c"
} else {
    Write-Host "  Try it:    run:  `"$destScr`" /s  (not set as your screensaver; see -SetActive)"
    Write-Host "  Settings:  run:  `"$destScr`" /c"
}
Write-Host "  Config:    $appData\config.toml"
Write-Host "  Error log: $appData\aursavr.log"
