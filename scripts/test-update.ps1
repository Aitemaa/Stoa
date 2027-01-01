# An installed Stoa updates itself: test-update.ps1 <folder with the old setup and zip> <folder with the new setup> <pictures>
# Both are built with the test-catalog feature. Only for a throwaway Windows.
param([string]$OldFolder, [string]$Catalog, [string]$Pictures)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/window.ps1"

$id = ((Get-Content -Raw "$PSScriptRoot/../catalog/suite.json" | ConvertFrom-Json).apps | Where-Object id -eq 'stoa').windows.app_id
$entry = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\${id}_is1"
$folder = "$env:LOCALAPPDATA\Programs\Stoa Hub"
$env:STOA_TEST_CATALOG = (Resolve-Path $Catalog).Path
$oldSetup = (Resolve-Path "$OldFolder/stoa-*-setup.exe").Path
$newSetup = (Resolve-Path "$Catalog/stoa-*-setup.exe").Path
$old = (Split-Path -Leaf $oldSetup).Split('-')[1]
$new = (Split-Path -Leaf $newSetup).Split('-')[1]
Assert ($old -ne $new) "both are version $old"

function Install-Old {
    $setup = Start-Process $oldSetup '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/CURRENTUSER' -PassThru -Wait
    Assert ($setup.ExitCode -eq 0) "the installer ended with $($setup.ExitCode)"
    Assert (Test-Version $old) "the installer didn't install $old"
}

function Test-Version([string]$Version) {
    $shown = (Get-ItemProperty -LiteralPath $entry -ErrorAction SilentlyContinue).DisplayVersion
    if ($shown -ne $Version) { return $false }
    try { (& "$folder\stoactl.exe" --version) -eq "stoactl $Version" } catch { $false }
}

function Get-Stoa { Get-Process stoa -ErrorAction SilentlyContinue }

function Open-Stoa([string]$Program) {
    Start-Process $Program
    Wait-For 'the window' { Find-Stoa }
    Start-Sleep 1
}

function Close-Stoa {
    Send-Keys Esc
    Wait-For 'Stoa to close' { -not (Get-Stoa) }
}

Write-Host "The installer puts Stoa $old in the user's folder"
Install-Old
$path = [Environment]::GetEnvironmentVariable('Path', 'User')
Assert ($path.Split(';') -contains $folder) "stoactl is not on PATH: $path"
Assert (-not (Get-Stoa)) 'the silent installer opened Stoa'

Write-Host "The window updates Stoa and opens again as $new"
Open-Stoa "$folder\stoa.exe"
$first = (Get-Stoa).Id
Save-Picture '1-available'
Send-Keys Tab, Tab, Tab, Enter
Wait-For 'the old Stoa to close' { -not (Get-Process -Id $first -ErrorAction SilentlyContinue) }
Wait-For 'the update' { Test-Version $new }
Wait-For 'the new window' { Find-Stoa }
Start-Sleep 1
Save-Picture '2-updated'
Close-Stoa

Write-Host 'A damaged download changes nothing'
Install-Old
$good = [IO.File]::ReadAllBytes($newSetup)
$bad = $good.Clone()
$bad[5000] = $bad[5000] -bxor 1
[IO.File]::WriteAllBytes($newSetup, $bad)
& "$folder\stoactl.exe" update stoa --yes
Assert ($LASTEXITCODE -eq 4) "a damaged update ended with $LASTEXITCODE"
Assert (Test-Version $old) 'a damaged update changed Stoa'
[IO.File]::WriteAllBytes($newSetup, $good)

Write-Host 'If the installer fails, the old Stoa comes back and says so'
Open-Stoa "$folder\stoa.exe"
$first = (Get-Stoa).Id
$lock = [IO.File]::Open("$folder\stoactl.exe", 'Open', 'Read', 'Read')
Send-Keys Tab, Tab, Tab, Enter
Wait-For 'the old Stoa to close' { -not (Get-Process -Id $first -ErrorAction SilentlyContinue) }
Start-Sleep 25
Wait-For 'Stoa to come back' { Find-Stoa }
$lock.Close()
Assert (Test-Version $old) 'a failed update changed Stoa'
Start-Sleep 1
Save-Picture '3-failed'

Write-Host 'stoactl waits until the window is closed, then updates Stoa without opening it'
& "$folder\stoactl.exe" update stoa --yes
Assert ($LASTEXITCODE -eq 1) "updating while the window is open ended with $LASTEXITCODE"
Close-Stoa
& "$folder\stoactl.exe" update stoa --yes
Assert ($LASTEXITCODE -eq 0) "stoactl ended with $LASTEXITCODE"
Wait-For 'the update' { Test-Version $new }
Assert (-not (Get-Stoa)) 'updating with stoactl opened the window'
& "$folder\stoactl.exe" list

Write-Host "The zip says it can't update itself"
$unpacked = Join-Path ([IO.Path]::GetTempPath()) 'stoa-zip'
Expand-Archive -Force (Resolve-Path "$OldFolder/stoa-*.zip").Path $unpacked
& "$unpacked\stoactl.exe" update stoa --yes
Assert ($LASTEXITCODE -eq 1) "updating the zip ended with $LASTEXITCODE"
Open-Stoa "$unpacked\stoa.exe"
Save-Picture '4-zip'
Close-Stoa

Write-Host 'Uninstalling leaves nothing behind'
Wait-For 'the installer to end' { -not (Get-Process setup, setup.tmp -ErrorAction SilentlyContinue) }
Start-Process "$folder\unins000.exe" '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART' -Wait
Wait-For 'the folder to be gone' { -not (Test-Path $folder) -and -not (Test-Path $entry) }
$path = [Environment]::GetEnvironmentVariable('Path', 'User')
Assert (-not ("$path".Split(';') -contains $folder)) "PATH still has Stoa: $path"
Write-Host 'All update checks passed.'
exit 0
