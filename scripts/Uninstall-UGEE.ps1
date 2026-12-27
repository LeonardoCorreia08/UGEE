param(
    [string]$InstallRoot = $(if (Test-Path -LiteralPath (Join-Path $PSScriptRoot 'install-state.json') -PathType Leaf) { $PSScriptRoot } else { Join-Path $env:LOCALAPPDATA 'UGEE\Runtime' })
    [switch]$RemoveUserData,
    [switch]$NoRegistry
)

$ErrorActionPreference = 'Stop'
if ($env:OS -ne 'Windows_NT') { throw 'O desinstalador PowerShell desta distribuição é destinado ao Windows.' }
$InstallRoot = [IO.Path]::GetFullPath($InstallRoot)
if (-not (Test-Path -LiteralPath $InstallRoot -PathType Container)) {
    Write-Host "UGEE não encontrado em $InstallRoot."
    return
}
$statePath = Join-Path $InstallRoot 'install-state.json'
if (Test-Path -LiteralPath $statePath) {
    try { $state = Get-Content -LiteralPath $statePath -Raw | ConvertFrom-Json } catch { $state = $null }
}
if (-not $NoRegistry) {
    $uninstallKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\UGEE-Runtime'
    if (Test-Path -LiteralPath $uninstallKey) { Remove-Item -LiteralPath $uninstallKey -Recurse -Force }
}
Remove-Item -LiteralPath $InstallRoot -Recurse -Force
if ($RemoveUserData) {
    $userData = Join-Path $env:LOCALAPPDATA 'UGEE'
    if (Test-Path -LiteralPath $userData) { Remove-Item -LiteralPath $userData -Recurse -Force }
    Write-Host 'Dados locais do usuário também foram removidos.'
}
else {
    Write-Host 'Dados locais do usuário foram preservados.'
}
Write-Host 'UGEE Runtime Tools desinstalado.' -ForegroundColor Green
Write-Host 'Para remover a interface desktop Tauri, use Aplicativos Instalados do Windows (UGEE).'
