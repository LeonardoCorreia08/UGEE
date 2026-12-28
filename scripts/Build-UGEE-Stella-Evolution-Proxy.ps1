[CmdletBinding()]
param(
    [string]$Root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path,
    [switch]$Force
)
$ErrorActionPreference = 'Stop'
$Root = (Resolve-Path -LiteralPath $Root).Path
$Source = Join-Path $Root 'emuladores\atari2600\live-proxy\ugee_stella_proxy.cpp'
$Include = Join-Path $Root 'emuladores\atari2600\live-proxy'
$Stella = Join-Path $Root 'RetroArch\cores\stella_libretro.dll'
$CoreDirectory = Join-Path $Root 'RetroArch\cores'
$Destination = Join-Path $CoreDirectory 'ugee_stella_evolution_libretro.dll'

foreach ($path in @($Source, (Join-Path $Include 'libretro_min.h'), $Stella)) {
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) {
        throw "Arquivo necessário não encontrado: $path"
    }
}
if (-not $Force -and (Test-Path -LiteralPath $Destination -PathType Leaf)) {
    $builtAt = (Get-Item -LiteralPath $Destination).LastWriteTimeUtc
    $sourceAt = (Get-Item -LiteralPath $Source).LastWriteTimeUtc
    $headerAt = (Get-Item -LiteralPath (Join-Path $Include 'libretro_min.h')).LastWriteTimeUtc
    $buildScriptAt = (Get-Item -LiteralPath $PSCommandPath).LastWriteTimeUtc
    if ($builtAt -ge $sourceAt -and $builtAt -ge $headerAt -and $builtAt -ge $buildScriptAt) {
        Write-Host "Ponte Libretro já está atualizada: $Destination" -ForegroundColor Green
        return
    }
}
New-Item -ItemType Directory -Force -Path $CoreDirectory | Out-Null

$BuildDirectory = Join-Path $env:TEMP ("ugee-stella-proxy-build-" + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force -Path $BuildDirectory | Out-Null
$TemporaryDll = Join-Path $BuildDirectory 'ugee_stella_evolution_libretro.dll'
$CommandFile = Join-Path $BuildDirectory 'build-proxy.cmd'

try {
    $cl = Get-Command 'cl.exe' -ErrorAction SilentlyContinue
    $vsDevCmd = $null
    if (-not $cl -or -not $env:VCToolsInstallDir -or -not $env:WindowsSdkDir) {
        $programFilesX86 = [Environment]::GetEnvironmentVariable('ProgramFiles(x86)')
        $programFiles = [Environment]::GetEnvironmentVariable('ProgramFiles')
        $vswhereCandidates = @()
        if ($programFilesX86) { $vswhereCandidates += (Join-Path $programFilesX86 'Microsoft Visual Studio\Installer\vswhere.exe') }
        if ($programFiles) { $vswhereCandidates += (Join-Path $programFiles 'Microsoft Visual Studio\Installer\vswhere.exe') }
        $vswhere = $vswhereCandidates | Where-Object { Test-Path -LiteralPath $_ -PathType Leaf } | Select-Object -First 1
        if (-not $vswhere) { throw 'Não encontrei vswhere.exe. Instale/repere o Visual Studio Build Tools com o componente C++ x64.' }
        $vsInstall = & $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
        if (-not $vsInstall) { throw 'Visual Studio Build Tools foi localizado, mas o compilador C++ x64 não está instalado.' }
        $vsDevCmd = Join-Path $vsInstall 'Common7\Tools\VsDevCmd.bat'
        if (-not (Test-Path -LiteralPath $vsDevCmd -PathType Leaf)) { throw "VsDevCmd.bat não encontrado: $vsDevCmd" }
    }

    $lines = @('@echo off', 'setlocal')
    if ($vsDevCmd) { $lines += "call `"$vsDevCmd`" -arch=x64 -host_arch=x64"; $lines += 'if errorlevel 1 exit /b %errorlevel%' }
    $lines += "cd /d `"$BuildDirectory`""
    $lines += "cl.exe /nologo /std:c++17 /O2 /EHsc /MT /LD /I`"$Include`" `"$Source`" /link /MACHINE:X64 /OUT:`"$TemporaryDll`""
    $lines += 'exit /b %errorlevel%'
    [IO.File]::WriteAllLines($CommandFile, $lines, [Text.Encoding]::ASCII)

    $comspec = [Environment]::GetEnvironmentVariable('ComSpec')
    if (-not $comspec) { $comspec = 'cmd.exe' }
    & $comspec /d /c "`"$CommandFile`""
    if ($LASTEXITCODE -ne 0) { throw "Compilação da ponte Libretro falhou (código $LASTEXITCODE). Nenhum core existente foi substituído." }
    if (-not (Test-Path -LiteralPath $TemporaryDll -PathType Leaf)) { throw 'O compilador terminou sem criar a DLL esperada.' }
    $built = Get-Item -LiteralPath $TemporaryDll
    if ($built.Length -lt 50000) { throw "A DLL produzida parece incompleta ($($built.Length) bytes)." }

    if (Test-Path -LiteralPath $Destination -PathType Leaf) {
        $backup = "$Destination.before-evolution.bak"
        if (-not (Test-Path -LiteralPath $backup)) { Copy-Item -LiteralPath $Destination -Destination $backup }
    }
    Copy-Item -LiteralPath $TemporaryDll -Destination $Destination -Force
    Write-Host "Ponte Libretro compilada: $Destination" -ForegroundColor Green
    Write-Host "Stella original preservado: $Stella"
    Write-Host 'Nenhum build Tauri/npm foi executado.'
}
finally {
    if (Test-Path -LiteralPath $BuildDirectory) { Remove-Item -LiteralPath $BuildDirectory -Recurse -Force -ErrorAction SilentlyContinue }
}
