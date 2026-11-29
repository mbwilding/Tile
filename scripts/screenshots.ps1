<#
.SYNOPSIS
Takes the README's screenshots with the default config (tiling on, animations off) into docs\images.

.DESCRIPTION
Runs a fresh Tile from -Exe on its own config with Windows 11's dark wallpaper, opens Microsoft
Edge app windows on a few web pages, and captures each layout and the launcher. A Tile that is
already running is stopped first and started again at the end through its sign-in task.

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
# mid-move, the pointer left where it is rather than moved onto a focused window (where it would
# hover a link), no update check, and Windows 11's dark wallpaper (or its light one) on the
# desktop Tile paints as the shell.
$wallpaper = 'img19.jpg', 'img0.jpg' |
    ForEach-Object { Join-Path $env:SystemRoot "Web\Wallpaper\Windows\$_" } |
    Where-Object { Test-Path $_ } |
    Select-Object -First 1
$config = Get-Content (Join-Path $root 'examples\default.yml') -Raw
$edited = $config -replace '(?m)^(features:\r?\n  tile: )false', '${1}true' `
    -replace '(?m)^(animations:\r?\n  enabled: )true', '${1}false' `
    -replace '(?m)^(  update: )notify', '${1}off' `
    -replace '(?m)^(cursor:\r?\n  warp: )true', '${1}false'
if ($wallpaper) {
    $edited = $edited -replace '(?m)^  # path: .*$', "  path: '$wallpaper'"
}
if ($edited -notmatch '(?m)^features:\r?\n  tile: true' -or
    $edited -notmatch '(?m)^animations:\r?\n  enabled: false' -or
    $edited -notmatch '(?m)^  update: off' -or
    $edited -notmatch '(?m)^cursor:\r?\n  warp: false' -or
    ($wallpaper -and $edited -notmatch '(?m)^  path: ')) {
    throw 'examples\default.yml no longer has the lines this script edits'
}
$configPath = Join-Path $work 'config.yml'
Set-Content -LiteralPath $configPath -Value $edited -NoNewline
Write-Host "wallpaper: $wallpaper"
& $Exe check $configPath

# The windows to tile: Edge app windows (no tabs or toolbar) on pages that suit dark mode, in two
# throwaway profiles so the second can be closed on its own for the three pane shot.
$edge = "${env:ProgramFiles(x86)}\Microsoft\Edge\Application\msedge.exe",
    "$env:ProgramFiles\Microsoft\Edge\Application\msedge.exe" |
    Where-Object { Test-Path $_ } |
    Select-Object -First 1
if (-not $edge) {
    throw 'Microsoft Edge is needed for the windows in the layout shots'
}
$kept = Join-Path $work 'edge-kept'
$extra = Join-Path $work 'edge-extra'
$pages = @(
    @($kept, 'https://github.com/mbwilding/Tile'),
    @($kept, 'https://doc.rust-lang.org/book/'),
    @($kept, 'https://learn.microsoft.com/en-us/windows/'),
    @($extra, 'https://github.com/mbwilding/Tile/blob/main/docs/layouts.md'),
    @($extra, 'https://docs.rs/tokio/latest/tokio/')
)

function Open-Page([string]$UserData, [string]$Url) {
    Start-Process $edge -ArgumentList @(
        "--user-data-dir=`"$UserData`"", '--no-first-run', '--no-default-browser-check',
        '--force-dark-mode', "--app=$Url"
    )
}

function Stop-Profile([string]$UserData) {
    Get-CimInstance Win32_Process -Filter "Name = 'msedge.exe'" |
        Where-Object { $_.CommandLine -like "*$UserData*" } |
        ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
}

$wasRunning = Invoke-Tile query workspaces
$failed = $false
$tile = $null
try {
    if ($wasRunning) {
        Write-Host 'stopping the running Tile'
        Invoke-Tile dispatch exit | Out-Null
        Wait-Until { -not (Invoke-Tile query workspaces) } 'the running Tile to exit'
    }
    $arguments = @('--config', "`"$configPath`"", '--log', 'debug')
    if ($Shell) {
        $arguments += '--shell'
    }
    $tile = Start-Process $Exe -ArgumentList $arguments -PassThru
    Wait-Until { Invoke-Tile query workspaces } 'Tile to start'
    $screen = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    # In the outer gap, over the bare desktop.
    [System.Windows.Forms.Cursor]::Position = New-Object System.Drawing.Point $screen.Left, $screen.Top

    # Layouts: five windows for dwindle and master, three for even, on a workspace of their own.
    Invoke-Tile dispatch workspace 2 | Out-Null
    Remove-Item $kept, $extra -Recurse -Force -ErrorAction SilentlyContinue
    foreach ($page in $pages) {
        Open-Page $page[0] $page[1]
        Start-Sleep -Seconds 4
    }
    Start-Sleep -Seconds 4
    # Each layout's biggest window is at its left, and focused shows its border off best.
    function Save-Layout([string]$Layout) {
        Invoke-Tile dispatch layout $Layout | Out-Null
        1..4 | ForEach-Object { Invoke-Tile dispatch movefocus l | Out-Null }
        Start-Sleep -Milliseconds $SettleMs
        Save-Shot $Layout $screen
    }
    Save-Layout dwindle
    Save-Layout master
    Save-Layout scrolling
    Save-Layout monocle
    Stop-Profile $extra
    Save-Layout even

    # The launcher over an empty workspace.
    $frameHeight = 0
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
        # Close around the launcher, every shot as tall as the first, whose empty search shows
        # the most rows, so they line up in the README however many rows a search shows.
        $pad = 40
        if (-not $frameHeight) {
            $frameHeight = $rect.Bottom - $rect.Top
        }
        $area = New-Object System.Drawing.Rectangle ($rect.Left - $pad), ($rect.Top - $pad),
            ($rect.Right - $rect.Left + 2 * $pad), ($frameHeight + 2 * $pad)
        Save-Shot $shot.Key $area
        [System.Windows.Forms.SendKeys]::SendWait('{ESC}')
        Start-Sleep -Milliseconds 500
    }
}
finally {
    Stop-Profile $kept
    Stop-Profile $extra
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
