$ErrorActionPreference = 'Stop'
$PythonRoot = Split-Path -Parent $PSScriptRoot
$Venv = Join-Path $PythonRoot '.venv-ai'

Write-Host '[UGEE] Criando ambiente Python isolado para IA (CPU)...'
python -m venv $Venv
$Python = Join-Path $Venv 'Scripts\python.exe'
& $Python -m pip install --upgrade pip
& $Python -m pip install -r (Join-Path $PSScriptRoot 'requirements.txt')
& $Python -m pip install torch --index-url https://download.pytorch.org/whl/cpu
& $Python -m pip install -e $PSScriptRoot
& $Python -m ugee_ai.cli diagnostics
Write-Host '[UGEE] Runtime CPU instalado.' -ForegroundColor Green
