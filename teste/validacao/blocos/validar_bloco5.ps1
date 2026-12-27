param(
    [switch]$TestarGPU
)
$ErrorActionPreference = "Stop"
$Root = (Resolve-Path (Join-Path $PSScriptRoot '..\..\..')).Path
Set-Location $Root

Write-Host "[UGEE] Formatando workspace..." -ForegroundColor Cyan
cargo fmt --all
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Host "[UGEE] Verificando todos os crates e exemplos..." -ForegroundColor Cyan
cargo check --workspace --all-targets
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Host "[UGEE] Testando ugee-renderer..." -ForegroundColor Cyan
cargo test -p ugee-renderer
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Host "[UGEE] Testando workspace completo..." -ForegroundColor Cyan
cargo test --workspace
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

if ($TestarGPU) {
    Write-Host "[UGEE] Diagnóstico do adaptador GPU..." -ForegroundColor Cyan
    cargo run -p ugee-renderer --example gpu_diagnostics
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

    Write-Host "[UGEE] Renderização offscreen..." -ForegroundColor Cyan
    cargo run -p ugee-renderer --example render_smoke
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
}

Write-Host "[UGEE] Validação de compilação e testes concluída." -ForegroundColor Green
if (-not $TestarGPU) { Write-Host "Execute novamente com -TestarGPU para validar a GPU física." -ForegroundColor Yellow }
