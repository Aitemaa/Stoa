# Opens the real window and uses it with keys: test-stoa.ps1 <stoa.exe> <pictures>
# Only for a throwaway Windows, because it installs and removes Klio.
param([string]$Stoa, [string]$Pictures)
$ErrorActionPreference = 'Stop'
$klio = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\{6034B62A-3B7C-4587-B236-F6A474C7A409}_is1'
. "$PSScriptRoot/window.ps1"

Write-Host 'First start: the app list loads by itself'
$clock = [Diagnostics.Stopwatch]::StartNew()
$process = Start-Process $Stoa -PassThru
$null = $process.Handle
Wait-For 'the window' { Find-Stoa }
Write-Host "shown after about $($clock.ElapsedMilliseconds) ms"
$inside = New-Object Area
[Native]::GetClientRect($window, [ref]$inside) | Out-Null
$outside = New-Object Area
[Native]::GetWindowRect($window, [ref]$outside) | Out-Null
$free = [Windows.Forms.Screen]::PrimaryScreen.WorkingArea
$frame = $outside.Bottom - $outside.Top - $inside.Bottom
$height = [math]::Min(695, $free.Height - $frame)
Write-Host "the window is $($inside.Right) x $($inside.Bottom), with $($free.Height) of free screen height"
Assert ($inside.Right -eq 880 -and $inside.Bottom -eq $height) "the window should be 880 x $height"
Assert ($outside.Top -ge $free.Top -and $outside.Bottom -le $free.Bottom) 'the window is not fully on the screen'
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
