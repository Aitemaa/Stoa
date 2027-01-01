# Shared by the window tests: finds the window, sends keys and takes pictures. Needs $Pictures.
$keys = @{ Tab = 0x09; Enter = 0x0D; Esc = 0x1B; Up = 0x26; Right = 0x27; Down = 0x28; U = 0x55 }
New-Item -Force -ItemType Directory $Pictures | Out-Null
$Pictures = (Resolve-Path $Pictures).Path
$window = [IntPtr]::Zero

Add-Type -AssemblyName System.Drawing, System.Windows.Forms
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

function Find-Stoa {
    $script:window = [Native]::FindWindowW('StoaHubWindow', [NullString]::Value)
    $window -ne [IntPtr]::Zero -and [Native]::IsWindowVisible($window)
}
