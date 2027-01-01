# Runs stoactl against the live catalog and real releases: test-stoactl.ps1 <stoactl.exe>
# Only for a throwaway Windows, because it installs and removes every app except Stoa. Needs gh.
param([string]$Stoactl)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
$uninstall = 'Software\Microsoft\Windows\CurrentVersion\Uninstall'
$settings = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Internet Settings'

function Expect([int]$Code, [string[]]$Arguments) {
    Write-Host "> stoactl $Arguments"
    & $Stoactl @Arguments | Out-Host
    if ($LASTEXITCODE -ne $Code) { throw "'stoactl $Arguments' ended with $LASTEXITCODE, expected $Code" }
}

function Get-App($Id) {
    $list = & $Stoactl list --json | ConvertFrom-Json
    $list.apps | Where-Object id -eq $Id
}

function Assert-State($Id, $State) {
    $found = (Get-App $Id).state
    if ($found -ne $State) { throw "$Id is '$found', expected '$State'" }
}

function Assert-Tasks($App, $Expected, $Root = 'HKCU') {
    $entry = Get-ItemProperty -LiteralPath "${Root}:\$uninstall\$($App.windows.app_id)_is1"
    $selected = (@("$($entry.'Inno Setup: Selected Tasks')" -split ',') | Where-Object { $_ } | Sort-Object) -join ','
    $wanted = (@($Expected) | Where-Object { $_ } | Sort-Object) -join ','
    if ($selected -ne $wanted) { throw "$($App.id) has choices '$selected', expected '$wanted'" }
}

function Install-Old($App, $Tag, $Pattern, $Scope, $Tasks) {
    $folder = Join-Path $env:RUNNER_TEMP "old-$($App.id)-$Tag"
    gh release download $Tag --repo $App.repo --pattern $Pattern --dir $folder --clobber
    $setup = (Get-ChildItem $folder)[0].FullName
    $process = Start-Process $setup -PassThru -ArgumentList '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', $Scope, "/TASKS=`"$Tasks`""
    if (-not $process.WaitForExit(120000) -or $process.ExitCode -ne 0) { throw "could not install the old $($App.id)" }
}

function Wait-Running($Name) {
    for ($i = 0; $i -lt 40; $i++) {
        if (Get-Process $Name -ErrorAction SilentlyContinue) { return }
        Start-Sleep -Milliseconds 250
    }
    throw "$Name is not running"
}

Expect 0 @('check')
Expect 0 @('list')
$lines = [IO.File]::ReadAllLines("$env:LOCALAPPDATA\stoa\catalog.v1")
$apps = ($lines[4..($lines.Count - 1)] -join "`n" | ConvertFrom-Json).apps | Where-Object { $_.windows -and $_.id -ne 'stoa' }
$byId = @{}
$apps | ForEach-Object { $byId[$_.id] = $_ }

Write-Host '## first install, then uninstall'
Expect 64 @('install', 'klio', '--choices', 'nonsense', '--yes')
foreach ($app in $apps) {
    Assert-State $app.id 'not-installed'
    Expect 2 @('update', $app.id, '--yes')
    Expect 0 @('install', $app.id, '--yes')
    Expect 2 @('install', $app.id, '--yes')
    Assert-State $app.id 'current'
    Assert-Tasks $app @($app.windows.tasks | Where-Object default | ForEach-Object id)
    if (-not (Test-Path (Get-App $app.id).path)) { throw "$($app.id) has no program" }
    New-Item -Force -ItemType Directory "$env:APPDATA\$($app.id)" | Out-Null
    Set-Content "$env:APPDATA\$($app.id)\test-settings" 'mine'
    Expect 0 @('uninstall', $app.id, '--yes')
    Expect 2 @('uninstall', $app.id, '--yes')
    if ((Get-Content "$env:APPDATA\$($app.id)\test-settings") -ne 'mine') { throw "$($app.id) lost its settings" }
}

Write-Host '## choices'
Expect 0 @('install', 'klio', '--choices', 'none', '--yes')
Assert-Tasks $byId.klio @()
Expect 0 @('uninstall', 'klio', '--yes')
Expect 0 @('install', 'klio', '--choices', 'desktopicon,openwith', '--yes')
Assert-Tasks $byId.klio @('desktopicon', 'openwith')
Expect 0 @('uninstall', 'klio', '--yes')

Write-Host '## updating older versions, some with their former name'
Install-Old $byId.klio 'v0.1.2' 'kadex-*-setup.exe' '/CURRENTUSER' 'desktopicon'
Install-Old $byId.argus 'v0.1.3' 'kapix-*-setup.exe' '/CURRENTUSER' 'desktopicon'
Install-Old $byId.iris 'v0.2.1' 'kalux-*-setup.exe' '/CURRENTUSER' 'desktopicon'
Install-Old $byId.rhea 'v0.3.0' '*-setup.exe' '/CURRENTUSER' 'desktopicon'
Install-Old $byId.lyra 'v0.1.5' '*-setup.exe' '/CURRENTUSER' 'desktopicon'
Install-Old $byId.golem 'v0.3.0' '*-setup.exe' '/ALLUSERS' 'desktopicon'
$old = 'klio', 'argus', 'iris', 'rhea', 'lyra', 'golem'
$old | ForEach-Object { Assert-State $_ 'update-available' }
Expect 0 @('update', '--all', '--yes')
Expect 2 @('update', '--yes')
foreach ($id in $old) {
    Assert-State $id 'current'
    if (-not (Test-Path (Get-App $id).path)) { throw "$id has no program" }
    Assert-Tasks $byId[$id] @('desktopicon') $(if ($id -eq 'golem') { 'HKLM' } else { 'HKCU' })
}
foreach ($id in $old) { Expect 0 @('uninstall', $id, '--yes') }

Write-Host '## running apps'
Install-Old $byId.klio 'v0.1.4' '*-setup.exe' '/CURRENTUSER' ''
Expect 0 @('open', 'klio')
Wait-Running 'klio'
$first = (Get-Process klio).Id
Expect 1 @('update', 'klio', '--yes')
Assert-State 'klio' 'update-available'
Expect 0 @('update', 'klio', '--yes', '--close-running')
Assert-State 'klio' 'current'
Wait-Running 'klio'
if ((Get-Process klio).Id -eq $first) { throw 'klio was not restarted' }
Expect 1 @('uninstall', 'klio', '--yes')
Expect 0 @('uninstall', 'klio', '--yes', '--close-running')
if (Get-Process klio -ErrorAction SilentlyContinue) { throw 'klio is still running' }

Write-Host '## running apps that Stoa cannot close: Golem 0.3.0 has no quit command, Iris never has'
Install-Old $byId.golem 'v0.3.0' '*-setup.exe' '/CURRENTUSER' ''
Expect 0 @('open', 'golem')
Wait-Running 'golem'
Expect 1 @('update', 'golem', '--yes', '--close-running')
Assert-State 'golem' 'update-available'
Stop-Process -Name golem -Force
Start-Sleep 1
Expect 0 @('uninstall', 'golem', '--yes')
Expect 0 @('install', 'iris', '--yes')
Expect 0 @('open', 'iris')
Wait-Running 'iris'
Expect 1 @('uninstall', 'iris', '--yes', '--close-running')
Assert-State 'iris' 'current'
Stop-Process -Name iris -Force
Start-Sleep 1
Expect 0 @('uninstall', 'iris', '--yes')

Write-Host '## another Stoa at work'
$lock = [IO.File]::Open("$env:LOCALAPPDATA\stoa\lock", 'Open', 'ReadWrite', 'ReadWrite')
$lock.Lock(0, 1)
Expect 1 @('install', 'klio', '--yes')
$lock.Dispose()

Write-Host '## no network'
Set-ItemProperty $settings ProxyServer '127.0.0.1:9'
Set-ItemProperty $settings ProxyEnable 1
Expect 3 @('check')
Expect 3 @('install', 'klio', '--yes')
Expect 0 @('list')
Set-ItemProperty $settings ProxyEnable 0

$apps | ForEach-Object { Assert-State $_.id 'not-installed' }
if (Test-Path "$env:LOCALAPPDATA\stoa\downloads") { throw 'downloads were left behind' }
$logs = @(Get-ChildItem "$env:LOCALAPPDATA\stoa\logs").Count
if ($logs -ne 10) { throw "$logs logs are kept, expected 10" }
Write-Host "PASSED: $(@($apps).Count) apps"
