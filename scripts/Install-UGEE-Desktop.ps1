param(
    [string]$BundleRoot = (Join-Path $PSScriptRoot 'desktop-bundles'),
    [ValidateSet('Auto', 'NSIS', 'MSI')][string]$InstallerType = 'Auto',
    [switch]$Silent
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
if ($env:OS -ne 'Windows_NT') { throw 'O instalador desktop do UGEE é destinado ao Windows.' }
$BundleRoot = [IO.Path]::GetFullPath($BundleRoot)
$releaseManifest = Test-UgeeReleasePayload -Root $PSScriptRoot
if ($releaseManifest.containsDesktopApp -ne $true) { throw 'Este release não contém o aplicativo desktop Tauri.' }
if (-not (Test-Path -LiteralPath $BundleRoot -PathType Container)) {
    throw "Pacotes MSI/NSIS não encontrados: $BundleRoot. Gere a distribuição com -BuildDesktop."
}

$nsis = @(Get-ChildItem -LiteralPath $BundleRoot -File -Recurse | Where-Object { $_.Name -match '(?i)-setup\.exe$' } | Sort-Object FullName)
$msi = @(Get-ChildItem -LiteralPath $BundleRoot -File -Recurse | Where-Object { $_.Extension -ieq '.msi' } | Sort-Object FullName)
foreach ($installer in @($nsis + $msi)) {
    $sidecar = $installer.FullName + '.sha256'
    if (-not (Test-Path -LiteralPath $sidecar -PathType Leaf)) { throw "Checksum do instalador desktop não encontrado: $($installer.Name).sha256" }
    $expected = ((Get-Content -LiteralPath $sidecar -Raw).Trim() -split '\s+')[0].ToLowerInvariant()
    $actual = (Get-FileHash -LiteralPath $installer.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($expected -ne $actual) { throw "SHA-256 do instalador desktop não confere: $($installer.Name)" }
}

$selected = $null
if ($InstallerType -eq 'NSIS' -or ($InstallerType -eq 'Auto' -and $nsis.Count -gt 0)) {
    if ($nsis.Count -eq 0) { throw "Instalador NSIS (*-setup.exe) não encontrado em $BundleRoot" }
    $selected = $nsis[-1]
    $kind = 'NSIS'
}
else {
    if ($msi.Count -eq 0) { throw "Instalador MSI não encontrado em $BundleRoot" }
    $selected = $msi[-1]
    $kind = 'MSI'
}

Write-Host "[UGEE] Instalador selecionado: $($selected.Name) ($kind)" -ForegroundColor Cyan
if ($kind -eq 'MSI') {
    $arguments = @('/i', ('"' + $selected.FullName + '"'), '/norestart')
    if ($Silent) { $arguments += '/qn' } else { $arguments += '/passive' }
    $process = Start-Process -FilePath 'msiexec.exe' -ArgumentList $arguments -Wait -PassThru
}
else {
    $arguments = @()
    if ($Silent) { $arguments += '/S' }
    $process = Start-Process -FilePath $selected.FullName -ArgumentList $arguments -Wait -PassThru
}

if ($process.ExitCode -notin @(0, 3010)) {
    throw "Instalador desktop do UGEE terminou com código $($process.ExitCode)."
}
if ($process.ExitCode -eq 3010) {
    Write-Warning 'Instalação concluída; o Windows solicitou reinicialização.'
}
else {
    Write-Host 'Aplicativo desktop UGEE instalado/atualizado.' -ForegroundColor Green
}
