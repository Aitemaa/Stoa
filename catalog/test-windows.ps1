# Installs, checks and removes every app the way Stoa will: test-windows.ps1 <catalog.json> <releases-dir>
param([string]$Catalog, [string]$Releases)
$ErrorActionPreference = 'Stop'
$script:failed = $false

function Fail($Message) {
    Write-Host "::error::$Message"
    $script:failed = $true
}

function Invoke-Setup($Path, $Arguments) {
    $process = Start-Process -FilePath $Path -ArgumentList $Arguments -PassThru
    if (-not $process.WaitForExit(120000)) {
        $process.Kill()
        throw "timed out"
    }
    if ($process.ExitCode -ne 0) { throw "exit code $($process.ExitCode)" }
}

function Get-Entry($App) {
    $key = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\$($App.windows.app_id)_is1"
    Get-ItemProperty -LiteralPath $key -ErrorAction SilentlyContinue
}

function Test-Install($App, $Setup, $Extra, $Expected) {
    Invoke-Setup $Setup (@('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/CURRENTUSER') + $Extra)
    $entry = Get-Entry $App
    if (-not $entry) { throw "no uninstall entry for $($App.windows.app_id)" }
    if ($entry.DisplayVersion -ne $App.version) { throw "Windows shows version $($entry.DisplayVersion)" }
    if (-not (Test-Path (Join-Path $entry.InstallLocation $App.windows.exe))) { throw "$($App.windows.exe) is missing" }
    $selected = (@("$($entry.'Inno Setup: Selected Tasks')" -split ',') | Where-Object { $_ } | Sort-Object) -join ','
    $wanted = (@($Expected) | Where-Object { $_ } | Sort-Object) -join ','
    if ($selected -ne $wanted) { throw "installer choices were '$selected', the catalog says '$wanted'" }

    if ($entry.QuietUninstallString -notmatch '^"([^"]+)"\s*(.*)$') { throw 'no quiet uninstall command' }
    Invoke-Setup $Matches[1] @($Matches[2], '/SUPPRESSMSGBOXES', '/NORESTART')
    for ($i = 0; $i -lt 40 -and (Get-Entry $App); $i++) { Start-Sleep -Milliseconds 250 }
    if (Get-Entry $App) { throw 'still listed after uninstalling' }
}

foreach ($app in (Get-Content -Raw $Catalog | ConvertFrom-Json).apps) {
    if (-not $app.windows) { continue }
    try {
        $setup = Join-Path (Join-Path $Releases $app.id) (Split-Path -Leaf $app.windows.url)
        $hash = (Get-FileHash -Algorithm SHA256 $setup).Hash.ToLower()
        if ($hash -ne $app.windows.sha256) { throw 'wrong checksum' }
        $all = @($app.windows.tasks | ForEach-Object { $_.id })
        $defaults = @($app.windows.tasks | Where-Object { $_.default } | ForEach-Object { $_.id })
        Test-Install $app $setup @() $defaults
        Test-Install $app $setup @("/TASKS=`"$($all -join ',')`"") $all
        Write-Host "ok: $($app.id) $($app.version)"
    } catch {
        Fail "$($app.id): $_"
    }
}
if ($script:failed) { exit 1 }
