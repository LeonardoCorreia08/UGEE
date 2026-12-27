param(
    [switch]$SkipPython,
    [switch]$SkipDesktop,
    [switch]$CleanDesktopDependencies,
    [switch]$BuildDesktopBundle,
    [switch]$RunHardwareSmoke,
    [switch]$RunClippy,
    [switch]$RunNativeInterop,
    [string]$ReportPath = '.\teste\artefatos\validation\bloco8-validation.json'
)

$ErrorActionPreference = 'Stop'
$Root = (Resolve-Path (Join-Path $PSScriptRoot '..\..\..')).Path
Set-Location $Root
$steps = [System.Collections.Generic.List[object]]::new()
$started = [DateTime]::UtcNow

function Invoke-UgeeStep {
    param([Parameter(Mandatory = $true)][string]$Name, [Parameter(Mandatory = $true)][scriptblock]$Action)
    Write-Host "[UGEE] $Name" -ForegroundColor Cyan
    $watch = [Diagnostics.Stopwatch]::StartNew()
    & $Action
    $code = $LASTEXITCODE
    $watch.Stop()
    if ($code -ne 0) { throw "Falha na etapa '$Name' (exit code $code)." }
    $script:steps.Add([pscustomobject]@{ name = $Name; status = 'passed'; elapsedMilliseconds = $watch.ElapsedMilliseconds })
}

Invoke-UgeeStep 'cargo fmt --all -- --check' { cargo fmt --all -- --check }
Invoke-UgeeStep 'cargo check --workspace --all-targets' { cargo check --workspace --all-targets }
Invoke-UgeeStep 'cargo test --workspace' { cargo test --workspace }

if (-not $SkipDesktop) {
    $desktopRoot = Join-Path $Root 'desktop'
    $desktopCargo = Join-Path $desktopRoot 'src-tauri\Cargo.toml'
    $packageJson = Join-Path $desktopRoot 'package.json'
    $packageLock = Join-Path $desktopRoot 'package-lock.json'
    if (-not (Test-Path -LiteralPath $desktopCargo -PathType Leaf) -or
        -not (Test-Path -LiteralPath $packageJson -PathType Leaf) -or
        -not (Test-Path -LiteralPath $packageLock -PathType Leaf)) {
        throw 'Projeto desktop incompleto: esperado desktop/package.json, package-lock.json e src-tauri/Cargo.toml.'
    }
    if (-not (Get-Command npm -ErrorAction SilentlyContinue)) { throw 'Node.js/npm não encontrado; instale Node.js 22 LTS ou use -SkipDesktop para validação parcial.' }
    Push-Location $desktopRoot
    try {
        if ($CleanDesktopDependencies -or -not (Test-Path -LiteralPath (Join-Path $desktopRoot 'node_modules') -PathType Container)) {
            Invoke-UgeeStep 'Desktop: npm ci (dependências travadas pelo package-lock)' { npm ci --no-audit --no-fund }
        }
        Invoke-UgeeStep 'Desktop: TypeScript + Vite build' { npm run build }
        Invoke-UgeeStep 'Desktop Rust: rustfmt check' { cargo fmt --manifest-path .\src-tauri\Cargo.toml -- --check }
        Invoke-UgeeStep 'Desktop Rust: cargo check' { cargo check --manifest-path .\src-tauri\Cargo.toml --all-targets }
        Invoke-UgeeStep 'Desktop Rust: cargo test' { cargo test --manifest-path .\src-tauri\Cargo.toml }
        if ($BuildDesktopBundle) {
            Invoke-UgeeStep 'Desktop: Tauri bundle MSI/NSIS' { npm run tauri -- build }
        }
    }
    finally { Pop-Location }
}

if ($RunClippy) {
    Invoke-UgeeStep 'cargo clippy --workspace --all-targets' { cargo clippy --workspace --all-targets }
}

if (-not $SkipPython) {
    $venvPython = Join-Path $Root '.venv-ai\Scripts\python.exe'
    if (Test-Path -LiteralPath $venvPython) { $Python = $venvPython } else {
        $pythonCommand = Get-Command python -ErrorAction SilentlyContinue
        if (-not $pythonCommand) { throw 'Python não encontrado. Instale o ambiente de IA ou execute com -SkipPython.' }
        $Python = $pythonCommand.Source
    }
    $env:PYTHONPATH = Join-Path $Root 'python'
    Invoke-UgeeStep 'Python: imports e testes unitários' { & $Python -m unittest discover -s (Join-Path $Root 'teste\python') -v }
    Invoke-UgeeStep 'Python/PyTorch: diagnóstico CPU/GPU' { & $Python -m ugee_ai.cli diagnostics }
    Invoke-UgeeStep 'Rust/Python: diagnóstico integrado de IA' { cargo run -p ugee-ai --example ai_diagnostics }
    Invoke-UgeeStep 'Rust/Python: processamento de frame em CPU/GPU' { cargo run -p ugee-ai --example ai_frame_smoke }
}

if ($RunHardwareSmoke) {
    Invoke-UgeeStep 'wgpu: diagnóstico de adaptadores' { cargo run -p ugee-renderer --example gpu_diagnostics }
    Invoke-UgeeStep 'wgpu: renderização offscreen' { cargo run -p ugee-renderer --example render_smoke }
}

if ($RunNativeInterop) {
    $interop = Join-Path $Root 'teste\validacao\bloco4\integrar_bloco4.ps1'
    if (-not (Test-Path -LiteralPath $interop)) { throw 'Script de integração C/C++ não encontrado.' }
    Invoke-UgeeStep 'Interoperabilidade C/C++ (MSVC/CMake)' { & $interop }
}

$report = [ordered]@{
    product = 'UGEE'
    block = 8
    startedAtUtc = $started.ToString('o')
    completedAtUtc = [DateTime]::UtcNow.ToString('o')
    status = 'passed'
    desktopIncludedInValidation = (-not $SkipDesktop)
    pythonIncludedInValidation = (-not $SkipPython)
    hardwareSmokeExecuted = [bool]$RunHardwareSmoke
    steps = @($steps)
}
$fullReport = [IO.Path]::GetFullPath($ReportPath)
New-Item -ItemType Directory -Path (Split-Path -Parent $fullReport) -Force | Out-Null
$report | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath $fullReport -Encoding UTF8
Write-Host '[UGEE] Validação automatizada do Bloco 8 concluída.' -ForegroundColor Green
Write-Host "[UGEE] Relatório: $fullReport"
Write-Host 'Para validar hardware: .\teste\validacao\blocos\validar_bloco8.ps1 -RunHardwareSmoke'
Write-Host 'Para gerar MSI/NSIS: .\teste\validacao\blocos\validar_bloco8.ps1 -BuildDesktopBundle'
