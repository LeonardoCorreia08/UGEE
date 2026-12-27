[CmdletBinding()]
param()

$ErrorActionPreference = 'Stop'
$Root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$Utf8NoBom = New-Object System.Text.UTF8Encoding($false)
$ApplicationPath = Join-Path $Root 'crates\ugee-core\src\application.rs'
$OrganizerPath = Join-Path $PSScriptRoot 'Organizar-UGEE.ps1'

if (-not (Test-Path -LiteralPath $ApplicationPath -PathType Leaf)) {
    throw "Arquivo do núcleo não encontrado: $ApplicationPath"
}

# Ajusta os testes inline do ugee-core para a nova pasta central teste/fixtures.
$content = [IO.File]::ReadAllText($ApplicationPath)
$updated = $content

$oldFixtureRootPattern = '(?s)    fn fixture_root\(\)\s*->\s*PathBuf\s*\{\s*PathBuf::from\(env!\("CARGO_MANIFEST_DIR"\)\)\s*\.parent\(\)\s*\.expect\("diretório crates"\)\s*\.to_path_buf\(\)\s*\}'
$newFixtureRoot = @'
    fn fixture_root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../teste/fixtures")
    }
'@
if ($updated -match $oldFixtureRootPattern) {
    $updated = [regex]::Replace($updated, $oldFixtureRootPattern, $newFixtureRoot.TrimEnd([char[]]@("`r", "`n")))
}
elseif ($updated -notmatch 'fn fixture_root\(\).*?join\("\.\./\.\./teste/fixtures"\)') {
    throw 'Não encontrei a função fixture_root esperada em application.rs; o arquivo foi preservado.'
}

# Remove o trecho antigo tests/fixtures de todos os caminhos dos cinco crates.
$updated = [regex]::Replace(
    $updated,
    '(\.join\("ugee-[^"]+"\))\s*\.join\("tests"\)\s*\.join\("fixtures"\)',
    '$1'
)

if ($updated -match '\.join\("tests"\)\s*\.join\("fixtures"\)') {
    throw 'Ainda existem referências encadeadas a tests/fixtures em application.rs; o arquivo não será gravado parcialmente.'
}

if ($updated -ne $content) {
    [IO.File]::WriteAllText($ApplicationPath, $updated, $Utf8NoBom)
    Write-Host '[UGEE] Caminhos dos fixtures nos testes inline de ugee-core atualizados.' -ForegroundColor Green
}
else {
    Write-Host '[UGEE] application.rs já estava atualizado.' -ForegroundColor DarkGreen
}

# Registra a mesma correção no organizador para que futuras execuções não reintroduzam a falha.
if (Test-Path -LiteralPath $OrganizerPath -PathType Leaf) {
    $organizer = [IO.File]::ReadAllText($OrganizerPath)
    $marker = '# Os testes inline do ugee-core tambem usam fixtures centralizadas.'
    if (-not $organizer.Contains($marker)) {
        $anchor = '# Corrige exemplos de comandos exibidos pelos validadores que agora ficam em teste/.'
        $insertAt = $organizer.IndexOf($anchor, [StringComparison]::Ordinal)
        if ($insertAt -lt 0) {
            throw 'Não encontrei o ponto de inserção no Organizar-UGEE.ps1; application.rs foi corrigido, mas o organizador não foi alterado.'
        }

        $block = @'
# Os testes inline do ugee-core tambem usam fixtures centralizadas.
$coreApplication = Join-Path $Root 'crates\ugee-core\src\application.rs'
if (Test-Path -LiteralPath $coreApplication -PathType Leaf) {
    $content = [IO.File]::ReadAllText($coreApplication)
    $updated = $content
    $rootPattern = '(?s)    fn fixture_root\(\)\s*->\s*PathBuf\s*\{\s*PathBuf::from\(env!\("CARGO_MANIFEST_DIR"\)\)\s*\.parent\(\)\s*\.expect\("diretório crates"\)\s*\.to_path_buf\(\)\s*\}'
    $rootReplacement = '    fn fixture_root() -> PathBuf {' + "`r`n" + '        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../teste/fixtures")' + "`r`n" + '    }'
    $updated = [regex]::Replace($updated, $rootPattern, $rootReplacement)
    $updated = [regex]::Replace($updated, '(\.join\("ugee-[^"]+"\))\s*\.join\("tests"\)\s*\.join\("fixtures"\)', '$1')
    if ($updated -ne $content -and $PSCmdlet.ShouldProcess('crates\ugee-core\src\application.rs', 'Atualizar fixtures dos testes inline do ugee-core')) {
        [IO.File]::WriteAllText($coreApplication, $updated, $Utf8NoBom)
    }
}

'@
        $organizer = $organizer.Insert($insertAt, $block + "`r`n")
        [IO.File]::WriteAllText($OrganizerPath, $organizer, $Utf8NoBom)
        Write-Host '[UGEE] Organizador atualizado para preservar a correção em futuras execuções.' -ForegroundColor Green
    }
    else {
        Write-Host '[UGEE] Organizador já contém a correção de ugee-core.' -ForegroundColor DarkGreen
    }
}
else {
    Write-Warning 'Organizar-UGEE.ps1 não encontrado; a correção de application.rs foi aplicada, mas não foi possível atualizar o organizador.'
}

# Confere a presença dos fixtures que o ugee-core consome após a centralização.
$requiredFixtures = @(
    'teste\fixtures\ugee-platforms\es_systems.cfg',
    'teste\fixtures\ugee-config\es_settings.sanitized.cfg',
    'teste\fixtures\ugee-library\gamelist.sample.xml'
)
$missing = @($requiredFixtures | Where-Object { -not (Test-Path -LiteralPath (Join-Path $Root $_) -PathType Leaf) })
if ($missing.Count -gt 0) {
    throw ("Correção de caminhos aplicada, mas fixtures obrigatórios ausentes:`n - " + ($missing -join "`n - "))
}

Write-Host '[UGEE] Correção dos caminhos de teste do ugee-core concluída.' -ForegroundColor Green
Write-Host '[UGEE] Nenhum build ou teste foi executado por este script.'
