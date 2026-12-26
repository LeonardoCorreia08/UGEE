$ErrorActionPreference = 'Stop'

$repositoryRoot = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
Push-Location $repositoryRoot
try {
    Write-Host '[UGEE] Aplicando formatacao Rust...'
    cargo fmt --all
    if ($LASTEXITCODE -ne 0) { throw 'cargo fmt --all falhou.' }

    Write-Host '[UGEE] Confirmando formatacao Rust...'
    cargo fmt --all -- --check
    if ($LASTEXITCODE -ne 0) { throw 'A verificacao de formatacao Rust falhou.' }

    Write-Host '[UGEE] Verificando compilacao de todo o workspace...'
    cargo check --workspace
    if ($LASTEXITCODE -ne 0) { throw 'cargo check --workspace falhou.' }

    Write-Host '[UGEE] Executando testes unitarios e sinteticos de todo o workspace...'
    cargo test --workspace
    if ($LASTEXITCODE -ne 0) { throw 'cargo test --workspace falhou.' }

    Write-Host '[UGEE] Compilando todo o workspace...'
    cargo build --workspace
    if ($LASTEXITCODE -ne 0) { throw 'cargo build --workspace falhou.' }

    Write-Host '[UGEE] Verificacoes concluidas.' -ForegroundColor Green
}
finally {
    Pop-Location
}
