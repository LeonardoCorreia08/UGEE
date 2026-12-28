[CmdletBinding()]
param(
    [string]$Root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path,
    [string]$RomPath = '',
    [string]$ExpectedRomSha256 = '70EBDFB9F001A309E467C01FD07F1FAE2B61DA2FE3AE52DF850F7FA2C0094860'
)
$ErrorActionPreference = 'Stop'
$Root = (Resolve-Path -LiteralPath $Root).Path
$RetroArch = Join-Path $Root 'RetroArch\retroarch.exe'
$Stella = Join-Path $Root 'RetroArch\cores\stella_libretro.dll'
$Proxy = Join-Path $Root 'RetroArch\cores\ugee_stella_evolution_libretro.dll'
$GameDirectory = Join-Path $Root 'emuladores\atari2600\evolution\enduro'
$Assets = Join-Path $GameDirectory 'live\assets'
$BaseConfig = Join-Path $Root 'emuladores\atari2600\retroarch-atari2600.cfg'

foreach ($assetName in @('scene-base.rgb', 'player-left.rgba', 'player-straight.rgba', 'player-right.rgba', 'rival-yellow.rgba', 'rival-green.rgba', 'rival-red.rgba', 'rival-silver.rgba')) {
    $path = Join-Path $Assets $assetName
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) { throw "Asset obrigatório ausente: $path" }
}
foreach ($path in @($RetroArch, $Stella, $BaseConfig)) {
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) { throw "Arquivo necessário não encontrado: $path" }
}
$runningRetroArch = Get-Process -Name 'retroarch' -ErrorAction SilentlyContinue
if ($runningRetroArch) { throw 'Feche todas as janelas do RetroArch antes de iniciar a sessão UGEE Evolução IA.' }

if ([string]::IsNullOrWhiteSpace($RomPath)) {
    $romDirectory = Join-Path $Root 'roms\atari2600'
    $romCandidates = @(Get-ChildItem -LiteralPath $romDirectory -File -Recurse -ErrorAction SilentlyContinue |
        Where-Object { ($_.Extension.ToLowerInvariant() -in @('.a26', '.bin')) -and ($_.BaseName -match '(?i)Enduro') })
    if ($romCandidates.Count -eq 0) { throw "Não encontrei a ROM Enduro em $romDirectory. Informe -RomPath com o caminho da ROM." }
    if (-not [string]::IsNullOrWhiteSpace($ExpectedRomSha256)) {
        $rom = $null
        foreach ($candidate in $romCandidates) {
            $candidateHash = (Get-FileHash -LiteralPath $candidate.FullName -Algorithm SHA256).Hash
            if ($candidateHash -eq $ExpectedRomSha256.ToUpperInvariant()) { $rom = $candidate; break }
        }
        if (-not $rom) {
            $found = ($romCandidates | ForEach-Object { "$(($_.FullName)) [$((Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash)]" }) -join [Environment]::NewLine
            throw "Nenhuma ROM Enduro encontrada corresponde ao SHA-256 validado ($ExpectedRomSha256). Candidatas:`n$found`nInforme -RomPath e, se for outra edição, -ExpectedRomSha256 com o hash correto."
        }
    } else {
        $rom = $romCandidates | Select-Object -First 1
    }
    $RomPath = $rom.FullName
} elseif (-not [IO.Path]::IsPathRooted($RomPath)) {
    $RomPath = Join-Path $Root $RomPath
}
$RomPath = (Resolve-Path -LiteralPath $RomPath).Path
if (-not [string]::IsNullOrWhiteSpace($ExpectedRomSha256)) {
    $actualRomSha256 = (Get-FileHash -LiteralPath $RomPath -Algorithm SHA256).Hash
    if ($actualRomSha256 -ne $ExpectedRomSha256.ToUpperInvariant()) {
        throw "SHA-256 da ROM não corresponde à referência Enduro validada. Esperado: $ExpectedRomSha256. Encontrado: $actualRomSha256. Use -ExpectedRomSha256 com o hash da sua ROM, se estiver usando outra edição."
    }
}
if ([IO.Path]::GetExtension($RomPath).ToLowerInvariant() -notin @('.a26', '.bin')) { throw "Extensão de ROM não suportada para este script: $RomPath" }

# Migra apenas os materiais Enduro conhecidos da versão anterior.
# Não toca em userdata nem move arquivos desconhecidos do usuário.
$legacyReferences = Join-Path $Root 'referencias'
$gameReferences = Join-Path $GameDirectory 'referencias'
$knownReferenceNames = @(
    'enduro-captura-real-pelo-callback.png',
    'enduro-callback-tres-estados.png',
    'enduro-callback-tres-estados.gif',
    'enduro-controle-tres-estados-na-reta.png',
    'enduro-controle-tres-estados-na-reta.gif',
    'enduro-curva-esquerda.png',
    'enduro-reta.png',
    'enduro-curva-direita.png'
)
if (Test-Path -LiteralPath $legacyReferences -PathType Container) {
    $legacyItems = @(Get-ChildItem -LiteralPath $legacyReferences -File | Where-Object { $_.Name -in $knownReferenceNames })
    if ($legacyItems.Count -gt 0) {
        New-Item -ItemType Directory -Force -Path $gameReferences | Out-Null
        foreach ($item in $legacyItems) {
            $target = Join-Path $gameReferences $item.Name
            if (Test-Path -LiteralPath $target -PathType Leaf) {
                # A prévia incluída neste pacote é a versão atual; descarta apenas
                # o duplicado conhecido que veio da pasta raiz antiga.
                Remove-Item -LiteralPath $item.FullName -Force
            } else {
                Move-Item -LiteralPath $item.FullName -Destination $target
            }
        }
    }
    $remainingReferences = @(Get-ChildItem -LiteralPath $legacyReferences -Force)
    if ($remainingReferences.Count -eq 0) {
        Remove-Item -LiteralPath $legacyReferences -Force
    }
}
$legacyDocs = Join-Path $Root 'docs'
$gameDocs = Join-Path $GameDirectory 'documentacao'
$knownDocNames = @('ARQUITETURA-LIVE-PROXY.md', 'VALIDACAO-LIVE-PROXY.json')
if (Test-Path -LiteralPath $legacyDocs -PathType Container) {
    $legacyDocItems = @(Get-ChildItem -LiteralPath $legacyDocs -File | Where-Object { $_.Name -in $knownDocNames })
    if ($legacyDocItems.Count -gt 0) {
        New-Item -ItemType Directory -Force -Path $gameDocs | Out-Null
        foreach ($item in $legacyDocItems) {
            $target = Join-Path $gameDocs $item.Name
            if (Test-Path -LiteralPath $target -PathType Leaf) {
                # Mantém a documentação atual do pacote e remove o duplicado antigo conhecido.
                Remove-Item -LiteralPath $item.FullName -Force
            } else {
                Move-Item -LiteralPath $item.FullName -Destination $target
            }
        }
    }
    $remainingDocs = @(Get-ChildItem -LiteralPath $legacyDocs -Force)
    if ($remainingDocs.Count -eq 0) {
        Remove-Item -LiteralPath $legacyDocs -Force
    }
}

# Compila apenas o proxy de vídeo C++; não compila a aplicação desktop/Tauri.
& (Join-Path $PSScriptRoot 'Build-UGEE-Stella-Evolution-Proxy.ps1') -Root $Root -Force
if (-not (Test-Path -LiteralPath $Proxy -PathType Leaf)) { throw "Ponte Libretro não encontrada após a compilação: $Proxy" }

# Perfil privado por ROM: fica dentro da pasta Enduro; não cria diretórios na raiz nem altera userdata.
$hash = (Get-FileHash -LiteralPath $RomPath -Algorithm SHA256).Hash.ToLowerInvariant().Substring(0, 16)
$configPath = Join-Path $GameDirectory "retroarch-evolution-$hash.cfg"
$base = [IO.File]::ReadAllText($BaseConfig)
$override = @'

# UGEE Evolução IA - exclusivo desta ROM.
# A composição HD é feita pelo proxy Libretro em cada frame.
video_shader_enable = "false"
video_smooth = "false"
video_scale_integer = "false"
# Controles exclusivos desta ROM: Z acelera (RetroPad B), setas trocam de faixa.
input_player1_b = "z"
input_player1_left = "left"
input_player1_right = "right"
config_save_on_exit = "false"
'@
$tempConfig = "$configPath.$PID.tmp"
[IO.File]::WriteAllText($tempConfig, $base + $override, [Text.UTF8Encoding]::new($false))
if (Test-Path -LiteralPath $configPath) {
    $backup = "$configPath.bak"
    if (-not (Test-Path -LiteralPath $backup)) { Copy-Item -LiteralPath $configPath -Destination $backup }
    Remove-Item -LiteralPath $configPath -Force
}
Move-Item -LiteralPath $tempConfig -Destination $configPath -Force

$previousCore = $env:UGEE_STELLA_CORE
$previousAssets = $env:UGEE_ENDURO_ASSETS
try {
    $env:UGEE_STELLA_CORE = $Stella
    $env:UGEE_ENDURO_ASSETS = $Assets
    Write-Host 'UGEE · ENDURO · EVOLUÇÃO IA' -ForegroundColor Cyan
    Write-Host "ROM: $RomPath"
    Write-Host "Core proxy: $Proxy"
    Write-Host 'Stella original: preservado; carregado internamente pelo proxy.'
    Write-Host 'Controles: Z = acelerar | seta esquerda/direita = trocar uma faixa por toque.'
    Write-Host 'Controle analógico X e D-pad esquerdo/direito também são aceitos.'
    Write-Host 'Pista: começa no horizonte do gramado; asfalto no mesmo plano do terreno.'
    Write-Host 'Carro F1: curva esquerda / reta / curva direita; pista e cenário HD por frame.'
    Write-Host 'HUD: pontuação original do jogo, sem valores inventados.'
    Write-Host 'Feche o RetroArch normalmente para retornar ao PowerShell.'
    & $RetroArch -f "--appendconfig=$configPath" -L $Proxy $RomPath
    if ($LASTEXITCODE -ne 0) { throw "RetroArch encerrou com código $LASTEXITCODE." }
}
finally {
    if ($null -eq $previousCore) { Remove-Item Env:UGEE_STELLA_CORE -ErrorAction SilentlyContinue } else { $env:UGEE_STELLA_CORE = $previousCore }
    if ($null -eq $previousAssets) { Remove-Item Env:UGEE_ENDURO_ASSETS -ErrorAction SilentlyContinue } else { $env:UGEE_ENDURO_ASSETS = $previousAssets }
}
