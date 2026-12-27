[CmdletBinding()]
param(
    [Parameter(Mandatory = $true, Position = 0)]
    [ValidateNotNullOrEmpty()]
    [string]$RomPath,

    [string]$UgeeRoot,
    [ValidateSet('stella', 'stella2014')]
    [string]$Core = 'stella',
    [string]$RetroArchPath,
    [string]$StellaCorePath,
    [switch]$Launch
)

$ErrorActionPreference = 'Stop'

function Write-Check {
    param([string]$Label, [bool]$Passed, [string]$Detail = '')
    if ($Passed) { Write-Host "[OK]   $Label" -ForegroundColor Green }
    else { Write-Host "[FALHA] $Label" -ForegroundColor Red }
    if ($Detail) { Write-Host "       $Detail" }
}

function Add-Candidate {
    param([System.Collections.Generic.List[string]]$List, [string]$Value)
    if (-not [string]::IsNullOrWhiteSpace($Value) -and -not $List.Contains($Value)) {
        [void]$List.Add($Value)
    }
}

function Resolve-FirstFile {
    param([System.Collections.Generic.List[string]]$Candidates)
    foreach ($candidate in $Candidates) {
        if (Test-Path -LiteralPath $candidate -PathType Leaf) {
            return (Resolve-Path -LiteralPath $candidate).Path
        }
    }
    return $null
}

try {
    if ([string]::IsNullOrWhiteSpace($UgeeRoot)) {
        $UgeeRoot = [System.IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..\..'))
    }
    else { $UgeeRoot = [System.IO.Path]::GetFullPath($UgeeRoot) }

    Write-Host ''
    Write-Host 'UGEE - Atari 2600 environment check' -ForegroundColor Cyan
    Write-Host "UGEE root: $UgeeRoot"
    Write-Host "Core:      $Core"
    Write-Host ''

    if (-not [System.IO.Path]::IsPathRooted($RomPath)) {
        $RomPath = Join-Path (Get-Location).Path $RomPath
    }
    $resolvedRom = $null
    if (Test-Path -LiteralPath $RomPath -PathType Leaf) {
        $resolvedRom = (Resolve-Path -LiteralPath $RomPath).Path
    }
    Write-Check -Label 'ROM file found' -Passed ([bool]$resolvedRom) -Detail $(if ($resolvedRom) { $resolvedRom } else { $RomPath })
    if (-not $resolvedRom) { throw 'ROM file not found. Check the path.' }

    $romSize = (Get-Item -LiteralPath $resolvedRom).Length
    Write-Check -Label 'ROM size' -Passed ($romSize -gt 0) -Detail "$romSize bytes"
    if ($romSize -le 0) { throw 'ROM file is empty.' }

    # Shared RetroArch executable at the UGEE root.
    $retroCandidates = New-Object 'System.Collections.Generic.List[string]'
    Add-Candidate $retroCandidates $RetroArchPath
    Add-Candidate $retroCandidates $env:UGEE_RETROARCH_EXE
    Add-Candidate $retroCandidates (Join-Path $UgeeRoot 'RetroArch\retroarch.exe')
    Add-Candidate $retroCandidates (Join-Path $UgeeRoot 'RetroArch-Win64\retroarch.exe')
    Add-Candidate $retroCandidates (Join-Path $UgeeRoot 'retroarch.exe')
    $retroCommand = Get-Command 'retroarch.exe' -ErrorAction SilentlyContinue
    if (-not $retroCommand) { $retroCommand = Get-Command 'retroarch' -ErrorAction SilentlyContinue }
    if ($retroCommand -and $retroCommand.Source) { Add-Candidate $retroCandidates $retroCommand.Source }

    $resolvedRetro = Resolve-FirstFile $retroCandidates
    Write-Check -Label 'Root RetroArch executable found' -Passed ([bool]$resolvedRetro) -Detail $(if ($resolvedRetro) { $resolvedRetro } else { 'Expected: <UGEE root>\RetroArch\retroarch.exe' })
    if (-not $resolvedRetro) { throw 'retroarch.exe not found.' }

    # The platform-local core is preferred; RetroArch\cores remains a fallback.
    $coreFile = if ($Core -eq 'stella2014') { 'stella2014_libretro.dll' } else { 'stella_libretro.dll' }
    $coreCandidates = New-Object 'System.Collections.Generic.List[string]'
    Add-Candidate $coreCandidates $StellaCorePath
    Add-Candidate $coreCandidates $env:UGEE_STELLA_CORE
    Add-Candidate $coreCandidates (Join-Path (Join-Path $UgeeRoot 'emuladores\atari2600') $coreFile)
    if ($env:UGEE_RETROARCH_CORES_DIR) {
        Add-Candidate $coreCandidates (Join-Path $env:UGEE_RETROARCH_CORES_DIR $coreFile)
    }
    Add-Candidate $coreCandidates (Join-Path (Split-Path -Parent $resolvedRetro) (Join-Path 'cores' $coreFile))

    $resolvedCore = Resolve-FirstFile $coreCandidates
    Write-Check -Label "Platform core found ($coreFile)" -Passed ([bool]$resolvedCore) -Detail $(if ($resolvedCore) { $resolvedCore } else { 'Expected: <UGEE root>\emuladores\atari2600\' + $coreFile })
    if (-not $resolvedCore) { throw "Core not found: $coreFile" }

    # Per-platform config enables fullscreen and unmuted audio without changing
    # the shared RetroArch configuration file.
    $avConfig = Join-Path $UgeeRoot 'emuladores\atari2600\retroarch-atari2600.cfg'
    $resolvedAvConfig = $null
    if (Test-Path -LiteralPath $avConfig -PathType Leaf) {
        $resolvedAvConfig = (Resolve-Path -LiteralPath $avConfig).Path
    }
    Write-Check -Label 'Atari fullscreen/audio profile found' -Passed ([bool]$resolvedAvConfig) -Detail $(if ($resolvedAvConfig) { $resolvedAvConfig } else { $avConfig })
    if (-not $resolvedAvConfig) { throw 'Atari 2600 video/audio profile is missing. Extract the updated UGEE package.' }

    $configText = Get-Content -LiteralPath $resolvedAvConfig -Raw
    $requiredSettings = @(
        'video_fullscreen\s*=\s*"true"',
        'video_windowed_fullscreen\s*=\s*"true"',
        'audio_enable\s*=\s*"true"',
        'audio_mute_enable\s*=\s*"false"',
        'audio_mixer_mute_enable\s*=\s*"false"',
        'audio_volume\s*=\s*0\.0',
        'audio_mixer_volume\s*=\s*0\.0',
        'config_save_on_exit\s*=\s*"false"'
    )
    foreach ($pattern in $requiredSettings) {
        if ($configText -notmatch $pattern) {
            throw "Atari video/audio profile is missing required setting: $pattern"
        }
    }

    $argumentList = @(
        '-f',
        ('--appendconfig="{0}"' -f $resolvedAvConfig),
        '-L',
        ('"{0}"' -f $resolvedCore),
        ('"{0}"' -f $resolvedRom)
    )
    $commandLine = '"{0}" {1}' -f $resolvedRetro, ($argumentList -join ' ')

    Write-Host ''
    Write-Host 'Configuration is ready.' -ForegroundColor Green
    Write-Host 'Fullscreen: enabled'
    Write-Host 'Audio:      enabled / unmuted'
    Write-Host 'Command to be launched:'
    Write-Host $commandLine

    if ($Launch) {
        Write-Host ''
        Write-Host 'Starting ROM directly in RetroArch...' -ForegroundColor Cyan
        $process = Start-Process -FilePath $resolvedRetro -ArgumentList $argumentList -WorkingDirectory $UgeeRoot -PassThru
        Write-Check -Label 'RetroArch process started' -Passed ($null -ne $process) -Detail $(if ($process) { "PID $($process.Id)" } else { '' })
        Write-Host 'This direct test checks RetroArch + Stella. It does not yet validate launching from the UGEE interface.' -ForegroundColor Yellow
    }
    else {
        Write-Host ''
        Write-Host 'Add -Launch to test the fullscreen and audio settings.' -ForegroundColor Yellow
    }
}
catch {
    Write-Host ''
    Write-Host "Check stopped: $($_.Exception.Message)" -ForegroundColor Red
    exit 1
}
