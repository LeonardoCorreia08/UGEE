param(
    [string]$SourceRoot = $PSScriptRoot,
    [string]$InstallRoot = (Join-Path $env:LOCALAPPDATA 'UGEE\Runtime'),
    [switch]$Force,
    [switch]$NoRegistry,
    [ValidateSet('None', 'CPU', 'NvidiaPascal')][string]$AiRuntime = 'None'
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

if ($env:OS -ne 'Windows_NT') { throw 'O instalador PowerShell desta distribuição é destinado ao Windows.' }
$SourceRoot = [IO.Path]::GetFullPath($SourceRoot)
$InstallRoot = [IO.Path]::GetFullPath($InstallRoot)
$manifest = Test-UgeeReleasePayload -Root $SourceRoot
$parent = Split-Path -Parent $InstallRoot
New-Item -ItemType Directory -Path $parent -Force | Out-Null

if ((Test-Path -LiteralPath $InstallRoot) -and -not $Force) {
    throw "UGEE já está instalado em $InstallRoot. Use -Force para substituir a instalação."
}

$token = [Guid]::NewGuid().ToString('N')
$staging = Join-Path $parent ('.UGEE-install-' + $token)
$backup = Join-Path $parent ('UGEE.backup.' + (Get-Date -Format 'yyyyMMdd-HHmmss-fff') + '.' + $token.Substring(0, 8))
try {
    $null = Copy-UgeeReleasePayload -SourceRoot $SourceRoot -Destination $staging
    if ($AiRuntime -eq 'None') {
        $existingAiEnvironment = Join-Path $InstallRoot '.venv-ai'
        if (Test-Path -LiteralPath $existingAiEnvironment -PathType Container) {
            Copy-Item -LiteralPath $existingAiEnvironment -Destination (Join-Path $staging '.venv-ai') -Recurse -Force
        }
    }
    $null = Test-UgeeReleasePayload -Root $staging

    if (Test-Path -LiteralPath $InstallRoot) { Move-Item -LiteralPath $InstallRoot -Destination $backup }
    try {
        Move-Item -LiteralPath $staging -Destination $InstallRoot
    }
    catch {
        if ((Test-Path -LiteralPath $backup) -and -not (Test-Path -LiteralPath $InstallRoot)) {
            Move-Item -LiteralPath $backup -Destination $InstallRoot
        }
        throw
    }

    $state = [ordered]@{ product = 'UGEE'; version = $manifest.version; installedAtUtc = [DateTime]::UtcNow.ToString('o'); installRoot = $InstallRoot }
    $state | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath (Join-Path $InstallRoot 'install-state.json') -Encoding UTF8

    if (-not $NoRegistry) {
        $uninstallKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\UGEE-Runtime'
        New-Item -Path $uninstallKey -Force | Out-Null
        New-ItemProperty -Path $uninstallKey -Name DisplayName -Value 'UGEE Runtime Tools' -PropertyType String -Force | Out-Null
        New-ItemProperty -Path $uninstallKey -Name DisplayVersion -Value ([string]$manifest.version) -PropertyType String -Force | Out-Null
        $uninstallCommand = 'powershell.exe -NoProfile -ExecutionPolicy Bypass -File "' + (Join-Path $InstallRoot 'Uninstall-UGEE.ps1') + '"'
        New-ItemProperty -Path $uninstallKey -Name UninstallString -Value $uninstallCommand -PropertyType String -Force | Out-Null
        New-ItemProperty -Path $uninstallKey -Name InstallLocation -Value $InstallRoot -PropertyType String -Force | Out-Null
    }

    if ($AiRuntime -ne 'None') {
        $aiInstaller = if ($AiRuntime -eq 'CPU') { Join-Path $InstallRoot 'python\install-ai-cpu.ps1' } else { Join-Path $InstallRoot 'python\install-ai-cuda-pascal.ps1' }
        if (-not (Test-Path -LiteralPath $aiInstaller -PathType Leaf)) { throw "Instalador Python solicitado não encontrado: $aiInstaller" }
        & powershell.exe -NoProfile -ExecutionPolicy Bypass -File $aiInstaller
        if ($LASTEXITCODE -ne 0) { throw "Instalação do runtime de IA ($AiRuntime) falhou." }
    }

    Write-Host "UGEE $($manifest.version) instalado em $InstallRoot" -ForegroundColor Green
    if ($manifest.containsDesktopApp -eq $true -and (Test-Path -LiteralPath (Join-Path $InstallRoot 'Install-UGEE-Desktop.ps1'))) {
        Write-Host 'Instaladores MSI/NSIS incluídos. Para instalar ou atualizar a interface gráfica, execute:' -ForegroundColor Cyan
        Write-Host ('powershell.exe -NoProfile -ExecutionPolicy Bypass -File "' + (Join-Path $InstallRoot 'Install-UGEE-Desktop.ps1') + '"')
    }
    else {
        Write-Warning 'Esta distribuição contém o núcleo e ferramentas UGEE, mas não inclui MSI/NSIS do aplicativo desktop.'
    }
    Write-Host 'Runtime/ferramentas: %LOCALAPPDATA%\UGEE\Runtime. Dados do usuário: %LOCALAPPDATA%\UGEE.'
}
catch {
    if (Test-Path -LiteralPath $staging) { Remove-Item -LiteralPath $staging -Recurse -Force -ErrorAction SilentlyContinue }
    if ((Test-Path -LiteralPath $backup) -and (Test-Path -LiteralPath $InstallRoot)) {
        Remove-Item -LiteralPath $InstallRoot -Recurse -Force -ErrorAction SilentlyContinue
        if (-not (Test-Path -LiteralPath $InstallRoot)) { Move-Item -LiteralPath $backup -Destination $InstallRoot }
    }
    throw
}
