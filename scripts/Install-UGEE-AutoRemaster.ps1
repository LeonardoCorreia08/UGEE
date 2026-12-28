[CmdletBinding()]
param(
    [string]$Root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
)

$ErrorActionPreference = 'Stop'

function Replace-Once {
    param([string]$Text, [string]$Old, [string]$New, [string]$Label)
    $index = $Text.IndexOf($Old, [StringComparison]::Ordinal)
    if ($index -lt 0) { throw "Não encontrei o ponto de integração: $Label" }
    if ($Text.IndexOf($Old, $index + $Old.Length, [StringComparison]::Ordinal) -ge 0) {
        throw "O ponto de integração '$Label' aparece mais de uma vez; nenhuma alteração foi gravada."
    }
    return $Text.Substring(0, $index) + $New + $Text.Substring($index + $Old.Length)
}

function Write-Utf8NoBom {
    param([string]$Path, [string]$Content)
    $encoding = [System.Text.UTF8Encoding]::new($false)
    [System.IO.File]::WriteAllText($Path, $Content, $encoding)
}

$libPath = Join-Path $Root 'desktop\src-tauri\src\lib.rs'
$htmlPath = Join-Path $Root 'desktop\index.html'
$mainPath = Join-Path $Root 'desktop\src\main.ts'
$cssPath = Join-Path $Root 'desktop\src\style.css'
$modulePath = Join-Path $Root 'desktop\src-tauri\src\remaster.rs'
$pythonModule = Join-Path $Root 'python\ugee_ai\remaster.py'
foreach ($required in @($libPath, $htmlPath, $mainPath, $cssPath, $modulePath, $pythonModule)) {
    if (-not (Test-Path -LiteralPath $required -PathType Leaf)) { throw "Arquivo necessário não encontrado: $required" }
}

# Prepare every edit in memory first. A missing marker aborts before any file is written.
$libOriginal = [System.IO.File]::ReadAllText($libPath)
$lib = $libOriginal
if (-not $lib.Contains('mod remaster;')) {
    $lib = Replace-Once $lib 'mod atari2600;' ('mod atari2600;' + [Environment]::NewLine + 'mod remaster;') 'declaração do módulo Tauri remaster'
}
$handlerStart = $lib.IndexOf('tauri::generate_handler![')
if ($handlerStart -lt 0) { throw 'Não encontrei tauri::generate_handler! no lib.rs.' }
$handlerEnd = $lib.IndexOf('])', $handlerStart, [StringComparison]::Ordinal)
if ($handlerEnd -lt 0) { throw 'Não encontrei o fim de generate_handler! no lib.rs.' }
$handler = $lib.Substring($handlerStart, $handlerEnd - $handlerStart)
if (-not $handler.Contains('remaster::start_hd_remaster')) {
    $handlerInsertion = @'
            load_input_profiles,
            remaster::start_hd_remaster,
            remaster::get_hd_remaster_status,
            remaster::activate_hd_remaster,
'@
    $handlerNew = Replace-Once $handler '            load_input_profiles,' $handlerInsertion 'registro dos comandos do remaster'
    $lib = $lib.Substring(0, $handlerStart) + $handlerNew + $lib.Substring($handlerEnd)
}

$htmlOriginal = [System.IO.File]::ReadAllText($htmlPath)
$html = $htmlOriginal
if (-not $html.Contains('id="visual-profile-select"')) {
    $visualMarkup = @'
                    <div class="visual-remaster-control">
                      <label>
                        <span>PERFIL GRÁFICO DO JOGO</span>
                        <select id="visual-profile-select" aria-label="Perfil gráfico do jogo">
                          <option value="original">Original</option>
                          <option value="aprimorado_hd">Aprimorado HD — remaster automático por IA</option>
                          <option value="crt_classic">CRT Clássico</option>
                          <option value="evolution">Evolução — assets e cenários remasterizados</option>
                        </select>
                      </label>
                      <p id="visual-profile-status" role="status" aria-live="polite">
                        O backend cria prompts e assets automaticamente. A geração remota usa GEMINI_API_KEY e pode consumir créditos; assets HD já existentes são reutilizados.
                      </p>
                    </div>

'@
    $html = Replace-Once $html '                    <div class="launch-plan" id="launch-plan" hidden>' ($visualMarkup + '                    <div class="launch-plan" id="launch-plan" hidden>') 'seletor de perfil gráfico'
}

$mainOriginal = [System.IO.File]::ReadAllText($mainPath)
$main = $mainOriginal
if (-not $main.Contains('interface HdRemasterStartResult')) {
    $types = @'
interface HdRemasterStartResult {
  jobId: string;
  state: string;
  statusFile: string;
  logFile: string;
  processId: number;
}

interface HdRemasterStatus {
  jobId: string;
  state: string;
  progress: number;
  message: string;
  error?: string;
  package?: { packageId: string; packageVersion: string; packagePath: string; assets: number };
}

interface HdRemasterActivationResult {
  jobId: string;
  packageId: string;
  packageVersion: string;
  installedPath: string;
  assets: number;
  totalBytes: number;
  alreadyInstalled: boolean;
  active: boolean;
}

'@
    $main = Replace-Once $main 'interface DesktopState {' ($types + 'interface DesktopState {') 'tipos de estado do remaster'
}
if (-not $main.Contains('const visualProfileSelect')) {
    $domInsertion = @'
const launchCoreSelect = element<HTMLSelectElement>("launch-core");
const visualProfileSelect = element<HTMLSelectElement>("visual-profile-select");
const visualProfileStatus = element<HTMLParagraphElement>("visual-profile-status");
'@
    $main = Replace-Once $main 'const launchCoreSelect = element<HTMLSelectElement>("launch-core");' $domInsertion 'controles do perfil gráfico'
}
if (-not $main.Contains('async function applySelectedVisualProfile')) {
    $functionCode = @'
function waitForRemasterPoll(milliseconds: number): Promise<void> {
  return new Promise((resolve) => window.setTimeout(resolve, milliseconds));
}

async function applySelectedVisualProfile(): Promise<void> {
  const profile = visualProfileSelect.value;
  if (profile !== "aprimorado_hd" && profile !== "evolution") {
    visualProfileStatus.dataset.state = "idle";
    visualProfileStatus.textContent = profile === "original"
      ? "Perfil Original: os gráficos originais serão preservados."
      : "Perfil CRT Clássico: os efeitos de tubo serão aplicados pelo renderer.";
    return;
  }

  const platform = selectedPlatform();
  const entry = state.gamePage?.entries.find((item) => item.originalIndex === state.selectedGameIndex);
  if (!platform || !entry || entry.kind !== "game" || !state.systemsPath) {
    visualProfileStatus.dataset.state = "error";
    visualProfileStatus.textContent = "Selecione um jogo da biblioteca antes de iniciar a remasterização.";
    visualProfileSelect.value = "original";
    return;
  }

  const gameTitle = entry.name?.trim() || entry.path.split(/[\\/]/).pop()?.replace(/\.[^.]+$/, "") || "Jogo";
  visualProfileSelect.disabled = true;
  visualProfileStatus.dataset.state = "running";
  visualProfileStatus.textContent = "Iniciando análise automática do jogo no backend...";
  try {
    const started = await invoke<HdRemasterStartResult>("start_hd_remaster", {
      systemsPath: state.systemsPath,
      gameTitle,
      platform: platform.id,
      profile
    });

    for (let attempt = 0; attempt < 1800; attempt += 1) {
      const job = await invoke<HdRemasterStatus>("get_hd_remaster_status", {
        systemsPath: state.systemsPath,
        jobId: started.jobId
      });
      visualProfileStatus.textContent = `${job.progress ?? 0}% — ${job.message || "Processando remaster..."}`;
      visualProfileStatus.dataset.state = job.state;
      if (job.state === "failed") {
        throw new Error(job.error || job.message || "O backend não conseguiu concluir o remaster.");
      }
      if (job.state === "ready") {
        const activation = await invoke<HdRemasterActivationResult>("activate_hd_remaster", {
          systemsPath: state.systemsPath,
          jobId: started.jobId
        });
        visualProfileStatus.dataset.state = "ready";
        visualProfileStatus.textContent = `Pacote ${activation.packageId} ${activation.packageVersion} instalado e ativado (${activation.assets} assets). A ligação final ao renderer do emulador permanece em integração.`;
        showToast(`Remaster HD preparado e ativado: ${activation.packageId}.`);
        return;
      }
      await waitForRemasterPoll(1000);
    }
    throw new Error("O remaster excedeu o limite de acompanhamento de 30 minutos.");
  } catch (error) {
    visualProfileStatus.dataset.state = "error";
    visualProfileStatus.textContent = `Falha no remaster: ${String(error)}`;
    showToast(`Não foi possível concluir o remaster HD: ${String(error)}`, true);
  } finally {
    visualProfileSelect.disabled = false;
  }
}

'@
    $main = Replace-Once $main 'async function loadInputProfiles(platform: PlatformSummary): Promise<void> {' ($functionCode + 'async function loadInputProfiles(platform: PlatformSummary): Promise<void> {') 'função de acompanhamento do remaster'
}
if (-not $main.Contains('visualProfileSelect.addEventListener')) {
    $eventInsertion = @'
  visualProfileSelect.addEventListener("change", () => void applySelectedVisualProfile());

  element<HTMLElement>("workspace").dataset.view = "library";
'@
    $main = Replace-Once $main '  element<HTMLElement>("workspace").dataset.view = "library";' $eventInsertion 'evento do seletor de perfil gráfico'
}
if (-not $main.Contains('visualProfileStatus.textContent = "Selecione Aprimorado HD')) {
    $selectionInsertion = @'
  state.selectedGameIndex = entry.originalIndex;
  visualProfileSelect.value = "original";
  visualProfileStatus.dataset.state = "idle";
  visualProfileStatus.textContent = "Selecione Aprimorado HD para gerar e ativar o remaster automaticamente.";
'@
    $main = Replace-Once $main '  state.selectedGameIndex = entry.originalIndex;' $selectionInsertion 'reset do perfil ao trocar de jogo'
}

$cssOriginal = [System.IO.File]::ReadAllText($cssPath)
$css = $cssOriginal
if (-not $css.Contains('.visual-remaster-control')) {
    $css += @'

/* Perfil gráfico e progresso do remaster automático. */
.visual-remaster-control {
  display: grid;
  grid-template-columns: minmax(220px, 0.85fr) minmax(260px, 1.5fr);
  gap: 14px;
  align-items: end;
  margin: 14px 0 18px;
  padding: 14px 16px;
  border: 1px solid rgba(83, 151, 215, 0.24);
  border-radius: 12px;
  background: rgba(9, 18, 31, 0.72);
}
.visual-remaster-control label { display: grid; gap: 7px; }
.visual-remaster-control label > span {
  color: var(--muted, #9aa8b7);
  font-size: 10px;
  font-weight: 700;
  letter-spacing: .12em;
}
.visual-remaster-control select {
  min-height: 42px;
  width: 100%;
  color: var(--text, #f2f5f8);
  background: rgba(18, 28, 43, .98);
  border: 1px solid rgba(89, 161, 224, .42);
  border-radius: 8px;
  padding: 8px 12px;
}
.visual-remaster-control p {
  margin: 0;
  min-height: 42px;
  display: flex;
  align-items: center;
  color: var(--muted, #9aa8b7);
  font-size: 12px;
  line-height: 1.5;
}
.visual-remaster-control p[data-state="running"] { color: #f3c56b; }
.visual-remaster-control p[data-state="ready"] { color: #82d7a5; }
.visual-remaster-control p[data-state="error"] { color: #ef8585; }
@media (max-width: 760px) {
  .visual-remaster-control { grid-template-columns: 1fr; }
}
'@
}

# Commit edits only after all replacement points were found and prepared.
# Preserve a one-time backup for each source file before changing it.
$changes = @(
    @{ Path = $libPath; Original = $libOriginal; Updated = $lib },
    @{ Path = $htmlPath; Original = $htmlOriginal; Updated = $html },
    @{ Path = $mainPath; Original = $mainOriginal; Updated = $main },
    @{ Path = $cssPath; Original = $cssOriginal; Updated = $css }
)
foreach ($change in $changes) {
    if ($change.Original -cne $change.Updated) {
        $backup = $change.Path + '.autoremaster.bak'
        if (-not (Test-Path -LiteralPath $backup -PathType Leaf)) {
            Copy-Item -LiteralPath $change.Path -Destination $backup
        }
        Write-Utf8NoBom $change.Path $change.Updated
    }
}

Write-Host 'Integração do seletor de perfil gráfico e backend de remaster aplicada.' -ForegroundColor Green
Write-Host 'Ao selecionar Aprimorado HD ou Evolução, o UGEE iniciará o backend automaticamente.'
