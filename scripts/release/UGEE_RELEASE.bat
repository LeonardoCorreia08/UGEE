@echo off
setlocal EnableExtensions
chcp 65001 >nul
title UGEE - Gerar distribuição
set "ROOT=%~dp0..\..\"
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%ROOT%scripts\Build-UGEE-Release.ps1" %*
if errorlevel 1 (
  echo.
  echo [ERRO] A geração da distribuição falhou.
  pause
  exit /b 1
)
echo.
echo [OK] Distribuição UGEE gerada em artifacts\release.
pause
exit /b 0
