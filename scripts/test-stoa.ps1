# Opens the real window and uses it with keys: test-stoa.ps1 <stoa.exe> <pictures>
# Only for a throwaway Windows, because it installs and removes Klio.
param([string]$Stoa, [string]$Pictures)
$ErrorActionPreference = 'Stop'
$klio = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\{6034B62A-3B7C-4587-B236-F6A474C7A409}_is1'
$keys = @{ Tab = 0x09; Enter = 0x0D; Esc = 0x1B; Up = 0x26; Right = 0x27; Down = 0x28; U = 0x55 }
New-Item -Force -ItemType Directory $Pictures | Out-Null
$Pictures = (Resolve-Path $Pictures).Path

Add-Type -AssemblyName System.Drawing
Add-Type @'
using System;
using System.Runtime.InteropServices;
public struct Area { public int Left, Top, Right, Bottom; }
public static class Native {
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowW(string cls, string title);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr window);
    [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr window, uint message, IntPtr w, IntPtr l);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr window, IntPtr picture, uint flags);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr window, out Area area);
    [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr window, out Area area);
    [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr window, IntPtr after, int x, int y, int w, int h, uint flags);
}
'@

function Wait-For([string]$What, [scriptblock]$Done) {
    for ($i = 0; $i -lt 400; $i++) {
        if (& $Done) { return }
        Start-Sleep -Milliseconds 50
    }
    Save-Picture 'failed'
    throw "waited 20 seconds for $What"
}

function Send-Keys([string[]]$Names) {
    foreach ($name in $Names) {
        [Native]::PostMessageW($window, 0x0100, $keys[$name], 1) | Out-Null
        Start-Sleep -Milliseconds 120
    }
}

function Save-Picture([string]$Name) {
    if (-not [Native]::IsWindowVisible($window)) { return }
    Start-Sleep -Milliseconds 400
    $area = New-Object Area
    [Native]::GetWindowRect($window, [ref]$area) | Out-Null
    $bitmap = New-Object Drawing.Bitmap ($area.Right - $area.Left), ($area.Bottom - $area.Top)
    $graphics = [Drawing.Graphics]::FromImage($bitmap)
    $target = $graphics.GetHdc()
    [Native]::PrintWindow($window, $target, 2) | Out-Null
    $graphics.ReleaseHdc($target)
    $bitmap.Save("$Pictures\$Name.png")
    $graphics.Dispose()
    $bitmap.Dispose()
}

function Assert([bool]$Good, [string]$Why) {
    if (-not $Good) { Save-Picture 'failed'; throw $Why }
}

Write-Host 'First start: the app list loads by itself'
$clock = [Diagnostics.Stopwatch]::StartNew()
$process = Start-Process $Stoa -PassThru
$null = $process.Handle
$window = [IntPtr]::Zero
Wait-For 'the window' {
    $script:window = [Native]::FindWindowW('StoaHubWindow', [NullString]::Value)
    $window -ne [IntPtr]::Zero -and [Native]::IsWindowVisible($window)
}
Write-Host "shown after about $($clock.ElapsedMilliseconds) ms"
$inside = New-Object Area
[Native]::GetClientRect($window, [ref]$inside) | Out-Null
Assert ($inside.Right -eq 880 -and $inside.Bottom -eq 620) "the window is $($inside.Right) x $($inside.Bottom)"
Wait-For 'the catalog' { Test-Path "$env:LOCALAPPDATA\stoa\catalog.v1" }
Save-Picture '1-first-run'

Write-Host 'A second start only shows the first window'
$second = Start-Process $Stoa -PassThru
Assert ($second.WaitForExit(5000)) 'the second Stoa stayed open'

Write-Host 'Enter asks what to set up, then installs'
Send-Keys Enter
Save-Picture '2-choices'
Assert (-not (Test-Path $klio)) 'Stoa installed without asking'
Send-Keys Enter
Wait-For 'Klio to be installed' { Test-Path $klio }
Save-Picture '3-installed'

Write-Host 'Enter opens it'
Send-Keys Enter
Wait-For 'Klio to open' { Get-Process klio -ErrorAction SilentlyContinue }

Write-Host 'Right opens its page'
Send-Keys Right
Save-Picture '4-page'
Send-Keys Esc

Write-Host 'Nothing happens while nothing is asked'
Start-Sleep 1
$process.Refresh()
$before = $process.TotalProcessorTime.TotalMilliseconds
Start-Sleep 5
$process.Refresh()
$used = $process.TotalProcessorTime.TotalMilliseconds - $before
$private = [math]::Round($process.PrivateMemorySize64 / 1MB, 1)
Write-Host "idle used $used ms of processor time, with $private MB of private memory"
Assert ($used -lt 32) 'Stoa is busy while idle'
Assert ($private -le 15) 'over 15 MB of private memory'

Write-Host 'It can be made smaller, down to its smallest size'
[Native]::SetWindowPos($window, [IntPtr]::Zero, 10, 10, 200, 200, 4) | Out-Null
[Native]::GetClientRect($window, [ref]$inside) | Out-Null
Assert ($inside.Right -eq 560 -and $inside.Bottom -eq 480) "the smallest window is $($inside.Right) x $($inside.Bottom)"
Save-Picture '5-small'

Write-Host 'Uninstalling works from the menu'
Send-Keys Tab, Tab, Tab, Tab, Enter
Save-Picture '6-menu'
Send-Keys Up, Enter
Save-Picture '7-uninstall'
Assert (Test-Path $klio) 'Stoa uninstalled without asking'
Send-Keys Enter
Wait-For 'Klio to be gone' { -not (Test-Path $klio) }
Assert (-not (Get-Process klio -ErrorAction SilentlyContinue)) 'Klio is still running'
Save-Picture '8-uninstalled'

Write-Host 'Esc closes the window and leaves nothing running'
Send-Keys Esc
Wait-For 'Stoa to close' { $process.HasExited }
Assert ($process.ExitCode -eq 0) "Stoa ended with $($process.ExitCode)"
Write-Host 'All window checks passed.'
