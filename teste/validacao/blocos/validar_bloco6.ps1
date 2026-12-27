param(
    [switch]$SkipRust,
    [switch]$SkipPython
)

$ErrorActionPreference = 'Stop'
$Root = (Resolve-Path (Join-Path $PSScriptRoot '..\..\..')).Path
Set-Location $Root

$VenvPython = Join-Path $Root '.venv-ai\Scripts\python.exe'
if (Test-Path $VenvPython) {
    $Python = $VenvPython
} else {
    $Python = 'python'
}

if (-not $SkipPython) {
    Write-Host '[UGEE] Verificando Python, NumPy, Pillow e PyTorch...'
    & $Python -c "import numpy, PIL, torch; print('Python:', __import__('sys').version.split()[0]); print('NumPy:', numpy.__version__); print('Pillow:', PIL.__version__); print('PyTorch:', torch.__version__); print('CUDA disponível:', torch.cuda.is_available())"
    if ($LASTEXITCODE -ne 0) {
        throw 'Runtime Python incompleto. Execute python\install-ai-cuda-pascal.ps1 (GTX 1050 Ti) ou python\install-ai-cpu.ps1.'
    }

    $env:PYTHONPATH = Join-Path $Root 'python'
    Write-Host '[UGEE] Testes Python...'
    & $Python -m unittest discover -s (Join-Path $Root 'teste\python') -v
    if ($LASTEXITCODE -ne 0) { throw 'A suíte Python do Bloco 6 falhou.' }

    Write-Host '[UGEE] Diagnóstico PyTorch...'
    & $Python -m ugee_ai.cli diagnostics
    if ($LASTEXITCODE -ne 0) { throw 'O diagnóstico Python/PyTorch falhou.' }
}

if (-not $SkipRust) {
    Write-Host '[UGEE] Formatando Rust...'
    cargo fmt --all
    if ($LASTEXITCODE -ne 0) { throw 'cargo fmt falhou.' }

    Write-Host '[UGEE] Testando integração ugee-ai...'
    cargo test -p ugee-ai --all-targets
    if ($LASTEXITCODE -ne 0) { throw 'cargo test -p ugee-ai falhou.' }

    Write-Host '[UGEE] Verificando workspace completo...'
    cargo check --workspace --all-targets
    if ($LASTEXITCODE -ne 0) { throw 'cargo check --workspace falhou.' }

    Write-Host '[UGEE] Testando workspace completo...'
    cargo test --workspace
    if ($LASTEXITCODE -ne 0) { throw 'cargo test --workspace falhou.' }
}

Write-Host '[UGEE] Validação automatizada do Bloco 6 concluída.' -ForegroundColor Green
Write-Host 'Execute também: cargo run -p ugee-ai --example ai_diagnostics'
Write-Host 'E: cargo run -p ugee-ai --example ai_frame_smoke'
