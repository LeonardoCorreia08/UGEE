param(
    [string]$OutputPath = ''
)

$ErrorActionPreference = 'Stop'
$root = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$os = Get-CimInstance Win32_OperatingSystem
$cpu = Get-CimInstance Win32_Processor | Select-Object -First 1
$computer = Get-CimInstance Win32_ComputerSystem
$gpus = @(Get-CimInstance Win32_VideoController | ForEach-Object {
    [ordered]@{
        name = $_.Name
        driverVersion = $_.DriverVersion
        driverDate = $_.DriverDate
        adapterRamBytes = $_.AdapterRAM
        videoMode = $_.VideoModeDescription
    }
})

$cargoVersion = $null
if (Get-Command cargo -ErrorAction SilentlyContinue) { $cargoVersion = (& cargo --version 2>&1 | Out-String).Trim() }
$rustVersion = $null
if (Get-Command rustc -ErrorAction SilentlyContinue) { $rustVersion = (& rustc --version 2>&1 | Out-String).Trim() }
$pythonCommand = Get-Command python -ErrorAction SilentlyContinue
$pythonVersion = $null
$torchDiagnostics = $null
$nodeCommand = Get-Command node -ErrorAction SilentlyContinue
$nodeVersion = if ($nodeCommand) { (& node --version 2>&1 | Out-String).Trim() } else { $null }
$npmCommand = Get-Command npm -ErrorAction SilentlyContinue
$npmVersion = if ($npmCommand) { (& npm --version 2>&1 | Out-String).Trim() } else { $null }
$desktopVersion = $null
$tauriConfig = Join-Path $root 'desktop\src-tauri\tauri.conf.json'
if (Test-Path -LiteralPath $tauriConfig) {
    try { $desktopVersion = (Get-Content -LiteralPath $tauriConfig -Raw -Encoding UTF8 | ConvertFrom-Json).version } catch { $desktopVersion = $null }
}
if ($pythonCommand) {
    $pythonVersion = (& python --version 2>&1 | Out-String).Trim()
    $venvPython = Join-Path $root '.venv-ai\Scripts\python.exe'
    if (Test-Path -LiteralPath $venvPython) { $pythonExe = $venvPython } else { $pythonExe = $pythonCommand.Source }
    $env:PYTHONPATH = Join-Path $root 'python'
    $diag = & $pythonExe -m ugee_ai.cli diagnostics 2>$null
    if ($LASTEXITCODE -eq 0) {
        try { $torchDiagnostics = ($diag -join "`n") | ConvertFrom-Json } catch { $torchDiagnostics = $null }
    }
}

$report = [ordered]@{
    product = 'UGEE'
    collectedAtUtc = [DateTime]::UtcNow.ToString('o')
    operatingSystem = [ordered]@{ caption = $os.Caption; version = $os.Version; build = $os.BuildNumber; architecture = $os.OSArchitecture }
    hardware = [ordered]@{ cpu = $cpu.Name; logicalProcessors = $cpu.NumberOfLogicalProcessors; physicalMemoryBytes = [int64]$computer.TotalPhysicalMemory; gpus = $gpus }
    toolchain = [ordered]@{ cargo = $cargoVersion; rustc = $rustVersion; python = $pythonVersion; node = $nodeVersion; npm = $npmVersion; desktopVersion = $desktopVersion }
    pytorch = $torchDiagnostics
    policy = 'GPU compatível é usada para aceleração; CPU permanece como fallback funcional.'
}
$json = $report | ConvertTo-Json -Depth 8
Write-Output $json
if (-not [string]::IsNullOrWhiteSpace($OutputPath)) {
    $absolute = [IO.Path]::GetFullPath($OutputPath)
    $parent = Split-Path -Parent $absolute
    if ($parent) { New-Item -ItemType Directory -Path $parent -Force | Out-Null }
    Set-Content -LiteralPath $absolute -Value $json -Encoding UTF8
    Write-Host "[UGEE] Diagnóstico salvo em $absolute" -ForegroundColor Green
}
