param(
    [string]$SourcePath = '',
    [string]$ExpectedSha256 = '',
    [string]$InstallRoot = (Join-Path $env:LOCALAPPDATA 'UGEE\Runtime'),
    [switch]$AllowDowngrade,
    [switch]$Rollback,
    [switch]$UpdateDesktop
)

$ErrorActionPreference = 'Stop'
# UGEE_COMMON_RESOLVER_V2
$commonScript = Join-Path $PSScriptRoot 'Release.Common.ps1'
if (-not (Test-Path -LiteralPath $commonScript -PathType Leaf)) {
    $commonScript = Join-Path $PSScriptRoot 'scripts\Release.Common.ps1'
}
if (-not (Test-Path -LiteralPath $commonScript -PathType Leaf)) {
    throw 'Release.Common.ps1 não foi encontrado ao lado do instalador nem em scripts/.'
}
. $commonScript
if ($env:OS -ne 'Windows_NT') { throw 'O atualizador PowerShell desta distribuição é destinado ao Windows.' }
$InstallRoot = [IO.Path]::GetFullPath($InstallRoot)
$parent = Split-Path -Parent $InstallRoot
if (-not (Test-Path -LiteralPath $InstallRoot -PathType Container)) { throw "Instalação UGEE não encontrada: $InstallRoot" }

if ($Rollback) {
    $backup = Get-ChildItem -LiteralPath $parent -Directory -Filter 'UGEE.backup.*' -ErrorAction SilentlyContinue |
        Sort-Object LastWriteTimeUtc -Descending | Select-Object -First 1
    if (-not $backup) { throw 'Nenhum backup de atualização disponível para rollback.' }
    $null = Test-UgeeReleasePayload -Root $backup.FullName
    $failedCurrent = Join-Path $parent ('UGEE.failed.' + (Get-Date -Format 'yyyyMMdd-HHmmss-fff') + '.' + [Guid]::NewGuid().ToString('N').Substring(0, 8))
    Move-Item -LiteralPath $InstallRoot -Destination $failedCurrent
    try { Move-Item -LiteralPath $backup.FullName -Destination $InstallRoot }
    catch {
        if ((Test-Path -LiteralPath $failedCurrent) -and -not (Test-Path -LiteralPath $InstallRoot)) { Move-Item -LiteralPath $failedCurrent -Destination $InstallRoot }
        throw
    }
    $restoredManifest = Test-UgeeReleasePayload -Root $InstallRoot
    Write-Host "Rollback aplicado. Versão restaurada: $($restoredManifest.version)" -ForegroundColor Green
    if ($UpdateDesktop) {
        $desktopInstaller = Join-Path $InstallRoot 'Install-UGEE-Desktop.ps1'
        if ($restoredManifest.containsDesktopApp -ne $true -or -not (Test-Path -LiteralPath $desktopInstaller -PathType Leaf)) {
            throw 'O backup restaurado não contém os instaladores desktop MSI/NSIS.'
        }
        & powershell.exe -NoProfile -ExecutionPolicy Bypass -File $desktopInstaller -Silent
        if ($LASTEXITCODE -notin @(0, 3010)) { throw 'Rollback do aplicativo desktop falhou.' }
    }
    return
}

if ([string]::IsNullOrWhiteSpace($SourcePath)) { throw 'Informe -SourcePath com o diretório do release ou o ZIP de atualização.' }
$SourcePath = [IO.Path]::GetFullPath($SourcePath)
$work = Join-Path $parent ('.UGEE-update-' + [Guid]::NewGuid().ToString('N'))
$staging = ''
$sourceRoot = $SourcePath
try {
    if (Test-Path -LiteralPath $SourcePath -PathType Leaf) {
        if ([string]::IsNullOrWhiteSpace($ExpectedSha256)) { throw 'Para atualizar via ZIP, informe -ExpectedSha256 publicado junto ao release.' }
        Expand-UgeeReleaseZip -ZipPath $SourcePath -Destination $work -ExpectedSha256 $ExpectedSha256
        $sourceRoot = $work
    }
    $newManifest = Test-UgeeReleasePayload -Root $sourceRoot
    $currentManifest = Test-UgeeReleasePayload -Root $InstallRoot
    if (-not $AllowDowngrade) {
        $newCore = [version](([string]$newManifest.version -split '[-+]')[0])
        $currentCore = [version](([string]$currentManifest.version -split '[-+]')[0])
        if ($newCore -lt $currentCore) { throw "Downgrade de $($currentManifest.version) para $($newManifest.version) bloqueado. Use -AllowDowngrade explicitamente." }
        if ($newCore -eq $currentCore -and [string]$newManifest.version -eq [string]$currentManifest.version) {
            throw "A versão $($newManifest.version) já está instalada."
        }
    }

    $staging = Join-Path $parent ('.UGEE-staged-' + [Guid]::NewGuid().ToString('N'))
    $null = Copy-UgeeReleasePayload -SourceRoot $sourceRoot -Destination $staging
    $existingAiEnvironment = Join-Path $InstallRoot '.venv-ai'
    if (Test-Path -LiteralPath $existingAiEnvironment -PathType Container) {
        Copy-Item -LiteralPath $existingAiEnvironment -Destination (Join-Path $staging '.venv-ai') -Recurse -Force
    }
    $null = Test-UgeeReleasePayload -Root $staging
    $backup = Join-Path $parent ('UGEE.backup.' + (Get-Date -Format 'yyyyMMdd-HHmmss-fff') + '.' + [Guid]::NewGuid().ToString('N').Substring(0, 8))
    Move-Item -LiteralPath $InstallRoot -Destination $backup
    try {
        Move-Item -LiteralPath $staging -Destination $InstallRoot
        $state = [ordered]@{ product = 'UGEE'; version = $newManifest.version; updatedAtUtc = [DateTime]::UtcNow.ToString('o'); installRoot = $InstallRoot }
        $state | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath (Join-Path $InstallRoot 'install-state.json') -Encoding UTF8
    }
    catch {
        if (Test-Path -LiteralPath $InstallRoot) { Remove-Item -LiteralPath $InstallRoot -Recurse -Force -ErrorAction SilentlyContinue }
        if ((Test-Path -LiteralPath $backup) -and -not (Test-Path -LiteralPath $InstallRoot)) { Move-Item -LiteralPath $backup -Destination $InstallRoot }
        throw
    }
    Write-Host "UGEE Runtime atualizado: $($currentManifest.version) -> $($newManifest.version)" -ForegroundColor Green
    Write-Host "Backup anterior: $backup"
    if ($UpdateDesktop) {
        $desktopInstaller = Join-Path $InstallRoot 'Install-UGEE-Desktop.ps1'
        if ($newManifest.containsDesktopApp -ne $true -or -not (Test-Path -LiteralPath $desktopInstaller -PathType Leaf)) {
            throw 'O novo release não contém os instaladores desktop MSI/NSIS.'
        }
        Write-Warning 'Feche a interface UGEE antes de atualizar o aplicativo desktop.'
        & powershell.exe -NoProfile -ExecutionPolicy Bypass -File $desktopInstaller -Silent
        if ($LASTEXITCODE -notin @(0, 3010)) { throw 'Atualização do aplicativo desktop falhou. O runtime foi atualizado e o backup permanece disponível para rollback.' }
    }
}
finally {
    if (Test-Path -LiteralPath $work) { Remove-Item -LiteralPath $work -Recurse -Force -ErrorAction SilentlyContinue }
    if (-not [string]::IsNullOrWhiteSpace($staging) -and (Test-Path -LiteralPath $staging)) { Remove-Item -LiteralPath $staging -Recurse -Force -ErrorAction SilentlyContinue }
}
