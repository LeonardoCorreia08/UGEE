[CmdletBinding(SupportsShouldProcess = $true, ConfirmImpact = 'Medium')]
param()

$ErrorActionPreference = 'Stop'
$Root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$TestRoot = Join-Path $Root 'teste'
$Utf8NoBom = New-Object System.Text.UTF8Encoding($false)

function Ensure-Directory {
    param([Parameter(Mandatory = $true)][string]$Path)
    if (-not (Test-Path -LiteralPath $Path -PathType Container)) {
        if ($PSCmdlet.ShouldProcess($Path, 'Criar pasta')) {
            New-Item -ItemType Directory -Path $Path -Force | Out-Null
        }
    }
}

function Move-ProjectPath {
    param(
        [Parameter(Mandatory = $true)][string]$SourceRelative,
        [Parameter(Mandatory = $true)][string]$DestinationRelative
    )

    $source = Join-Path $Root $SourceRelative
    $destination = Join-Path $Root $DestinationRelative
    if (-not (Test-Path -LiteralPath $source)) {
        return
    }
    if (Test-Path -LiteralPath $destination) {
        throw "Destino já existe; não vou sobrescrever: $DestinationRelative (origem: $SourceRelative)"
    }
    $destinationParent = Split-Path -Parent $destination
    Ensure-Directory -Path $destinationParent
    if ($PSCmdlet.ShouldProcess($SourceRelative, "Mover para $DestinationRelative")) {
        Move-Item -LiteralPath $source -Destination $destination
        Write-Host "[MOVIDO] $SourceRelative -> $DestinationRelative" -ForegroundColor DarkCyan
    }
}

function Move-DirectoryContents {
    param(
        [Parameter(Mandatory = $true)][string]$SourceRelative,
        [Parameter(Mandatory = $true)][string]$DestinationRelative
    )
    $source = Join-Path $Root $SourceRelative
    if (-not (Test-Path -LiteralPath $source -PathType Container)) { return }
    $destination = Join-Path $Root $DestinationRelative
    Ensure-Directory -Path $destination
    $prefix = $source.TrimEnd([IO.Path]::DirectorySeparatorChar, [IO.Path]::AltDirectorySeparatorChar) + [IO.Path]::DirectorySeparatorChar
    foreach ($item in Get-ChildItem -LiteralPath $source -Force -Recurse) {
        $relative = $item.FullName.Substring($prefix.Length)
        $target = Join-Path $destination $relative
        if ($item.PSIsContainer) {
            Ensure-Directory -Path $target
        } else {
            if (Test-Path -LiteralPath $target) {
                throw "Conflito ao mover fixture: $relative já existe em $DestinationRelative"
            }
            Ensure-Directory -Path (Split-Path -Parent $target)
            if ($PSCmdlet.ShouldProcess($item.FullName, "Mover para $target")) {
                Move-Item -LiteralPath $item.FullName -Destination $target
            }
        }
    }
    if ($PSCmdlet.ShouldProcess($source, 'Remover pasta de origem vazia')) {
        Get-ChildItem -LiteralPath $source -Directory -Recurse -Force |
            Sort-Object FullName -Descending |
            Where-Object { -not (Get-ChildItem -LiteralPath $_.FullName -Force | Select-Object -First 1) } |
            Remove-Item -Force -ErrorAction SilentlyContinue
        if (-not (Get-ChildItem -LiteralPath $source -Force | Select-Object -First 1)) {
            Remove-Item -LiteralPath $source -Force
        }
    }
}

function Replace-Text {
    param(
        [Parameter(Mandatory = $true)][string]$RelativePath,
        [Parameter(Mandatory = $true)][string]$OldText,
        [Parameter(Mandatory = $true)][string]$NewText,
        [string]$Description = ''
    )
    $path = Join-Path $Root $RelativePath
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) { return }
    $content = [IO.File]::ReadAllText($path)
    if ($content.Contains($NewText)) { return }
    if (-not $content.Contains($OldText)) {
        Write-Warning "Não localizei o trecho esperado em $RelativePath ($Description). O arquivo foi preservado sem alteração nesse ponto."
        return
    }
    $content = $content.Replace($OldText, $NewText)
    if ($PSCmdlet.ShouldProcess($RelativePath, "Atualizar referência: $Description")) {
        [IO.File]::WriteAllText($path, $content, $Utf8NoBom)
    }
}

function Add-CargoTarget {
    param(
        [Parameter(Mandatory = $true)][string]$ManifestRelative,
        [Parameter(Mandatory = $true)][ValidateSet('test', 'example')][string]$Section,
        [Parameter(Mandatory = $true)][string]$Name,
        [Parameter(Mandatory = $true)][string]$Path
    )
    $manifest = Join-Path $Root $ManifestRelative
    if (-not (Test-Path -LiteralPath $manifest -PathType Leaf)) {
        Write-Warning "Manifesto não encontrado; alvo não registrado: $ManifestRelative"
        return
    }
    $content = [IO.File]::ReadAllText($manifest)
    $namePattern = '(?m)^\s*name\s*=\s*"' + [regex]::Escape($Name) + '"\s*$'
    if ([regex]::IsMatch($content, $namePattern)) { return }
    $block = "`r`n[[$Section]]`r`nname = `"$Name`"`r`npath = `"$Path`"`r`n"
    if ($PSCmdlet.ShouldProcess($ManifestRelative, "Registrar alvo Cargo $Section/$Name")) {
        [IO.File]::AppendAllText($manifest, $block, $Utf8NoBom)
    }
}

# 1) Estrutura central de testes, validação, fixtures e artefatos.
$directories = @(
    'teste\validacao\blocos',
    'teste\validacao\bloco4',
    'teste\validacao',
    'teste\rust\crates',
    'teste\rust\examples',
    'teste\python',
    'teste\native\ffi',
    'teste\fixtures',
    'teste\artefatos\gamelists',
    'teste\artefatos\pacotes-hd',
    'teste\artefatos\relatorios',
    'teste\documentacao'
)
foreach ($relative in $directories) { Ensure-Directory -Path (Join-Path $Root $relative) }

# 2) Fixtures originalmente espalhadas nos crates passam a ficar centralizadas.
$cratesRoot = Join-Path $Root 'crates'
if (Test-Path -LiteralPath $cratesRoot -PathType Container) {
    $fixtureDirectories = @(Get-ChildItem -LiteralPath $cratesRoot -Directory -Recurse -Filter 'fixtures' -ErrorAction SilentlyContinue)
    foreach ($fixtureDirectory in $fixtureDirectories) {
        $testsDirectory = Split-Path -Parent $fixtureDirectory.FullName
        if ((Split-Path -Leaf $testsDirectory) -ne 'tests') { continue }
        $crateDirectory = Split-Path -Parent $testsDirectory
        $crateName = Split-Path -Leaf $crateDirectory
        $sourceRelative = $fixtureDirectory.FullName.Substring($Root.Length).TrimStart('\', '/')
        Move-DirectoryContents -SourceRelative $sourceRelative -DestinationRelative ("teste\fixtures\$crateName")
    }
}

# Fixtures de ROM e dados sintéticos do Saturn / Bloco 7.
Move-DirectoryContents -SourceRelative 'fixtures' -DestinationRelative 'teste\fixtures\roms'
Move-ProjectPath -SourceRelative 'userdata_bloco7_teste' -DestinationRelative 'teste\fixtures\bloco7\userdata_bloco7_teste'

# 3) Testes de integração Rust saem de crates/*/tests e passam a usar alvos Cargo explícitos.
if (Test-Path -LiteralPath $cratesRoot -PathType Container) {
    $testDirectories = @(Get-ChildItem -LiteralPath $cratesRoot -Directory -Recurse -Filter 'tests' -ErrorAction SilentlyContinue)
    foreach ($testDirectory in $testDirectories) {
        $crateDirectory = Split-Path -Parent $testDirectory.FullName
        $crateName = Split-Path -Leaf $crateDirectory
        $destinationRoot = Join-Path $TestRoot ("rust\crates\$crateName")
        foreach ($file in Get-ChildItem -LiteralPath $testDirectory.FullName -File -Recurse -Force) {
            $testDirectoryPath = $testDirectory.FullName.TrimEnd([char[]]@([IO.Path]::DirectorySeparatorChar, [IO.Path]::AltDirectorySeparatorChar))
            $relative = $file.FullName.Substring($testDirectoryPath.Length + 1)
            if ($file.Extension -ieq '.rs') {
                $destinationRelative = "teste\rust\crates\$crateName\$relative"
            } elseif ($file.Extension -in @('.c', '.cpp', '.cc')) {
                $destinationRelative = "teste\native\ffi\$($file.Name)"
            } else {
                $destinationRelative = "teste\fixtures\$crateName\$relative"
            }
            $sourceRelative = $file.FullName.Substring($Root.Length).TrimStart('\', '/')
            Move-ProjectPath -SourceRelative $sourceRelative -DestinationRelative $destinationRelative
        }
    }
}

# 4) Exemplos usados como diagnósticos/smoke tests também ficam em teste/.
$exampleCandidates = @(
    @{ Source = 'crates\ugee-ai\examples\ai_diagnostics.rs'; Destination = 'teste\rust\examples\ugee-ai\ai_diagnostics.rs' },
    @{ Source = 'crates\ugee-ai\examples\ai_frame_smoke.rs'; Destination = 'teste\rust\examples\ugee-ai\ai_frame_smoke.rs' },
    @{ Source = 'crates\ugee-renderer\examples\gpu_diagnostics.rs'; Destination = 'teste\rust\examples\ugee-renderer\gpu_diagnostics.rs' },
    @{ Source = 'crates\ugee-renderer\examples\render_smoke.rs'; Destination = 'teste\rust\examples\ugee-renderer\render_smoke.rs' }
)
foreach ($item in $exampleCandidates) {
    Move-ProjectPath -SourceRelative $item.Source -DestinationRelative $item.Destination
}

# 5) Suíte Python e testes nativos C/C++.
if (Test-Path -LiteralPath (Join-Path $Root 'python\tests') -PathType Container) {
    Move-DirectoryContents -SourceRelative 'python\tests' -DestinationRelative 'teste\python'
    $oldPythonTests = Join-Path $Root 'python\tests'
    if ((Test-Path -LiteralPath $oldPythonTests -PathType Container) -and
        -not (Get-ChildItem -LiteralPath $oldPythonTests -Force | Select-Object -First 1)) {
        Remove-Item -LiteralPath $oldPythonTests -Force
    }
}
Move-ProjectPath -SourceRelative 'crates\ugee-ffi\BLOCO4_COMPATIBILIDADE_C_CPP.md' -DestinationRelative 'teste\documentacao\BLOCO4_COMPATIBILIDADE_C_CPP.md'
Move-ProjectPath -SourceRelative 'crates\ugee-ffi\integrar_bloco4.ps1' -DestinationRelative 'teste\validacao\bloco4\integrar_bloco4.ps1'

# 6) Scripts de validação e benchmark.
foreach ($file in @(Get-ChildItem -LiteralPath $Root -File -Filter 'validar_bloco*.ps1' -ErrorAction SilentlyContinue)) {
    Move-ProjectPath -SourceRelative $file.Name -DestinationRelative ("teste\validacao\blocos\" + $file.Name)
}
$validationMoves = @(
    @{ Source = 'scripts\diagnostico_compatibilidade.ps1'; Destination = 'teste\validacao\diagnostico_compatibilidade.ps1' },
    @{ Source = 'scripts\medir_desempenho.ps1'; Destination = 'teste\validacao\medir_desempenho.ps1' },
    @{ Source = 'scripts\test-install-lifecycle.ps1'; Destination = 'teste\validacao\test-install-lifecycle.ps1' },
    @{ Source = 'scripts\verify-release.ps1'; Destination = 'teste\validacao\verify-release.ps1' }
)
foreach ($item in $validationMoves) {
    Move-ProjectPath -SourceRelative $item.Source -DestinationRelative $item.Destination
}

# 7) Arquivos temporários gerados pelos testes e análises saem da raiz.
foreach ($file in @(Get-ChildItem -LiteralPath $Root -File -Filter 'gamelist.proposta*.xml' -ErrorAction SilentlyContinue)) {
    Move-ProjectPath -SourceRelative $file.Name -DestinationRelative ("teste\artefatos\gamelists\" + $file.Name)
}
foreach ($file in @(Get-ChildItem -LiteralPath $Root -File -Filter '*.ugeehd' -ErrorAction SilentlyContinue)) {
    Move-ProjectPath -SourceRelative $file.Name -DestinationRelative ("teste\artefatos\pacotes-hd\" + $file.Name)
}
foreach ($pattern in @('panzer.*.json', 'saturn.*.json')) {
    foreach ($file in @(Get-ChildItem -LiteralPath $Root -File -Filter $pattern -ErrorAction SilentlyContinue)) {
        Move-ProjectPath -SourceRelative $file.Name -DestinationRelative ("teste\artefatos\relatorios\" + $file.Name)
    }
}

# 8) Atalhos de criação de release deixam a raiz; instaladores continuam na raiz,
# pois usam $PSScriptRoot como raiz do pacote instalado.
Move-ProjectPath -SourceRelative 'UGEE_RELEASE.bat' -DestinationRelative 'scripts\release\UGEE_RELEASE.bat'
Move-ProjectPath -SourceRelative 'UGEE_RELEASE_DESKTOP.bat' -DestinationRelative 'scripts\release\UGEE_RELEASE_DESKTOP.bat'

# 9) Atualiza os caminhos das fontes de teste nos manifestos Cargo.
$rustTestRoot = Join-Path $TestRoot 'rust\crates'
if (Test-Path -LiteralPath $rustTestRoot -PathType Container) {
    foreach ($crateDirectory in Get-ChildItem -LiteralPath $rustTestRoot -Directory) {
        $crateName = $crateDirectory.Name
        $manifestRelative = "crates\$crateName\Cargo.toml"
        $manifestPath = Join-Path $Root $manifestRelative
        if (-not (Test-Path -LiteralPath $manifestPath -PathType Leaf)) { continue }
        foreach ($testFile in Get-ChildItem -LiteralPath $crateDirectory.FullName -File -Filter '*.rs' -Recurse) {
            $crateDirectoryPath = $crateDirectory.FullName.TrimEnd([char[]]@([IO.Path]::DirectorySeparatorChar, [IO.Path]::AltDirectorySeparatorChar))
            $relative = $testFile.FullName.Substring($crateDirectoryPath.Length + 1) -replace '\\', '/'
            $targetPath = "../../teste/rust/crates/$crateName/$relative"
            Add-CargoTarget -ManifestRelative $manifestRelative -Section 'test' -Name $testFile.BaseName -Path $targetPath
        }
    }
}
$rustExampleRoot = Join-Path $TestRoot 'rust\examples'
if (Test-Path -LiteralPath $rustExampleRoot -PathType Container) {
    foreach ($crateDirectory in Get-ChildItem -LiteralPath $rustExampleRoot -Directory) {
        $crateName = $crateDirectory.Name
        $manifestRelative = "crates\$crateName\Cargo.toml"
        foreach ($exampleFile in Get-ChildItem -LiteralPath $crateDirectory.FullName -File -Filter '*.rs' -Recurse) {
            $crateDirectoryPath = $crateDirectory.FullName.TrimEnd([char[]]@([IO.Path]::DirectorySeparatorChar, [IO.Path]::AltDirectorySeparatorChar))
            $relative = $exampleFile.FullName.Substring($crateDirectoryPath.Length + 1) -replace '\\', '/'
            $targetPath = "../../teste/rust/examples/$crateName/$relative"
            Add-CargoTarget -ManifestRelative $manifestRelative -Section 'example' -Name $exampleFile.BaseName -Path $targetPath
        }
    }
}

# 10) Ajusta os testes que leem fixtures agora centralizadas.
$coreTest = 'teste\rust\crates\ugee-core\etapas_finais.rs'
$oldCratesRoot = @'
fn crates_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("diretório crates")
        .to_path_buf()
}
'@
$newFixturesRoot = @'
fn fixtures_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../teste/fixtures")
}
'@
Replace-Text -RelativePath $coreTest -OldText $oldCratesRoot -NewText $newFixturesRoot -Description 'raiz central de fixtures do teste ugee-core'
Replace-Text -RelativePath $coreTest -OldText 'let crates = crates_root();' -NewText 'let fixtures = fixtures_root();' -Description 'variável de fixtures no teste ugee-core'
Replace-Text -RelativePath $coreTest -OldText 'crates.join("ugee-platforms/tests/fixtures/es_systems.cfg")' -NewText 'fixtures.join("ugee-platforms/es_systems.cfg")' -Description 'fixture es_systems.cfg'
Replace-Text -RelativePath $coreTest -OldText 'crates.join("ugee-config/tests/fixtures/es_settings.sanitized.cfg")' -NewText 'fixtures.join("ugee-config/es_settings.sanitized.cfg")' -Description 'fixture es_settings'
Replace-Text -RelativePath $coreTest -OldText 'crates.join("ugee-library/tests/fixtures/gamelist.sample.xml")' -NewText 'fixtures.join("ugee-library/gamelist.sample.xml")' -Description 'fixture gamelist'
Replace-Text -RelativePath $coreTest -OldText 'crates.join("ugee-emulator/tests/fixtures/emulators.sample.json")' -NewText 'fixtures.join("ugee-emulator/emulators.sample.json")' -Description 'fixture de emuladores'
Replace-Text -RelativePath $coreTest -OldText 'crates.join("ugee-input/tests/fixtures/controllers.sample.json")' -NewText 'fixtures.join("ugee-input/controllers.sample.json")' -Description 'fixture de controles'
$emulatorTest = 'teste\rust\crates\ugee-emulator\profiles.rs'
Replace-Text -RelativePath $emulatorTest -OldText 'join("tests/fixtures/emulators.sample.json")' -NewText 'join("../../teste/fixtures/ugee-emulator/emulators.sample.json")' -Description 'fixture de emuladores no teste ugee-emulator'
$inputTest = 'teste\rust\crates\ugee-input\profiles.rs'
Replace-Text -RelativePath $inputTest -OldText 'join("tests/fixtures/controllers.sample.json")' -NewText 'join("../../teste/fixtures/ugee-input/controllers.sample.json")' -Description 'fixture de controles no teste ugee-input'

# Os testes inline dos parsers tambem precisam apontar para os fixtures centralizados.
Replace-Text -RelativePath 'crates\ugee-config\src\parser.rs' -OldText 'include_str!("../tests/fixtures/es_settings.sanitized.cfg")' -NewText 'include_str!("../../../teste/fixtures/ugee-config/es_settings.sanitized.cfg")' -Description 'fixture de settings do ugee-config'
Replace-Text -RelativePath 'crates\ugee-config\src\parser.rs' -OldText '"/../ugee-platforms/tests/fixtures/es_systems.cfg"' -NewText '"/../../teste/fixtures/ugee-platforms/es_systems.cfg"' -Description 'fixture de plataformas usado pelo teste ugee-config'
Replace-Text -RelativePath 'crates\ugee-platforms\src\parser.rs' -OldText 'include_str!("../tests/fixtures/es_systems.cfg")' -NewText 'include_str!("../../../teste/fixtures/ugee-platforms/es_systems.cfg")' -Description 'fixture de plataformas do ugee-platforms'
Replace-Text -RelativePath 'crates\ugee-library\src\parser.rs' -OldText 'include_str!("../tests/fixtures/gamelist.sample.xml")' -NewText 'include_str!("../../../teste/fixtures/ugee-library/gamelist.sample.xml")' -Description 'fixture de gamelist do ugee-library'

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

# Corrige exemplos de comandos exibidos pelos validadores que agora ficam em teste/.
Replace-Text -RelativePath 'teste\validacao\blocos\validar_bloco8.ps1' -OldText '.\validar_bloco8.ps1' -NewText '.\teste\validacao\blocos\validar_bloco8.ps1' -Description 'comandos de exemplo do validador Bloco 8'
Replace-Text -RelativePath 'teste\validacao\medir_desempenho.ps1' -OldText '.\validar_bloco8.ps1' -NewText '.\teste\validacao\blocos\validar_bloco8.ps1' -Description 'referencia ao validador no benchmark'

# Verifica se as amostras que os testes agora esperam realmente chegaram a teste/fixtures.
$requiredFixtures = @(
    'teste\fixtures\ugee-config\es_settings.sanitized.cfg',
    'teste\fixtures\ugee-platforms\es_systems.cfg',
    'teste\fixtures\ugee-library\gamelist.sample.xml',
    'teste\fixtures\ugee-emulator\emulators.sample.json',
    'teste\fixtures\ugee-input\controllers.sample.json'
)
$missingFixtures = @($requiredFixtures | Where-Object { -not (Test-Path -LiteralPath (Join-Path $Root $_) -PathType Leaf) })
if ($missingFixtures.Count -gt 0) {
    Write-Warning ('Fixtures ainda ausentes em teste/: ' + ($missingFixtures -join ', '))
}

# 11) CMake e script de integração C/C++ passam a usar fontes em teste/.
$cmakePath = 'crates\ugee-ffi\CMakeLists.txt'
Replace-Text -RelativePath $cmakePath -OldText 'tests/c_abi_smoke.c' -NewText '../../teste/native/ffi/c_abi_smoke.c' -Description 'origem do smoke test C no CMake'
Replace-Text -RelativePath $cmakePath -OldText 'tests/cpp_raii_smoke.cpp' -NewText '../../teste/native/ffi/cpp_raii_smoke.cpp' -Description 'origem do smoke test C++ no CMake'
$ffiScript = 'teste\validacao\bloco4\integrar_bloco4.ps1'
Replace-Text -RelativePath $ffiScript -OldText "Join-Path `$PSScriptRoot '..\..'" -NewText "Join-Path `$PSScriptRoot '..\..\..'" -Description 'raiz do workspace no script C/C++'
Replace-Text -RelativePath $ffiScript -OldText "Join-Path `$PSScriptRoot 'include'" -NewText "Join-Path `$workspaceRoot 'crates\ugee-ffi\include'" -Description 'headers públicos do FFI'
Replace-Text -RelativePath $ffiScript -OldText "Join-Path `$PSScriptRoot 'tests\c_abi_smoke.c'" -NewText "Join-Path `$workspaceRoot 'teste\native\ffi\c_abi_smoke.c'" -Description 'smoke test C'
Replace-Text -RelativePath $ffiScript -OldText "Join-Path `$PSScriptRoot 'tests\cpp_raii_smoke.cpp'" -NewText "Join-Path `$workspaceRoot 'teste\native\ffi\cpp_raii_smoke.cpp'" -Description 'smoke test C++'
Replace-Text -RelativePath $ffiScript -OldText "Join-Path `$PSScriptRoot '.'" -NewText "Join-Path `$workspaceRoot 'crates\ugee-ffi'" -Description 'projeto CMake do FFI'

# 12) Corrige os caminhos dos scripts depois da mudança para teste/.
function Set-RootAssignment {
    param(
        [Parameter(Mandatory = $true)][string]$RelativePath,
        [Parameter(Mandatory = $true)][string]$RootExpression,
        [Parameter(Mandatory = $true)][string]$Description
    )
    $path = Join-Path $Root $RelativePath
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) { return }
    $content = [IO.File]::ReadAllText($path)
    $pattern = '(?m)^\s*\$(?:Root|root)\s*=.*$'
    $updated = [regex]::Replace($content, $pattern, $RootExpression, 1)
    if ($updated -eq $content) {
        if ($content -notmatch '(?m)^\s*\$(?:Root|root)\s*=') {
            Write-Warning "Não encontrei a atribuição de raiz em $RelativePath ($Description)."
        }
        return
    }
    if ($PSCmdlet.ShouldProcess($RelativePath, "Atualizar raiz do workspace: $Description")) {
        [IO.File]::WriteAllText($path, $updated, $Utf8NoBom)
    }
}

$blockRoot = '$Root = (Resolve-Path (Join-Path $PSScriptRoot ''..\..\..'')).Path'
foreach ($relative in @(
    'teste\validacao\blocos\validar_bloco5.ps1',
    'teste\validacao\blocos\validar_bloco6.ps1',
    'teste\validacao\blocos\validar_bloco7.ps1',
    'teste\validacao\blocos\validar_bloco8.ps1'
)) {
    Set-RootAssignment -RelativePath $relative -RootExpression $blockRoot -Description 'validador de bloco dentro de teste/validacao/blocos'
}

$validationRoot = '$root = (Resolve-Path (Join-Path $PSScriptRoot ''..\..'')).Path'
Set-RootAssignment -RelativePath 'teste\validacao\medir_desempenho.ps1' -RootExpression $validationRoot -Description 'benchmark dentro de teste/validacao'
Set-RootAssignment -RelativePath 'teste\validacao\diagnostico_compatibilidade.ps1' -RootExpression $validationRoot -Description 'diagnóstico dentro de teste/validacao'

# As referências a Python e aos artefatos devem apontar para a pasta central.
foreach ($relative in @('teste\validacao\blocos\validar_bloco6.ps1', 'teste\validacao\blocos\validar_bloco8.ps1')) {
    $path = Join-Path $Root $relative
    if (Test-Path -LiteralPath $path -PathType Leaf) {
        $content = [IO.File]::ReadAllText($path)
        $updated = $content.Replace('python\tests', 'teste\python').Replace('python/tests', 'teste/python')
        if ($relative -like '*validar_bloco8.ps1') {
            $updated = $updated.Replace("'.\artifacts\validation\bloco8-validation.json'", "'.\teste\artefatos\validation\bloco8-validation.json'")
            $updated = $updated.Replace("'crates\ugee-ffi\integrar_bloco4.ps1'", "'teste\validacao\bloco4\integrar_bloco4.ps1'")
        }
        if ($updated -ne $content -and $PSCmdlet.ShouldProcess($relative, 'Atualizar caminhos de validação')) {
            [IO.File]::WriteAllText($path, $updated, $Utf8NoBom)
        }
    }
}
foreach ($relative in @('teste\validacao\medir_desempenho.ps1')) {
    $path = Join-Path $Root $relative
    if (Test-Path -LiteralPath $path -PathType Leaf) {
        $content = [IO.File]::ReadAllText($path)
        $updated = $content.Replace("'.\artifacts\performance\baseline.json'", "'.\teste\artefatos\performance\baseline.json'")
        if ($updated -ne $content -and $PSCmdlet.ShouldProcess($relative, 'Mover saída do benchmark para teste/artefatos')) {
            [IO.File]::WriteAllText($path, $updated, $Utf8NoBom)
        }
    }
}

# verify-release fica em teste/, mas usa o helper de release que permanece em scripts/.
$verifyScript = Join-Path $Root 'teste\validacao\verify-release.ps1'
if (Test-Path -LiteralPath $verifyScript -PathType Leaf) {
    $content = [IO.File]::ReadAllText($verifyScript)
    $helperLine = "`$helper = Join-Path `$PSScriptRoot 'Release.Common.ps1'"
    $newHelperLines = "`$repoRoot = (Resolve-Path (Join-Path `$PSScriptRoot '..\..')).Path`r`n`$helper = Join-Path `$repoRoot 'scripts\Release.Common.ps1'"
    if ($content.Contains($helperLine)) {
        $updated = $content.Replace($helperLine, $newHelperLines)
        if ($PSCmdlet.ShouldProcess('teste\validacao\verify-release.ps1', 'Atualizar localização de Release.Common.ps1')) {
            [IO.File]::WriteAllText($verifyScript, $updated, $Utf8NoBom)
        }
    }
}

# Release builder chama os scripts nas novas localizações. O validador continua
# sendo copiado para a raiz do pacote de release, pois ali é uma ferramenta de suporte.
$buildRelease = Join-Path $Root 'scripts\Build-UGEE-Release.ps1'
if (Test-Path -LiteralPath $buildRelease -PathType Leaf) {
    $content = [IO.File]::ReadAllText($buildRelease)
    $updated = $content
    $updated = $updated.Replace("Join-Path `$Root 'validar_bloco8.ps1'", "Join-Path `$Root 'teste\validacao\blocos\validar_bloco8.ps1'")
    $updated = $updated.Replace("Join-Path `$Root 'scripts\test-install-lifecycle.ps1'", "Join-Path `$Root 'teste\validacao\test-install-lifecycle.ps1'")
    $updated = $updated.Replace("Join-Path `$Root 'scripts\verify-release.ps1'", "Join-Path `$Root 'teste\validacao\verify-release.ps1'")
    $updated = $updated.Replace("Join-Path `$Root 'validar_bloco8.ps1'", "Join-Path `$Root 'teste\validacao\blocos\validar_bloco8.ps1'")
    $updated = $updated.Replace('Join-Path $Root $batchFile', "Join-Path `$Root (Join-Path 'scripts\release' `$batchFile)")
    if ($updated -ne $content -and $PSCmdlet.ShouldProcess('scripts\Build-UGEE-Release.ps1', 'Atualizar referências aos utilitários de validação')) {
        [IO.File]::WriteAllText($buildRelease, $updated, $Utf8NoBom)
    }
}

# Os atalhos de release foram movidos para scripts/release; recalculam a raiz do projeto.
foreach ($batch in @('scripts\release\UGEE_RELEASE.bat', 'scripts\release\UGEE_RELEASE_DESKTOP.bat')) {
    $path = Join-Path $Root $batch
    if (Test-Path -LiteralPath $path -PathType Leaf) {
        $content = [IO.File]::ReadAllText($path)
        $updated = $content.Replace('set "ROOT=%~dp0"', 'set "ROOT=%~dp0..\..\"')
        if ($updated -ne $content -and $PSCmdlet.ShouldProcess($batch, 'Corrigir raiz nos atalhos de release')) {
            [IO.File]::WriteAllText($path, $updated, $Utf8NoBom)
        }
    }
}

# Atualiza a documentação sem depender da variante de barras usada no arquivo original.
$ffiDoc = Join-Path $Root 'teste\documentacao\BLOCO4_COMPATIBILIDADE_C_CPP.md'
if (Test-Path -LiteralPath $ffiDoc -PathType Leaf) {
    $content = [IO.File]::ReadAllText($ffiDoc)
    $updated = $content
    $updated = $updated.Replace('crates/ugee-ffi/tests/c_abi_smoke.c', 'teste/native/ffi/c_abi_smoke.c')
    $updated = $updated.Replace('crates/ugee-ffi/tests/cpp_raii_smoke.cpp', 'teste/native/ffi/cpp_raii_smoke.cpp')
    $updated = $updated.Replace('crates/ugee-ffi/integrar_bloco4.ps1', 'teste/validacao/bloco4/integrar_bloco4.ps1')
    $updated = $updated.Replace('crates\ugee-ffi\tests\c_abi_smoke.c', 'teste\native\ffi\c_abi_smoke.c')
    $updated = $updated.Replace('crates\ugee-ffi\tests\cpp_raii_smoke.cpp', 'teste\native\ffi\cpp_raii_smoke.cpp')
    $updated = $updated.Replace('crates\ugee-ffi\integrar_bloco4.ps1', 'teste\validacao\bloco4\integrar_bloco4.ps1')
    if ($updated -ne $content -and $PSCmdlet.ShouldProcess('teste\documentacao\BLOCO4_COMPATIBILIDADE_C_CPP.md', 'Atualizar caminhos da documentação C/C++')) {
        [IO.File]::WriteAllText($ffiDoc, $updated, $Utf8NoBom)
    }
}

# Atualiza instruções públicas e CI para a suíte Python centralizada.
$pythonReadme = Join-Path $Root 'python\README.md'
if (Test-Path -LiteralPath $pythonReadme -PathType Leaf) {
    $content = [IO.File]::ReadAllText($pythonReadme)
    $updated = $content.Replace('.\python\tests', '.\teste\python').Replace('./python/tests', './teste/python')
    if ($updated -ne $content -and $PSCmdlet.ShouldProcess('python\README.md', 'Atualizar caminho dos testes Python')) {
        [IO.File]::WriteAllText($pythonReadme, $updated, $Utf8NoBom)
    }
}
$mainReadme = Join-Path $Root 'README.md'
if (Test-Path -LiteralPath $mainReadme -PathType Leaf) {
    $content = [IO.File]::ReadAllText($mainReadme)
    $updated = $content.Replace('.\validar_bloco8.ps1', '.\teste\validacao\blocos\validar_bloco8.ps1')
    if ($updated -ne $content -and $PSCmdlet.ShouldProcess('README.md', 'Atualizar caminho do validador')) {
        [IO.File]::WriteAllText($mainReadme, $updated, $Utf8NoBom)
    }
}
$ciFile = Join-Path $Root '.github\workflows\ci.yml'
if (Test-Path -LiteralPath $ciFile -PathType Leaf) {
    $content = [IO.File]::ReadAllText($ciFile)
    $updated = $content.Replace('python -m unittest discover -s python/tests -v', 'python -m unittest discover -s teste/python -v')
    if ($updated -ne $content -and $PSCmdlet.ShouldProcess('.github\workflows\ci.yml', 'Atualizar caminho da suíte Python na CI')) {
        [IO.File]::WriteAllText($ciFile, $updated, $Utf8NoBom)
    }
}

# Limpa caches/metadados gerados do Python que não fazem parte do código-fonte.
$pythonRoot = Join-Path $Root 'python'
if (Test-Path -LiteralPath $pythonRoot -PathType Container) {
    foreach ($cache in @(Get-ChildItem -LiteralPath $pythonRoot -Directory -Recurse -Filter '__pycache__' -ErrorAction SilentlyContinue | Sort-Object FullName -Descending)) {
        if ($PSCmdlet.ShouldProcess($cache.FullName, 'Remover cache Python gerado')) {
            Remove-Item -LiteralPath $cache.FullName -Recurse -Force
        }
    }
    $eggInfo = Join-Path $pythonRoot 'ugee_ai.egg-info'
    if ((Test-Path -LiteralPath $eggInfo -PathType Container) -and $PSCmdlet.ShouldProcess($eggInfo, 'Remover metadados egg-info gerados')) {
        Remove-Item -LiteralPath $eggInfo -Recurse -Force
    }
}

# Remove caches Python que tenham sido trazidos junto com a suíte centralizada.
$centralPythonTests = Join-Path $TestRoot 'python'
if (Test-Path -LiteralPath $centralPythonTests -PathType Container) {
    foreach ($cache in @(Get-ChildItem -LiteralPath $centralPythonTests -Directory -Recurse -Filter '__pycache__' -ErrorAction SilentlyContinue | Sort-Object FullName -Descending)) {
        if ($PSCmdlet.ShouldProcess($cache.FullName, 'Remover cache Python gerado dentro de teste')) {
            Remove-Item -LiteralPath $cache.FullName -Recurse -Force
        }
    }
    foreach ($bytecode in @(Get-ChildItem -LiteralPath $centralPythonTests -File -Recurse -Include '*.pyc', '*.pyo' -ErrorAction SilentlyContinue)) {
        if ($PSCmdlet.ShouldProcess($bytecode.FullName, 'Remover bytecode Python gerado dentro de teste')) {
            Remove-Item -LiteralPath $bytecode.FullName -Force
        }
    }
}

# Registra caches Python globalmente no .gitignore e remove a antiga exceção da pasta de teste.
$gitignorePath = Join-Path $Root '.gitignore'
if (Test-Path -LiteralPath $gitignorePath -PathType Leaf) {
    $gitignore = [IO.File]::ReadAllText($gitignorePath)
    $gitignore = $gitignore.Replace('/userdata_bloco7_teste/', '')
    $cacheRules = "`r`n# Testes centralizados e caches gerados do Python`r`n**/__pycache__/`r`n**/*.py[cod]`r`n**/*.egg-info/`r`n"
    if (-not $gitignore.Contains('**/*.egg-info/')) { $gitignore += $cacheRules }
    if ($PSCmdlet.ShouldProcess('.gitignore', 'Atualizar regras de artefatos gerados')) {
        [IO.File]::WriteAllText($gitignorePath, $gitignore, $Utf8NoBom)
    }
}

# Remove apenas diretórios tests vazios depois da migração dos arquivos-fonte.
if (Test-Path -LiteralPath $cratesRoot -PathType Container) {
    foreach ($testsDirectory in @(Get-ChildItem -LiteralPath $cratesRoot -Directory -Recurse -Filter 'tests' -ErrorAction SilentlyContinue | Sort-Object FullName -Descending)) {
        if (-not (Get-ChildItem -LiteralPath $testsDirectory.FullName -Force | Select-Object -First 1)) {
            if ($PSCmdlet.ShouldProcess($testsDirectory.FullName, 'Remover pasta tests vazia')) {
                Remove-Item -LiteralPath $testsDirectory.FullName -Force
            }
        }
    }
}

# UGEE_ROOT_LAYOUT_V2 — mantém instaladores e arquivos locais fora da raiz.
$layoutInstallerNames = @('Install-UGEE.ps1', 'Install-UGEE-Desktop.ps1', 'Uninstall-UGEE.ps1', 'Update-UGEE.ps1')
foreach ($layoutName in $layoutInstallerNames) {
    $layoutSource = Join-Path $Root $layoutName
    $layoutDestination = Join-Path $Root (Join-Path 'scripts' $layoutName)
    if (Test-Path -LiteralPath $layoutSource -PathType Leaf) {
        $layoutScriptsRoot = Join-Path $Root 'scripts'
        New-Item -ItemType Directory -Path $layoutScriptsRoot -Force | Out-Null
        if (-not (Test-Path -LiteralPath $layoutDestination -PathType Leaf)) {
            Move-Item -LiteralPath $layoutSource -Destination $layoutDestination
        } else {
            $left = (Get-FileHash -LiteralPath $layoutSource -Algorithm SHA256).Hash
            $right = (Get-FileHash -LiteralPath $layoutDestination -Algorithm SHA256).Hash
            if ($left -eq $right) {
                Remove-Item -LiteralPath $layoutSource -Force
            } else {
                $archiveDir = Join-Path $TestRoot 'historico\scripts-raiz'
                New-Item -ItemType Directory -Path $archiveDir -Force | Out-Null
                $archive = Join-Path $archiveDir ($layoutName + '.' + (Get-Date -Format 'yyyyMMdd-HHmmss-fff') + '.legacy')
                Move-Item -LiteralPath $layoutSource -Destination $archive
            }
        }
    }
}
$layoutPlatformsSource = Join-Path $Root 'platforms.json'
if (Test-Path -LiteralPath $layoutPlatformsSource -PathType Leaf) {
    $layoutPlatformsDirectory = Join-Path $TestRoot 'artefatos\locais'
    New-Item -ItemType Directory -Path $layoutPlatformsDirectory -Force | Out-Null
    $layoutPlatformsDestination = Join-Path $layoutPlatformsDirectory 'platforms.json'
    if (-not (Test-Path -LiteralPath $layoutPlatformsDestination -PathType Leaf)) {
        Move-Item -LiteralPath $layoutPlatformsSource -Destination $layoutPlatformsDestination
    } else {
        $left = (Get-FileHash -LiteralPath $layoutPlatformsSource -Algorithm SHA256).Hash
        $right = (Get-FileHash -LiteralPath $layoutPlatformsDestination -Algorithm SHA256).Hash
        if ($left -eq $right) {
            Remove-Item -LiteralPath $layoutPlatformsSource -Force
        } else {
            $archive = Join-Path $layoutPlatformsDirectory ('platforms.' + (Get-Date -Format 'yyyyMMdd-HHmmss-fff') + '.json')
            Move-Item -LiteralPath $layoutPlatformsSource -Destination $archive
        }
    }
}
Write-Host ''
Write-Host '[UGEE] Reorganização concluída.' -ForegroundColor Green
Write-Host "[UGEE] Pasta central: $TestRoot"
Write-Host '[UGEE] A raiz mantém manifests, README e launcher; instaladores ficam em scripts/.'
Write-Host '[UGEE] Testes inline #[cfg(test)] continuam nos módulos Rust; os arquivos independentes foram centralizados em teste/.'
Write-Host '[UGEE] Referências Rust include_str! e caminhos dos fixtures foram atualizados para teste/.'
Write-Host '[UGEE] Nenhum build, cargo test, npm ou validação foi executado por este organizador.'
