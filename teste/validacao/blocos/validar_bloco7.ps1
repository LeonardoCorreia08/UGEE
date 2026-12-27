$ErrorActionPreference = 'Stop'
$Root = (Resolve-Path (Join-Path $PSScriptRoot '..\..\..')).Path
Set-Location $root

function Invoke-CheckedCargo {
    param([Parameter(Mandatory = $true)][string[]]$CargoArgs)
    Write-Host "[UGEE] cargo $($CargoArgs -join ' ')" -ForegroundColor Cyan
    & cargo @CargoArgs
    if ($LASTEXITCODE -ne 0) {
        throw "Falha em: cargo $($CargoArgs -join ' ')"
    }
}

Invoke-CheckedCargo -CargoArgs @('fmt', '--all')
Invoke-CheckedCargo -CargoArgs @('test', '-p', 'ugee-packages', '--all-targets')
Invoke-CheckedCargo -CargoArgs @('check', '--workspace', '--all-targets')
Invoke-CheckedCargo -CargoArgs @('test', '--workspace')

Write-Host '[UGEE] Validação automatizada do Bloco 7 concluída.' -ForegroundColor Green
