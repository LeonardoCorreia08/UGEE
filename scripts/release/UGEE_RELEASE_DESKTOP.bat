@echo off
setlocal EnableExtensions
chcp 65001 >nul
title UGEE - Release completo desktop
set "ROOT=%~dp0..\..\"
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%ROOT%scripts\Build-UGEE-Release.ps1" -BuildDesktop %*
if errorlevel 1 (
  echo.
  echo [ERRO] A geracao do release desktop UGEE falhou.
  pause
  exit /b 1
)
echo.
echo [OK] Release UGEE com MSI e NSIS gerado em artifacts\release.
pause
exit /b 0
