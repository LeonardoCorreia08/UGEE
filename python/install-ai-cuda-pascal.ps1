$ErrorActionPreference = 'Stop'
$PythonRoot = Split-Path -Parent $PSScriptRoot
$Venv = Join-Path $PythonRoot '.venv-ai'

Write-Host '[UGEE] Criando ambiente Python isolado para NVIDIA Pascal/CUDA 12.6...'
python -m venv $Venv
$Python = Join-Path $Venv 'Scripts\python.exe'
& $Python -m pip install --upgrade pip
& $Python -m pip install -r (Join-Path $PSScriptRoot 'requirements.txt')
# A GTX 1050 Ti usa arquitetura Pascal (compute capability 6.1).
# O PyTorch 2.14.0 é a última versão com wheels CUDA 12.6 pré-compilados
# para Pascal; PyTorch 2.15+ não publica mais esses wheels.
& $Python -m pip install 'torch==2.14.0' --index-url https://download.pytorch.org/whl/cu126
& $Python -m pip install -e $PSScriptRoot
& $Python -m ugee_ai.cli diagnostics
Write-Host '[UGEE] Runtime PyTorch CUDA 12.6 instalado. Confirme cuda_available=true no diagnóstico.' -ForegroundColor Green
