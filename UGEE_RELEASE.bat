@echo off
setlocal EnableExtensions
chcp 65001 >nul
title UGEE - Compilação de distribuição

set "UGEE_ROOT=%~dp0"
set "DESKTOP_DIR=%UGEE_ROOT%desktop"

echo.
echo ============================================
echo          UGEE - GERAR INSTALADORES
echo ============================================
echo.

if not exist "%DESKTOP_DIR%\package.json" (
  echo [ERRO] Pasta desktop não encontrada: "%DESKTOP_DIR%"
  pause
  exit /b 1
)

where node >nul 2>nul
if errorlevel 1 (
  echo [ERRO] Node.js não encontrado no PATH.
  pause
  exit /b 1
)

where npm.cmd >nul 2>nul
if errorlevel 1 (
  echo [ERRO] npm.cmd não encontrado no PATH.
  pause
  exit /b 1
)

where cargo >nul 2>nul
if errorlevel 1 (
  echo [ERRO] Rust/Cargo não encontrado no PATH.
  pause
  exit /b 1
)

pushd "%DESKTOP_DIR%"

if not exist "node_modules" (
  echo [1/2] Instalando dependências do desktop...
  call npm.cmd install
  if errorlevel 1 goto :failed
) else (
  echo [1/2] Dependências npm já instaladas.
)

echo.
echo [2/2] Compilando UGEE e gerando instaladores MSI/NSIS...
call npm.cmd run tauri build
if errorlevel 1 goto :failed

echo.
echo [OK] Compilação concluída.
echo Os instaladores devem estar em:
echo %DESKTOP_DIR%\src-tauri\target\release\bundle
popd
explorer "%DESKTOP_DIR%\src-tauri\target\release\bundle"
pause
exit /b 0

:failed
echo.
echo [ERRO] A compilação falhou. Consulte as últimas mensagens acima.
popd
pause
exit /b 1
