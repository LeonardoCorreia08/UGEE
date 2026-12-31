@echo off
setlocal
chcp 65001 >nul
title UGEE - Desktop

set "UGEE_ROOT=%~dp0"
set "DESKTOP_DIR=%UGEE_ROOT%desktop"
set "UGEE_ROOT_DIR=%UGEE_ROOT%"
set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
set "CARGO_TARGET_DIR=%UGEE_ROOT%teste\target"
set "UGEE_USERDATA_DIR=%UGEE_ROOT%teste\userdata"

echo.
echo  ========================================
echo       UGEE - Universal Game Engine
echo  ========================================
echo.

if not exist "%DESKTOP_DIR%\package.json" (
    echo [ERRO] Nao encontrei desktop\package.json.
    echo Coloque este arquivo BAT na pasta raiz do UGEE.
    goto :fail
)

where node >nul 2>&1
if errorlevel 1 (
    echo [ERRO] Node.js nao foi encontrado no PATH.
    echo Instale o Node.js LTS e abra novamente o terminal.
    goto :fail
)

where npm.cmd >nul 2>&1
if errorlevel 1 (
    echo [ERRO] npm.cmd nao foi encontrado no PATH.
    echo Verifique a instalacao do Node.js.
    goto :fail
)

where cargo >nul 2>&1
if errorlevel 1 (
    echo [ERRO] Cargo nao foi encontrado no PATH.
    echo Instale/configure o toolchain Rust antes de iniciar o UGEE.
    goto :fail
)

pushd "%DESKTOP_DIR%" || goto :fail

if not exist "node_modules" (
    echo [INFO] Dependencias do desktop nao encontradas. Instalando...
    call npm.cmd install
    if errorlevel 1 (
        echo.
        echo [ERRO] Falha ao instalar as dependencias do desktop.
        popd
        goto :fail
    )
)

echo [INFO] Iniciando o desktop UGEE...
echo [INFO] Para encerrar, feche a janela do UGEE ou pressione Ctrl+C aqui.
echo.

call npm.cmd run tauri dev -- --no-watch
set "UGEE_EXIT_CODE=%ERRORLEVEL%"

popd

if not "%UGEE_EXIT_CODE%"=="0" (
    echo.
    echo [ERRO] O UGEE foi encerrado com codigo %UGEE_EXIT_CODE%.
) else (
    echo.
    echo [INFO] O UGEE foi encerrado.
)

echo.
pause
exit /b %UGEE_EXIT_CODE%

:fail
echo.
pause
exit /b 1
