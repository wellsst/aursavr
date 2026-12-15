<#
.SYNOPSIS
Removes the aursavr screensaver installed by install.ps1.

.DESCRIPTION
Deletes %LOCALAPPDATA%\aursavr\aursavr.scr and, if the current user's
SCRNSAVE.EXE points at a file it removed, clears that value and sets
ScreenSaveActive to "0". Never deletes %APPDATA%\aursavr (your config).

.PARAMETER System
Also remove %WINDIR%\System32\aursavr.scr (UAC prompt if not elevated).

.PARAMETER DryRun
Print every action that would be taken and change nothing.

.PARAMETER Destination
Remove aursavr.scr from this directory instead (for testing). The registry is
left alone unless -ClearActive is also given.

.PARAMETER ClearActive
With -Destination: also clear the registry values when they match.
#>
[CmdletBinding()]
param(
    [switch]$System,
    [switch]$DryRun,
    [ValidateNotNullOrEmpty()][string]$Destination,
    [switch]$ClearActive
)

$ErrorActionPreference = 'Stop'

$DesktopKey = 'HKCU:\Control Panel\Desktop'
$prefix = if ($DryRun) { '[dry-run] would ' } else { '' }
$failed = $false

function Fail([string]$Message) {
    [Console]::Error.WriteLine("uninstall: $Message")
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

# Deletes through a UAC prompt, for System32 only.
# Returns 'ok', 'failed' (the elevated delete ran and failed) or 'cancelled'
# (the UAC prompt was declined or the elevated process could not start).
function Remove-Elevated([string]$Path) {
    $esc = "'" + $Path.Replace("'", "''") + "'"
    $cmd = "try { Remove-Item -LiteralPath $esc -Force -ErrorAction Stop } catch { exit 1 }"
    $encoded = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($cmd))
    try {
        $p = Start-Process -FilePath 'powershell.exe' -Verb RunAs -Wait -PassThru -WindowStyle Hidden `
            -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-EncodedCommand', $encoded
        if ($p.ExitCode -eq 0) { return 'ok' } else { return 'failed' }
    } catch {
        return 'cancelled'
    }
}

$customDest = $PSBoundParameters.ContainsKey('Destination')

# Each target: the .scr to remove, whether it needs elevation, and the dir to tidy up.
$targets = @()
if ($customDest) {
    $dir = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Destination)
    $targets += [pscustomobject]@{ Path = (Join-Path $dir 'aursavr.scr'); Elevate = $false; Dir = $null }
} else {
    if (-not $env:LOCALAPPDATA) { Fail 'LOCALAPPDATA is not set; use -Destination.' }
    $userDir = Join-Path $env:LOCALAPPDATA 'aursavr'
    $targets += [pscustomobject]@{ Path = (Join-Path $userDir 'aursavr.scr'); Elevate = $false; Dir = $userDir }
    if ($env:WINDIR) {
        $sysPath = Join-Path $env:WINDIR 'System32\aursavr.scr'
        if ($System) {
            $targets += [pscustomobject]@{ Path = $sysPath; Elevate = $true; Dir = $null }
        } elseif (Test-Path -LiteralPath $sysPath) {
            Write-Host "note: $sysPath also exists; run again with -System to remove it."
        }
    }
}
$touchRegistry = (-not $customDest) -or $ClearActive

# ---- Remove files ----------------------------------------------------------
$removed = @()
foreach ($t in $targets) {
    if (-not (Test-Path -LiteralPath $t.Path)) {
        Write-Host "skip: $($t.Path) does not exist"
        continue
    }
    Write-Host "${prefix}delete: $($t.Path)"
    if ($DryRun) { $removed += $t.Path; continue }

    $ok = $false
    $cancelled = $false
    if ($t.Elevate) {
        $isAdmin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole(
            [Security.Principal.WindowsBuiltInRole]::Administrator)
        if ($isAdmin) {
            try { Remove-Item -LiteralPath $t.Path -Force -ErrorAction Stop; $ok = $true } catch { }
        } else {
            Write-Host 'Elevating (UAC prompt) to delete from System32...'
            $outcome = Remove-Elevated $t.Path
            $ok = ($outcome -eq 'ok')
            $cancelled = ($outcome -eq 'cancelled')
        }
    } else {
        try { Remove-Item -LiteralPath $t.Path -Force -ErrorAction Stop; $ok = $true } catch { }
    }

    if ($ok) {
        $removed += $t.Path
        # Tidy up our own directory if that was its last file.
        # Best effort: a failure here must not stop the registry step below.
        try {
            if ($t.Dir -and (Test-Path -LiteralPath $t.Dir) -and -not (Get-ChildItem -LiteralPath $t.Dir -Force)) {
                Remove-Item -LiteralPath $t.Dir -Force -ErrorAction Stop
            }
        } catch {
            Write-Host "warning: could not remove the empty folder $($t.Dir) ($($_.Exception.Message)); continuing."
        }
    } elseif ($cancelled) {
        $failed = $true
        [Console]::Error.WriteLine("uninstall: $($t.Path) was not deleted because the administrator (UAC) prompt was cancelled or could not start. Run this again and accept the prompt.")
    } else {
        $failed = $true
        [Console]::Error.WriteLine("uninstall: could not delete $($t.Path). If the saver or the Screen Saver Settings window is running, it holds the file open. Close it and run this again.")
    }
}

# ---- Registry --------------------------------------------------------------
if ($touchRegistry) {
    $current = Get-RegValue 'SCRNSAVE.EXE'
    $ours = $false
    if ($current) {
        # A target counts as ours whether or not the file was there to delete,
        # but only when its removal did not fail.
        foreach ($t in $targets) {
            $stillThere = (Test-Path -LiteralPath $t.Path) -and ($removed -notcontains $t.Path)
            if (($current -ieq $t.Path) -and -not $stillThere) { $ours = $true }
        }
    }
    if ($ours) {
        $oldActive = Get-RegValue 'ScreenSaveActive'
        Write-Host "${prefix}remove: $DesktopKey\SCRNSAVE.EXE  $(Show-Old $current) -> (removed)"
        Write-Host "${prefix}set: $DesktopKey\ScreenSaveActive  $(Show-Old $oldActive) -> '0'"
        if (-not $DryRun) {
            Remove-ItemProperty -Path $DesktopKey -Name 'SCRNSAVE.EXE' -ErrorAction Stop
            Set-ItemProperty -Path $DesktopKey -Name 'ScreenSaveActive' -Value '0' -Type String
        }
    } else {
        Write-Host "skip: registry left unchanged (SCRNSAVE.EXE is $(Show-Old $current), not an aursavr file removed here)"
    }
} else {
    Write-Host "skip: registry left unchanged because -Destination was given without -ClearActive"
}

# ---- Summary ---------------------------------------------------------------
$appData = if ($env:APPDATA) { Join-Path $env:APPDATA 'aursavr' } else { '%APPDATA%\aursavr' }
Write-Host ''
Write-Host $(if ($DryRun) { 'Dry run complete; nothing was changed.' } elseif ($failed) { 'Uninstall incomplete: see the error above.' } else { 'Uninstall finished.' })
Write-Host "Left in place (not deleted): $appData  (config.toml and aursavr.log)"
if ($failed) { exit 1 }
