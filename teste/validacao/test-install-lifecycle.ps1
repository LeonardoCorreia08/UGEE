param(
    [Parameter(Mandatory = $true)][string]$ReleaseRoot,
    [string]$SecondReleaseRoot = ''
)

$ErrorActionPreference = 'Stop'
$release = [IO.Path]::GetFullPath($ReleaseRoot)
$installScript = Join-Path $release 'Install-UGEE.ps1'
$updateScript = Join-Path $release 'Update-UGEE.ps1'
$uninstallScript = Join-Path $release 'Uninstall-UGEE.ps1'
if (-not (Test-Path -LiteralPath $installScript)) { throw 'Install-UGEE.ps1 não encontrado no release.' }
$common = Join-Path $release 'scripts\Release.Common.ps1'
. $common
$firstManifest = Test-UgeeReleasePayload -Root $release
if ($firstManifest.containsDesktopApp -eq $true) {
    $desktopInstallerScript = Join-Path $release 'Install-UGEE-Desktop.ps1'
    $desktopBundleRoot = Join-Path $release 'desktop-bundles'
    if (-not (Test-Path -LiteralPath $desktopInstallerScript -PathType Leaf)) { throw 'Release declara desktop, mas Install-UGEE-Desktop.ps1 está ausente.' }
    if (-not (Test-Path -LiteralPath $desktopBundleRoot -PathType Container)) { throw 'Release declara desktop, mas desktop-bundles está ausente.' }
    $nativeInstallers = @(Get-ChildItem -LiteralPath $desktopBundleRoot -File -Recurse | Where-Object { $_.Extension -ieq '.msi' -or $_.Name -match '(?i)-setup\.exe$' })
    if ($nativeInstallers.Count -lt 2) { throw 'Release desktop deve conter MSI e NSIS.' }
    foreach ($installer in $nativeInstallers) {
        $sidecar = $installer.FullName + '.sha256'
        if (-not (Test-Path -LiteralPath $sidecar -PathType Leaf)) { throw "Checksum ausente para instalador desktop: $($installer.Name)" }
        $expected = ((Get-Content -LiteralPath $sidecar -Raw).Trim() -split '\s+')[0].ToLowerInvariant()
        $actual = (Get-FileHash -LiteralPath $installer.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
        if ($expected -ne $actual) { throw "Checksum divergente para instalador desktop: $($installer.Name)" }
    }
}

$testRoot = Join-Path ([IO.Path]::GetTempPath()) ('ugee-install-test-' + [Guid]::NewGuid().ToString('N'))
$installRoot = Join-Path $testRoot 'Programs\UGEE'
New-Item -ItemType Directory -Path $testRoot -Force | Out-Null
try {
    & $installScript -SourceRoot $release -InstallRoot $installRoot -NoRegistry
    $installedManifest = Test-UgeeReleasePayload -Root $installRoot
    if ($installedManifest.version -ne $firstManifest.version) { throw 'Versão instalada difere do release de origem.' }

    if (-not [string]::IsNullOrWhiteSpace($SecondReleaseRoot)) {
        $second = [IO.Path]::GetFullPath($SecondReleaseRoot)
        $secondManifest = Test-UgeeReleasePayload -Root $second
        & $updateScript -SourcePath $second -InstallRoot $installRoot
        $updatedManifest = Test-UgeeReleasePayload -Root $installRoot
        if ($updatedManifest.version -ne $secondManifest.version) { throw 'A versão instalada após update não corresponde ao segundo release.' }
        & $updateScript -InstallRoot $installRoot -Rollback
        $rolledBackManifest = Test-UgeeReleasePayload -Root $installRoot
        if ($rolledBackManifest.version -ne $firstManifest.version) { throw 'Rollback não restaurou a primeira versão.' }
    }

    & $uninstallScript -InstallRoot $installRoot -NoRegistry
    if (Test-Path -LiteralPath $installRoot) { throw 'A pasta de instalação permaneceu após desinstalação.' }
    Write-Host 'Ciclo de instalação/remoção validado.' -ForegroundColor Green
}
finally {
    if (Test-Path -LiteralPath $testRoot) { Remove-Item -LiteralPath $testRoot -Recurse -Force -ErrorAction SilentlyContinue }
}
