<#
.SYNOPSIS
Takes the README's screenshots with the default config (tiling on, animations off) into docs\images.

.DESCRIPTION
Runs a fresh Tile from -Exe on its own config, opens console windows showing files from the
repo, and captures each layout and the launcher. A Tile that is already running is stopped first
and started again at the end through its sign-in task. The portrait shot needs a portrait monitor,
so it is left as it is.

.EXAMPLE
cargo build --release -p tile; .\scripts\screenshots.ps1
#>
param(
    [string]$Exe = "$PSScriptRoot\..\target\release\Tile.exe",
    [string]$Out = "$PSScriptRoot\..\docs\images",
    # How long to wait for windows to settle and the layout name flash to fade.
    [int]$SettleMs = 2000,
    # Run Tile as the shell (`--shell`), so it paints the desktop and hosts the tray icons. Stop
    # Explorer first, or it keeps the tray; the sign-in shell setting is left alone.
    [switch]$Shell
)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class TileShot {
    [StructLayout(LayoutKind.Sequential)]
    public struct RECT { public int Left, Top, Right, Bottom; }
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    public static extern IntPtr FindWindow(string cls, string title);
    [DllImport("user32.dll")]
    public static extern bool GetWindowRect(IntPtr hwnd, out RECT rect);
    [DllImport("user32.dll")]
    public static extern bool IsWindowVisible(IntPtr hwnd);
    [DllImport("user32.dll")]
    public static extern bool SetProcessDPIAware();
}
'@
[TileShot]::SetProcessDPIAware() | Out-Null

$root = (Resolve-Path "$PSScriptRoot\..").Path
$Exe = (Resolve-Path $Exe).Path
New-Item -ItemType Directory -Force $Out | Out-Null
$Out = (Resolve-Path $Out).Path
$work = Join-Path $env:TEMP 'tile-screenshots'
New-Item -ItemType Directory -Force $work | Out-Null

function Invoke-Tile {
    # Windows PowerShell turns a program's stderr into an error; a failed call is only `$false`.
    $ErrorActionPreference = 'Continue'
    & $Exe @args 2>&1 | Out-Null
    $LASTEXITCODE -eq 0
}

function Wait-Until([scriptblock]$Condition, [string]$What, [int]$Seconds = 20) {
    $deadline = (Get-Date).AddSeconds($Seconds)
    while (-not (& $Condition)) {
        if ((Get-Date) -gt $deadline) { throw "timed out waiting for $What" }
        Start-Sleep -Milliseconds 200
    }
}

function Save-Shot([string]$Name, [System.Drawing.Rectangle]$Area) {
    $bitmap = New-Object System.Drawing.Bitmap $Area.Width, $Area.Height
    $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
    $graphics.CopyFromScreen($Area.Location, [System.Drawing.Point]::Empty, $Area.Size)
    $bitmap.Save((Join-Path $Out "$Name.png"), [System.Drawing.Imaging.ImageFormat]::Png)
    $graphics.Dispose()
    $bitmap.Dispose()
    Write-Host "saved $Name.png ($($Area.Width)x$($Area.Height))"
}

# The default config with tiling switched on (it starts off), animations off so nothing is caught
# mid-move, and no update check.
$config = Get-Content (Join-Path $root 'examples\default.yml') -Raw
$edited = $config -replace '(?m)^(features:\r?\n  tile: )false', '${1}true' `
    -replace '(?m)^(animations:\r?\n  enabled: )true', '${1}false' `
    -replace '(?m)^(  update: )notify', '${1}off'
if ($edited -notmatch '(?m)^features:\r?\n  tile: true' -or
    $edited -notmatch '(?m)^animations:\r?\n  enabled: false' -or
    $edited -notmatch '(?m)^  update: off') {
    throw 'examples\default.yml no longer has the lines this script edits'
}
$configPath = Join-Path $work 'config.yml'
Set-Content -LiteralPath $configPath -Value $edited -NoNewline

$wasRunning = Invoke-Tile query workspaces
$failed = $false
$tile = $null
$consoles = @()
try {
    if ($wasRunning) {
        Write-Host 'stopping the running Tile'
        Invoke-Tile dispatch exit | Out-Null
        Wait-Until { -not (Invoke-Tile query workspaces) } 'the running Tile to exit'
    }
    $arguments = @('--config', "`"$configPath`"", '--log', 'tile=debug')
    if ($Shell) {
        $arguments += '--shell'
    }
    $tile = Start-Process $Exe -ArgumentList $arguments -PassThru
    Wait-Until { Invoke-Tile query workspaces } 'Tile to start'
    $screen = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds

    # Layouts: five consoles, each showing a file, on a workspace of their own.
    Invoke-Tile dispatch workspace 2 | Out-Null
    $files = @(
        'crates\tile-core\src\geometry.rs',
        'crates\tile-core\src\layout\mod.rs',
        'examples\default.yml',
        'docs\layouts.md',
        'Cargo.toml'
    )
    foreach ($file in $files) {
        $path = Join-Path $root $file
        $command = "`$Host.UI.RawUI.WindowTitle = '$file'; Get-Content -LiteralPath '$path'"
        $consoles += Start-Process conhost.exe -PassThru -ArgumentList @(
            'powershell.exe', '-NoLogo', '-NoProfile', '-NoExit', '-Command', "`"$command`""
        )
        Start-Sleep -Milliseconds 600
    }
    foreach ($layout in 'dwindle', 'master', 'even') {
        Invoke-Tile dispatch layout $layout | Out-Null
        Start-Sleep -Milliseconds $SettleMs
        Save-Shot $layout $screen
    }

    # The launcher over an empty workspace.
    Invoke-Tile dispatch workspace 9 | Out-Null
    Start-Sleep -Milliseconds $SettleMs
    $shots = [ordered]@{
        'launcher'            = ''
        'launcher-calculator' = '5x5'
        'launcher-commands'   = 'wallpaper'
        'launcher-settings'   = 'settings'
    }
    foreach ($shot in $shots.GetEnumerator()) {
        Invoke-Tile dispatch launcher | Out-Null
        try {
            Wait-Until {
                $hwnd = [TileShot]::FindWindow([NullString]::Value, 'Tile launcher')
                $hwnd -ne [IntPtr]::Zero -and [TileShot]::IsWindowVisible($hwnd)
            } 'the launcher to open' 10
        }
        catch {
            $hwnd = [TileShot]::FindWindow([NullString]::Value, 'Tile launcher')
            Write-Warning "$_ (window $hwnd, visible $([TileShot]::IsWindowVisible($hwnd)))"
            Save-Shot "$($shot.Key)-failed" $screen
            $failed = $true
            continue
        }
        Start-Sleep -Milliseconds 500
        if ($shot.Value) {
            [System.Windows.Forms.SendKeys]::SendWait($shot.Value)
        }
        Start-Sleep -Milliseconds $SettleMs
        $rect = New-Object TileShot+RECT
        [TileShot]::GetWindowRect([TileShot]::FindWindow([NullString]::Value, 'Tile launcher'), [ref]$rect) | Out-Null
        # A 2:1 frame twice the launcher's width, its top edge at the same place in every shot
        # however many rows the search shows.
        $launcherWidth = $rect.Right - $rect.Left
        $width = $launcherWidth * 2
        $height = $launcherWidth
        $x = [Math]::Max($screen.Left, $rect.Left - [int]($launcherWidth / 2))
        $y = [Math]::Max($screen.Top, $rect.Top - [int]($launcherWidth * 2 / 7))
        $width = [Math]::Min($width, $screen.Right - $x)
        $height = [Math]::Min($height, $screen.Bottom - $y)
        Save-Shot $shot.Key (New-Object System.Drawing.Rectangle $x, $y, $width, $height)
        [System.Windows.Forms.SendKeys]::SendWait('{ESC}')
        Start-Sleep -Milliseconds 500
    }
}
finally {
    $consoles | Stop-Process -Force -ErrorAction SilentlyContinue
    if (Invoke-Tile query workspaces) {
        Invoke-Tile dispatch exit | Out-Null
    }
    if ($tile) {
        $tile.WaitForExit(10000) | Out-Null
    }
    $logs = Join-Path $env:LOCALAPPDATA 'Tile\logs'
    if (Test-Path $logs) {
        Copy-Item $logs (Join-Path $root 'target\screenshot-logs') -Recurse -Force
    }
    if ($wasRunning) {
        Write-Host 'starting Tile again'
        $ErrorActionPreference = 'Continue'
        & schtasks.exe /run /tn Tile 2>&1 | Out-Null
        if ($LASTEXITCODE -ne 0) {
            Write-Warning 'could not run the Tile sign-in task; start Tile yourself'
        }
    }
}
if ($failed) {
    throw 'some shots failed; see the *-failed.png captures and the Tile log'
}
