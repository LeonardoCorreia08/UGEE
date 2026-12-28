[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [ValidateSet('Original', 'AprimoradoHD', 'CRTClassico', 'Evolucao')]
    [string]$Perfil,

    [string]$UgeeRoot
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

if ([string]::IsNullOrWhiteSpace($UgeeRoot)) {
    $UgeeRoot = [System.IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..\..'))
}
else {
    $UgeeRoot = [System.IO.Path]::GetFullPath($UgeeRoot)
}

$configPath = Join-Path $PSScriptRoot 'retroarch-atari2600.cfg'
$shaderDirectory = Join-Path $PSScriptRoot 'shaders'
$hdPresetPath = Join-Path $shaderDirectory 'ugee-atari2600-hd.slangp'
$crtPresetPath = Join-Path $shaderDirectory 'ugee-atari2600-crt.slangp'
$hdShaderSource = Join-Path $UgeeRoot 'RetroArch\shaders\shaders_slang\pixel-art-scaling\shaders\sharp-bilinear.slang'
$crtShaderSource = Join-Path $UgeeRoot 'RetroArch\shaders\shaders_slang\crt\shaders\crt-easymode.slang'

if (-not (Test-Path -LiteralPath $configPath -PathType Leaf)) {
    throw "Perfil base do Atari não encontrado: $configPath"
}

$shaderPath = ''
$shaderEnabled = 'false'
$integerScale = 'false'
switch ($Perfil) {
    'Original' {
        $integerScale = 'true'
    }
    'AprimoradoHD' {
        if (-not (Test-Path -LiteralPath $hdPresetPath -PathType Leaf)) {
            throw "Preset Aprimorado HD não encontrado: $hdPresetPath"
        }
        if (-not (Test-Path -LiteralPath $hdShaderSource -PathType Leaf)) {
            throw "Shader Sharp Bilinear não encontrado. Esperado em: $hdShaderSource"
        }
        $shaderPath = (Resolve-Path -LiteralPath $hdPresetPath).Path
        $shaderEnabled = 'true'
    }
    'CRTClassico' {
        if (-not (Test-Path -LiteralPath $crtPresetPath -PathType Leaf)) {
            throw "Preset CRT do UGEE não encontrado: $crtPresetPath"
        }
        if (-not (Test-Path -LiteralPath $crtShaderSource -PathType Leaf)) {
            throw "Shader CRT EasyMode não encontrado. Esperado em: $crtShaderSource"
        }
        $shaderPath = (Resolve-Path -LiteralPath $crtPresetPath).Path
        $shaderEnabled = 'true'
    }
    'Evolucao' {
        # Evolução depende de sprites/cenários próprios do jogo. Até o pacote
        # de assets existir, não aplicar um filtro genérico e não alterar a paleta.
        $integerScale = 'false'
    }
}

# Guarda a configuração anterior somente na primeira execução.
$backupPath = "$configPath.bak"
if (-not (Test-Path -LiteralPath $backupPath -PathType Leaf)) {
    Copy-Item -LiteralPath $configPath -Destination $backupPath
}

function Set-ConfigValue {
    param(
        [System.Collections.Generic.List[string]]$Lines,
        [string]$Key,
        [string]$Value
    )

    $pattern = '^\s*' + [regex]::Escape($Key) + '\s*='
    $replacement = '{0} = "{1}"' -f $Key, $Value.Replace('"', '\"')
    $firstIndex = -1
    for ($index = 0; $index -lt $Lines.Count; $index++) {
        if ([regex]::IsMatch($Lines[$index], $pattern, [System.Text.RegularExpressions.RegexOptions]::IgnoreCase)) {
            if ($firstIndex -lt 0) {
                $firstIndex = $index
                $Lines[$index] = $replacement
            }
            else {
                $Lines.RemoveAt($index)
                $index--
            }
        }
    }
    if ($firstIndex -lt 0) {
        [void]$Lines.Add($replacement)
    }
}

$lines = [System.Collections.Generic.List[string]]::new([System.IO.File]::ReadAllLines($configPath))
Set-ConfigValue -Lines $lines -Key 'video_aspect_ratio_auto' -Value 'true'
Set-ConfigValue -Lines $lines -Key 'video_smooth' -Value 'false'
Set-ConfigValue -Lines $lines -Key 'video_scale_integer' -Value $integerScale
Set-ConfigValue -Lines $lines -Key 'video_shader_enable' -Value $shaderEnabled
Set-ConfigValue -Lines $lines -Key 'video_shader' -Value $shaderPath

$contents = [System.String]::Join("`r`n", $lines.ToArray()) + "`r`n"
[System.IO.File]::WriteAllText($configPath, $contents, [System.Text.UTF8Encoding]::new($false))

# Valida o estado efetivamente gravado e impede um falso sucesso.
$written = [System.IO.File]::ReadAllText($configPath)
$expected = @{
    video_aspect_ratio_auto = 'true'
    video_smooth = 'false'
    video_scale_integer = $integerScale
    video_shader_enable = $shaderEnabled
    video_shader = $shaderPath
}
foreach ($key in $expected.Keys) {
    $pattern = '(?m)^\s*' + [regex]::Escape($key) + '\s*=\s*"(?<value>[^"]*)"\s*$'
    $match = [regex]::Match($written, $pattern)
    if (-not $match.Success -or $match.Groups['value'].Value -ne $expected[$key]) {
        throw "Validação pós-gravação falhou para $key."
    }
}

Write-Host "Perfil gráfico do Atari 2600 selecionado: $Perfil" -ForegroundColor Green
Write-Host "Configuração aplicada: $configPath"
Write-Host "Backup anterior: $backupPath"
Write-Host 'Feche o jogo e inicie a ROM novamente pelo UGEE para aplicar o perfil.'

if ($Perfil -eq 'AprimoradoHD') {
    Write-Host 'Aprimorado HD: Sharp Bilinear ativo; pixel art preservada, sem filtro bilinear comum.' -ForegroundColor Cyan
}
elseif ($Perfil -eq 'CRTClassico') {
    Write-Host 'CRT Clássico: scanlines e máscara RGB sutis, com gamma neutra.' -ForegroundColor Cyan
}
elseif ($Perfil -eq 'Evolucao') {
    Write-Warning 'Evolução ainda aguarda sprites e cenários remasterizados específicos do jogo. Nenhum filtro genérico foi aplicado.'
}
