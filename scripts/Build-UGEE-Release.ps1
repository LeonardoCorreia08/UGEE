param(
    [string]$Version = '',
    [string]$OutputDirectory = '.\artifacts\release',
    [switch]$SkipValidation,
    [switch]$SkipPythonTests,
    [switch]$BuildDesktop,
    [string]$CertificateThumbprint = '',
    [string]$TimestampServer = 'http://timestamp.digicert.com'
)

$ErrorActionPreference = 'Stop'
$Root = Split-Path -Parent $PSScriptRoot
Set-Location $Root

if ([string]::IsNullOrWhiteSpace($Version)) {
    $cargoText = Get-Content -LiteralPath (Join-Path $Root 'Cargo.toml') -Raw
    $match = [regex]::Match($cargoText, '(?ms)^\[workspace\.package\].*?^version\s*=\s*"([^"]+)"')
    if (-not $match.Success) { throw 'Não foi possível detectar a versão do workspace em Cargo.toml.' }
    $Version = $match.Groups[1].Value
}
if ($Version -notmatch '^\d+\.\d+\.\d+([+-][0-9A-Za-z.-]+)?$') { throw "Versão inválida: $Version" }

if ($BuildDesktop) {
    $desktop = Join-Path $Root 'desktop'
    if (-not (Test-Path -LiteralPath (Join-Path $desktop 'package.json'))) {
        throw 'Build desktop solicitado, mas desktop/package.json não existe nesta cópia do workspace.'
    }
    if (-not (Get-Command npm -ErrorAction SilentlyContinue)) { throw 'npm não encontrado.' }
    $tauriConfigPath = Join-Path $desktop 'src-tauri\tauri.conf.json'
    $tauriCargoPath = Join-Path $desktop 'src-tauri\Cargo.toml'
    if (-not (Test-Path -LiteralPath $tauriConfigPath) -or -not (Test-Path -LiteralPath $tauriCargoPath)) {
        throw 'Projeto Tauri incompleto: tauri.conf.json/Cargo.toml não encontrados.'
    }
    $tauriConfig = Get-Content -LiteralPath $tauriConfigPath -Raw -Encoding UTF8 | ConvertFrom-Json
    $cargoText = Get-Content -LiteralPath $tauriCargoPath -Raw -Encoding UTF8
    $cargoVersionMatch = [regex]::Match($cargoText, '(?m)^version\s*=\s*"([^"]+)"')
    if (-not $cargoVersionMatch.Success) { throw 'Não foi possível ler a versão de desktop/src-tauri/Cargo.toml.' }
    if ([string]$tauriConfig.version -ne $Version -or $cargoVersionMatch.Groups[1].Value -ne $Version) {
        throw "Versão de release ($Version) precisa coincidir com desktop/src-tauri/tauri.conf.json e Cargo.toml (config=$($tauriConfig.version), cargo=$($cargoVersionMatch.Groups[1].Value)). Atualize as duas versões antes de gerar o instalador."
    }
    Push-Location $desktop
    try {
        npm ci --no-audit --no-fund
        if ($LASTEXITCODE -ne 0) { throw 'npm ci falhou.' }
        npm run tauri -- build
        if ($LASTEXITCODE -ne 0) { throw 'Build Tauri falhou.' }
    }
    finally { Pop-Location }
}

if (-not $SkipValidation) {
    $validationArgs = @{}
    if ($SkipPythonTests) { $validationArgs.SkipPython = $true }
    & (Join-Path $Root 'teste\validacao\blocos\validar_bloco8.ps1') @validationArgs
    if ($LASTEXITCODE -ne 0) { throw 'Validação do Bloco 8 falhou.' }
}

Write-Host '[UGEE] Compilando workspace em release...' -ForegroundColor Cyan
cargo build --workspace --release
if ($LASTEXITCODE -ne 0) { throw 'cargo build --workspace --release falhou.' }

$metadataText = (& cargo metadata --no-deps --format-version 1 | Out-String)
if ($LASTEXITCODE -ne 0) { throw 'cargo metadata falhou.' }
$metadata = $metadataText | ConvertFrom-Json
$targetDir = Join-Path $Root 'target\release'
$stageBase = [IO.Path]::GetFullPath($OutputDirectory)
New-Item -ItemType Directory -Path $stageBase -Force | Out-Null
$stage = Join-Path $stageBase ("UGEE-$Version-staging")
if (Test-Path $stage) { Remove-Item -LiteralPath $stage -Recurse -Force }
New-Item -ItemType Directory -Path $stage -Force | Out-Null
foreach ($directory in @('bin', 'config', 'python', 'docs', 'docs\release', 'scripts', 'teste\validacao\blocos')) { New-Item -ItemType Directory -Path (Join-Path $stage $directory) -Force | Out-Null }

$binaryNames = [System.Collections.Generic.List[string]]::new()
$isWindows = [Runtime.InteropServices.RuntimeInformation]::IsOSPlatform([Runtime.InteropServices.OSPlatform]::Windows)
$extension = if ($isWindows) { '.exe' } else { '' }
foreach ($package in $metadata.packages) {
    foreach ($target in $package.targets) {
        if ($target.kind -contains 'bin') {
            $binaryName = [string]$target.name
            $binaryPath = Join-Path $targetDir ($binaryName + $extension)
            if (Test-Path -LiteralPath $binaryPath -PathType Leaf) {
                Copy-Item -LiteralPath $binaryPath -Destination (Join-Path $stage 'bin') -Force
                $binaryNames.Add($binaryName)
            }
        }
    }
}
if ($binaryNames.Count -eq 0) { throw 'Nenhum executável Rust foi encontrado em target/release.' }

Get-ChildItem -LiteralPath $targetDir -File | Where-Object { $_.Extension -in @('.dll', '.so', '.dylib') } | ForEach-Object {
    Copy-Item -LiteralPath $_.FullName -Destination (Join-Path $stage 'bin') -Force
}

if (-not [string]::IsNullOrWhiteSpace($CertificateThumbprint)) {
    $signtool = Get-Command signtool.exe -ErrorAction SilentlyContinue
    if (-not $signtool) { throw 'signtool.exe não encontrado; instale o Windows SDK ou remova -CertificateThumbprint.' }
    $toSign = @(Get-ChildItem -LiteralPath (Join-Path $stage 'bin') -File | Where-Object { $_.Extension -in @('.exe', '.dll') })
    foreach ($file in $toSign) {
        & $signtool.Source sign /fd SHA256 /tr $TimestampServer /td SHA256 /sha1 $CertificateThumbprint $file.FullName
        if ($LASTEXITCODE -ne 0) { throw "Assinatura falhou para $($file.Name)." }
        $signature = Get-AuthenticodeSignature -LiteralPath $file.FullName
        if ($signature.Status -ne 'Valid') { throw "Assinatura Authenticode inválida para $($file.Name): $($signature.Status)." }
    }
}

Copy-Item -Path (Join-Path $Root 'config\*') -Destination (Join-Path $stage 'config') -Recurse -Force
$pythonPackageDestination = Join-Path $stage 'python\ugee_ai'
New-Item -ItemType Directory -Path $pythonPackageDestination -Force | Out-Null
Copy-Item -Path (Join-Path $Root 'python\ugee_ai\*') -Destination $pythonPackageDestination -Recurse -Force
foreach ($file in @('pyproject.toml', 'requirements.txt', 'README.md', 'install-ai-cpu.ps1', 'install-ai-cuda-pascal.ps1')) {
    $source = Join-Path $Root (Join-Path 'python' $file)
    if (Test-Path -LiteralPath $source -PathType Leaf) { Copy-Item -LiteralPath $source -Destination (Join-Path $stage 'python') -Force }
}
foreach ($file in @('BLOCO5_MOTOR_GRAFICO.md', 'BLOCO6_INTELIGENCIA_ARTIFICIAL.md', 'BLOCO7_PACOTES_HD.md', 'BLOCO8_VALIDACAO.md', 'BLOCO8_DISTRIBUICAO.md', 'BLOCO8_DESKTOP_INTEGRACAO.md')) {
    $source = Join-Path $Root $file
    if (Test-Path -LiteralPath $source -PathType Leaf) { Copy-Item -LiteralPath $source -Destination (Join-Path $stage 'docs') -Force }
}
Copy-Item -Path (Join-Path $Root 'docs\release\*') -Destination (Join-Path $stage 'docs\release') -Recurse -Force
# UGEE_COPY_NON_INSTALLERS_V2
$installerScriptNames = @('Install-UGEE.ps1', 'Install-UGEE-Desktop.ps1', 'Update-UGEE.ps1', 'Uninstall-UGEE.ps1')
Get-ChildItem -LiteralPath (Join-Path $Root 'scripts') -File |
    Where-Object { $_.Name -notin $installerScriptNames } |
    ForEach-Object { Copy-Item -LiteralPath $_.FullName -Destination (Join-Path $stage 'scripts') -Force }
Copy-Item -LiteralPath (Join-Path $Root 'teste\validacao\blocos\validar_bloco8.ps1') -Destination $stage -Force
Copy-Item -LiteralPath (Join-Path $Root 'README.md') -Destination $stage -Force
foreach ($batchFile in @('UGEE_RELEASE.bat', 'UGEE_RELEASE_DESKTOP.bat')) {
    $batchPath = Join-Path $Root (Join-Path 'scripts\release' $batchFile)
    if (Test-Path -LiteralPath $batchPath -PathType Leaf) { Copy-Item -LiteralPath $batchPath -Destination $stage -Force }
}
# UGEE_COPY_INSTALLERS_TO_RELEASE_ROOT_V2
foreach ($file in @('Install-UGEE.ps1', 'Install-UGEE-Desktop.ps1', 'Update-UGEE.ps1', 'Uninstall-UGEE.ps1')) {
    $installerSource = Join-Path (Join-Path $Root 'scripts') $file
    if (-not (Test-Path -LiteralPath $installerSource -PathType Leaf)) {
        throw "Script de instalação não encontrado em scripts/: $file"
    }
    Copy-Item -LiteralPath $installerSource -Destination $stage -Force
}
$desktopIncluded = $false
$desktopInstallers = @()
if ($BuildDesktop) {
    $bundle = Join-Path $Root 'desktop\src-tauri\target\release\bundle'
    if (-not (Test-Path -LiteralPath $bundle)) { throw "Build desktop terminou, mas o bundle esperado não foi encontrado: $bundle" }
    $msiDirectory = Join-Path $bundle 'msi'
    $nsisDirectory = Join-Path $bundle 'nsis'
    $msiFiles = @(Get-ChildItem -LiteralPath $msiDirectory -File -Filter '*.msi' -ErrorAction SilentlyContinue)
    $nsisFiles = @(Get-ChildItem -LiteralPath $nsisDirectory -File -Filter '*-setup.exe' -ErrorAction SilentlyContinue)
    if ($msiFiles.Count -eq 0 -or $nsisFiles.Count -eq 0) {
        throw "O bundle Tauri precisa conter MSI e NSIS. MSI encontrados: $($msiFiles.Count); NSIS encontrados: $($nsisFiles.Count). Confira desktop/src-tauri/tauri.conf.json."
    }
    $desktopStage = Join-Path $stage 'desktop-bundles'
    New-Item -ItemType Directory -Path $desktopStage -Force | Out-Null
    Copy-Item -Path (Join-Path $bundle '*') -Destination $desktopStage -Recurse -Force
    if (-not (Test-Path -LiteralPath (Join-Path $stage 'Install-UGEE-Desktop.ps1') -PathType Leaf)) {
        throw 'Install-UGEE-Desktop.ps1 não foi incluído no staging do release.'
    }
    $installerPayloads = @(Get-ChildItem -LiteralPath $desktopStage -File -Recurse | Where-Object { $_.Extension -ieq '.msi' -or $_.Name -match '(?i)-setup\.exe$' })
    $desktopInstallers = @($installerPayloads | ForEach-Object { $_.FullName.Substring($desktopStage.Length).TrimStart('\', '/') -replace '\\', '/' })
    foreach ($installer in $installerPayloads) {
        $installerHash = (Get-FileHash -LiteralPath $installer.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
        Set-Content -LiteralPath ($installer.FullName + '.sha256') -Value ("$installerHash  $($installer.Name)") -Encoding ASCII
    }
    if (-not [string]::IsNullOrWhiteSpace($CertificateThumbprint)) {
        $signtool = Get-Command signtool.exe -ErrorAction SilentlyContinue
        if (-not $signtool) { throw 'signtool.exe não encontrado para assinar os instaladores desktop.' }
        foreach ($installer in $installerPayloads) {
            & $signtool.Source sign /fd SHA256 /tr $TimestampServer /td SHA256 /sha1 $CertificateThumbprint $installer.FullName
            if ($LASTEXITCODE -ne 0) { throw "Assinatura Authenticode falhou para $($installer.Name)." }
            $signature = Get-AuthenticodeSignature -LiteralPath $installer.FullName
            if ($signature.Status -ne 'Valid') { throw "Assinatura Authenticode inválida para $($installer.Name): $($signature.Status)." }
        }
        foreach ($installer in $installerPayloads) {
            $installerHash = (Get-FileHash -LiteralPath $installer.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
            Set-Content -LiteralPath ($installer.FullName + '.sha256') -Value ("$installerHash  $($installer.Name)") -Encoding ASCII
        }
    }
    $desktopIncluded = $true
}

$files = @(Get-ChildItem -LiteralPath $stage -File -Recurse | Sort-Object FullName | ForEach-Object {
    $relative = $_.FullName.Substring($stage.Length).TrimStart('\', '/') -replace '\\', '/'
    [ordered]@{ path = $relative; length = [int64]$_.Length; sha256 = (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash.ToLowerInvariant() }
})
$manifest = [ordered]@{
    product = 'UGEE'
    schemaVersion = 1
    version = $Version
    createdAtUtc = [DateTime]::UtcNow.ToString('o')
    targetPlatform = [Runtime.InteropServices.RuntimeInformation]::OSDescription
    architecture = [Runtime.InteropServices.RuntimeInformation]::OSArchitecture.ToString()
    distributionKind = if ($desktopIncluded) { 'desktop-and-core' } else { 'core-tools' }
    containsDesktopApp = $desktopIncluded
    desktopInstallers = @($desktopInstallers)
    binaries = @($binaryNames)
    files = $files
    integrity = 'SHA-256 por arquivo; o checksum externo do ZIP deve ser conferido no download.'
}
$manifest | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath (Join-Path $stage 'release-manifest.json') -Encoding UTF8

$checksumLines = [System.Collections.Generic.List[string]]::new()
$checksumLines.Add("$((Get-FileHash -LiteralPath (Join-Path $stage 'release-manifest.json') -Algorithm SHA256).Hash.ToLowerInvariant())  release-manifest.json")
Get-ChildItem -LiteralPath $stage -File -Recurse | Where-Object { $_.Name -ne 'checksums.sha256' -and $_.Name -ne 'release-manifest.json' } | Sort-Object FullName | ForEach-Object {
    $relative = $_.FullName.Substring($stage.Length).TrimStart('\', '/') -replace '\\', '/'
    $checksumLines.Add("$((Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash.ToLowerInvariant())  $relative")
}
$checksumLines | Set-Content -LiteralPath (Join-Path $stage 'checksums.sha256') -Encoding ASCII
& (Join-Path $Root 'teste\validacao\test-install-lifecycle.ps1') -ReleaseRoot $stage
if ($LASTEXITCODE -ne 0) { throw 'Teste de instalação/remoção do pacote de release falhou.' }

$architecture = [Runtime.InteropServices.RuntimeInformation]::OSArchitecture.ToString()
$zipPath = Join-Path $stageBase "UGEE-$Version-$architecture.zip"
if (Test-Path -LiteralPath $zipPath) { Remove-Item -LiteralPath $zipPath -Force }
Compress-Archive -Path (Join-Path $stage '*') -DestinationPath $zipPath -CompressionLevel Optimal
$zipHash = (Get-FileHash -LiteralPath $zipPath -Algorithm SHA256).Hash.ToLowerInvariant()
Set-Content -LiteralPath "$zipPath.sha256" -Value "$zipHash  $(Split-Path -Leaf $zipPath)" -Encoding ASCII
& (Join-Path $Root 'teste\validacao\verify-release.ps1') -ZipPath $zipPath -ExpectedSha256 $zipHash
if ($LASTEXITCODE -ne 0) { throw 'Verificação do ZIP de release falhou.' }
Write-Host "[UGEE] Release criado: $zipPath" -ForegroundColor Green
Write-Host "[UGEE] SHA-256: $zipHash"
if (-not $desktopIncluded) {
    Write-Warning 'Release contém núcleo/ferramentas, mas não MSI/NSIS. Use -BuildDesktop para incluir a aplicação desktop Tauri.'
}
else {
    Write-Host '[UGEE] Instaladores desktop MSI e NSIS incluídos em desktop-bundles.' -ForegroundColor Green
    Write-Host '[UGEE] Após instalar o runtime, execute Install-UGEE-Desktop.ps1 para instalar a interface gráfica.'
}
