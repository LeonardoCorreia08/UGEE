param(
    [string]$OutputPath = '.\teste\artefatos\performance\baseline.json',
    [switch]$SkipTests
)

$ErrorActionPreference = 'Stop'
$root = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
Set-Location $root
$results = @()

function Measure-UgeeCommand {
    param([string]$Name, [scriptblock]$Command)
    Write-Host "[UGEE] Medindo: $Name" -ForegroundColor Cyan
    $watch = [Diagnostics.Stopwatch]::StartNew()
    & $Command
    $exitCode = $LASTEXITCODE
    $watch.Stop()
    $resultsLocal = [ordered]@{ name = $Name; elapsedMilliseconds = $watch.ElapsedMilliseconds; exitCode = $exitCode }
    $script:results += [pscustomobject]$resultsLocal
    if ($exitCode -ne 0) { throw "Comando '$Name' falhou com código $exitCode." }
}

Measure-UgeeCommand 'cargo-check-workspace' { cargo check --workspace --all-targets }
if (-not $SkipTests) { Measure-UgeeCommand 'cargo-test-workspace' { cargo test --workspace } }

$desktopRoot = Join-Path $root 'desktop'
if (Test-Path -LiteralPath (Join-Path $desktopRoot 'package.json')) {
    if (-not (Test-Path -LiteralPath (Join-Path $desktopRoot 'node_modules') -PathType Container)) {
        throw 'Dependências desktop não encontradas. Execute .\teste\validacao\blocos\validar_bloco8.ps1 antes do baseline de desempenho.'
    }
    Push-Location $desktopRoot
    try {
        Measure-UgeeCommand 'desktop-vite-build' { npm run build }
        Measure-UgeeCommand 'desktop-tauri-cargo-check' { cargo check --manifest-path .\src-tauri\Cargo.toml --all-targets }
    }
    finally { Pop-Location }
}

$report = [ordered]@{
    product = 'UGEE'
    measuredAtUtc = [DateTime]::UtcNow.ToString('o')
    os = [System.Environment]::OSVersion.VersionString
    processorCount = [Environment]::ProcessorCount
    results = $results
    note = 'Medições de baseline; compare apenas em máquinas e condições equivalentes.'
}
$fullOutput = [IO.Path]::GetFullPath($OutputPath)
New-Item -ItemType Directory -Path (Split-Path -Parent $fullOutput) -Force | Out-Null
$report | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath $fullOutput -Encoding UTF8
Write-Host "[UGEE] Baseline salvo em $fullOutput" -ForegroundColor Green
