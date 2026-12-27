param(
    [string]$ProjectRoot = $PSScriptRoot,
    [switch]$Force
)

$ErrorActionPreference = 'Stop'
$ProjectRoot = (Resolve-Path -LiteralPath $ProjectRoot).Path

$sourceEmulator = Join-Path $PSScriptRoot 'emuladores\atari2600'
$targetEmulators = Join-Path $ProjectRoot 'emuladores'
$targetEmulator = Join-Path $targetEmulators 'atari2600'
$backendFile = Join-Path $ProjectRoot 'desktop\src-tauri\src\lib.rs'

if (-not (Test-Path -LiteralPath (Join-Path $ProjectRoot 'Cargo.toml'))) {
    throw "Não encontrei Cargo.toml na raiz informada: $ProjectRoot"
}
if (-not (Test-Path -LiteralPath $backendFile)) {
    throw "Não encontrei o backend Tauri: $backendFile"
}
if (-not (Test-Path -LiteralPath $sourceEmulator)) {
    throw "A pasta de origem do Atari não está ao lado deste script: $sourceEmulator"
}

$current = [System.IO.File]::ReadAllText($backendFile)
$hadCrLf = $current.Contains("`r`n")
$normalized = $current -replace "`r`n", "`n"

if ($normalized.Contains('mod atari2600;')) {
    throw 'O módulo Atari 2600 já está ligado no backend. Não apliquei alterações.'
}

$importAnchor = "    SessionSnapshot, StateStore, UgeeCore,`n};"
$importReplacement = $importAnchor + "`n`n#[path = `"../../../emuladores/atari2600/mod.rs`"]`nmod atari2600;"

$prepareAnchor = @'
    core.prepare_launch(&plan, &bindings)
        .map_err(|error| format!("Não foi possível preparar os argumentos: {error}"))
'@
$prepareReplacement = @'
    let prepared = core
        .prepare_launch(&plan, &bindings)
        .map_err(|error| format!("Não foi possível preparar os argumentos: {error}"))?;
    atari2600::resolve_launch(prepared, root.as_deref())
'@

$startAnchor = @'
    let prepared = core
        .prepare_launch(&plan, &bindings)
        .map_err(|error| format!("Não foi possível preparar a execução: {error}"))?;
'@

$prepareAnchor = ($prepareAnchor -replace "`r`n", "`n").TrimEnd()
$prepareReplacement = ($prepareReplacement -replace "`r`n", "`n").TrimEnd()
$startAnchor = ($startAnchor -replace "`r`n", "`n").TrimEnd()
$startReplacement = $startAnchor + "`n    let prepared = atari2600::resolve_launch(prepared, root.as_deref())?;"

foreach ($anchor in @($importAnchor, $prepareAnchor, $startAnchor.TrimEnd())) {
    $count = ([regex]::Matches($normalized, [regex]::Escape($anchor))).Count
    if ($count -ne 1) {
        throw "Não foi possível aplicar com segurança: um trecho esperado foi encontrado $count vez(es). Nenhum arquivo foi alterado."
    }
}

$sourceFull = [System.IO.Path]::GetFullPath($sourceEmulator).TrimEnd('\', '/')
$targetFull = [System.IO.Path]::GetFullPath($targetEmulator).TrimEnd('\', '/')
$sameEmulatorFolder = $sourceFull.Equals($targetFull, [System.StringComparison]::OrdinalIgnoreCase)

if (-not $sameEmulatorFolder -and (Test-Path -LiteralPath $targetEmulator) -and -not $Force) {
    $existing = @(Get-ChildItem -LiteralPath $targetEmulator -Recurse -File -ErrorAction SilentlyContinue)
    if ($existing.Count -gt 0) {
        throw "A pasta já contém arquivos: $targetEmulator. Revise-os ou execute novamente com -Force para substituir os arquivos deste módulo."
    }
}

# Só altera o backend depois de validar todos os trechos e os caminhos.
$normalized = $normalized.Replace($importAnchor, $importReplacement)
$normalized = $normalized.Replace($prepareAnchor, $prepareReplacement)
$normalized = $normalized.Replace($startAnchor.TrimEnd(), $startReplacement)

if (-not $sameEmulatorFolder) {
    New-Item -ItemType Directory -Path $targetEmulators -Force | Out-Null
    if ((Test-Path -LiteralPath $targetEmulator) -and $Force) {
        Remove-Item -LiteralPath $targetEmulator -Recurse -Force
    }
    Copy-Item -LiteralPath $sourceEmulator -Destination $targetEmulators -Recurse -Force
}

$backupFile = "$backendFile.before-atari2600.bak"
if (Test-Path -LiteralPath $backupFile) {
    $stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
    $backupFile = "$backendFile.before-atari2600-$stamp.bak"
}
Copy-Item -LiteralPath $backendFile -Destination $backupFile

$lineEnding = if ($hadCrLf) { "`r`n" } else { "`n" }
$finalContent = $normalized -replace "`n", $lineEnding
$utf8NoBom = [System.Text.UTF8Encoding]::new($false)
[System.IO.File]::WriteAllText($backendFile, $finalContent, $utf8NoBom)

Write-Host ''
Write-Host 'Atari 2600 copiado e ligado ao backend do UGEE.' -ForegroundColor Green
Write-Host "Pasta do emulador: $targetEmulator"
Write-Host "Backend atualizado: $backendFile"
Write-Host "Backup criado: $backupFile"
Write-Host ''
Write-Host 'Nenhum comando Git ou envio ao GitHub foi executado.' -ForegroundColor Cyan
