[CmdletBinding()]
param([string]$Root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path)
$ErrorActionPreference = 'Stop'
function Replace-Once([string]$Text, [string]$Old, [string]$New, [string]$Label) {
  $i = $Text.IndexOf($Old, [StringComparison]::Ordinal)
  if ($i -lt 0) { throw "Ponto de integração não encontrado: $Label" }
  if ($Text.IndexOf($Old, $i + $Old.Length, [StringComparison]::Ordinal) -ge 0) { throw "Ponto '$Label' duplicado; nada foi gravado." }
  return $Text.Substring(0,$i) + $New + $Text.Substring($i+$Old.Length)
}
function Backup-Write([string]$Path,[string]$Text) {
  $backup = "$Path.visualprofiles.bak"
  if (-not (Test-Path -LiteralPath $backup)) { Copy-Item -LiteralPath $Path -Destination $backup }
  [IO.File]::WriteAllText($Path,$Text,[Text.UTF8Encoding]::new($false))
}
$libPath = Join-Path $Root 'desktop/src-tauri/src/lib.rs'
$htmlPath = Join-Path $Root 'desktop/index.html'
$mainPath = Join-Path $Root 'desktop/src/main.ts'
$cssPath = Join-Path $Root 'desktop/src/style.css'
$modulePath = Join-Path $Root 'desktop/src-tauri/src/remaster.rs'
foreach($p in @($libPath,$htmlPath,$mainPath,$cssPath,$modulePath)) { if(-not(Test-Path -LiteralPath $p -PathType Leaf)){throw "Arquivo necessário ausente: $p"} }
$lib0=[IO.File]::ReadAllText($libPath); $lib=$lib0
$lib=$lib.Replace('remaster::start_hd_remaster','remaster::start_evolution_remaster').Replace('remaster::get_hd_remaster_status','remaster::get_evolution_remaster_status').Replace('remaster::activate_hd_remaster','remaster::activate_evolution_remaster')
if(-not $lib.Contains('mod remaster;')) { $lib=Replace-Once $lib 'mod atari2600;' ("mod atari2600;`r`nmod remaster;") 'módulo remaster' }
$handlerStart=$lib.IndexOf('tauri::generate_handler!['); if($handlerStart -lt 0){throw 'generate_handler não encontrado.'}
$handlerEnd=$lib.IndexOf('])',$handlerStart,[StringComparison]::Ordinal); if($handlerEnd -lt 0){throw 'Fim do generate_handler não encontrado.'}
$handler=$lib.Substring($handlerStart,$handlerEnd-$handlerStart)
if(-not $handler.Contains('remaster::start_evolution_remaster')){
  $handlerInsertion = @'
            load_input_profiles,
            remaster::start_evolution_remaster,
            remaster::get_evolution_remaster_status,
            remaster::activate_evolution_remaster,
'@
  $handler=Replace-Once $handler '            load_input_profiles,' $handlerInsertion 'comandos de Evolução IA'
  $lib=$lib.Substring(0,$handlerStart)+$handler+$lib.Substring($handlerEnd)
}
foreach($fn in @('prepare_game_execution','start_game_session')){
  if($lib -notmatch "(?s)fn $fn\([\s\S]*?visual_profile:\s*String,"){
    $pattern="(?s)(fn $fn\([\s\S]*?runtime_bindings:\s*BTreeMap<String,\s*String>,\s*)\)"
    $regex=[regex]::new($pattern)
    if(-not $regex.IsMatch($lib)){throw "Assinatura de $fn não localizada."}
    $lib=$regex.Replace($lib,'${1}visual_profile: String,'+[Environment]::NewLine+')',1)
  }
}
$old='atari2600::resolve_launch(prepared, root.as_deref())'
$new='remaster::apply_graphics_profile(atari2600::resolve_launch(prepared, root.as_deref())?, root.as_deref(), &visual_profile)'
$count=([regex]::Matches($lib,[regex]::Escape($old))).Count
if($count -eq 2){
  $lib=$lib.Replace($old,$new)
  # The session launcher uses a `?;` after the previous call; preserve propagation.
  $lib=$lib.Replace('remaster::apply_graphics_profile(atari2600::resolve_launch(prepared, root.as_deref())?, root.as_deref(), &visual_profile)?;', 'remaster::apply_graphics_profile(atari2600::resolve_launch(prepared, root.as_deref())?, root.as_deref(), &visual_profile)?;')
} elseif($count -eq 0) {
  $wrappedCount=([regex]::Matches($lib,[regex]::Escape('remaster::apply_graphics_profile(atari2600::resolve_launch(prepared, root.as_deref())?'))).Count
  if($wrappedCount -ne 2){throw "As chamadas do adaptador Atari não estão em estado reconhecido ($wrappedCount). Nenhuma alteração foi gravada."}
} else {
  throw "Esperava duas chamadas do adaptador Atari ou duas já integradas; encontrei $count originais. Nenhuma alteração foi gravada."
}

$html0=[IO.File]::ReadAllText($htmlPath); $html=$html0
if(-not $html.Contains('id="visual-profile-select"')){
  $markup=@'
                    <div class="visual-remaster-control">
                      <label>
                        <span>PERFIL GRÁFICO DO JOGO</span>
                        <select id="visual-profile-select" aria-label="Perfil gráfico do jogo">
                          <option value="original">Original</option>
                          <option value="aprimorado_hd">Aprimorado HD — definição maior, gráficos originais</option>
                          <option value="crt_classic">CRT Clássico — jogo original com efeito de tubo</option>
                          <option value="evolution">Evolução IA — gerar novos sprites e cenários</option>
                        </select>
                      </label>
                      <p id="visual-profile-status" role="status" aria-live="polite">Original selecionado. Escolha um perfil antes de preparar a execução.</p>
                    </div>

'@
  $html=Replace-Once $html '                    <div class="launch-plan" id="launch-plan" hidden>' ($markup+'                    <div class="launch-plan" id="launch-plan" hidden>') 'seletor de perfil'
}

$main0=[IO.File]::ReadAllText($mainPath); $main=$main0
$main=$main.Replace('start_hd_remaster','start_evolution_remaster').Replace('get_hd_remaster_status','get_evolution_remaster_status').Replace('activate_hd_remaster','activate_evolution_remaster')
if(-not $main.Contains('const visualProfileSelect')){
  $domInsertion = @'
const launchCoreSelect = element<HTMLSelectElement>("launch-core");
const visualProfileSelect = element<HTMLSelectElement>("visual-profile-select");
const visualProfileStatus = element<HTMLParagraphElement>("visual-profile-status");
'@
  $main=Replace-Once $main 'const launchCoreSelect = element<HTMLSelectElement>("launch-core");' $domInsertion 'elementos de perfil visual'
}
if(-not $main.Contains('const VISUAL_PROFILE_STORAGE_KEY')){
  $profileCode=@'
const VISUAL_PROFILE_STORAGE_KEY = "ugee.visualProfilesByGame";
type VisualProfileId = "original" | "aprimorado_hd" | "crt_classic" | "evolution";
let visualProfileSelections: Record<string, VisualProfileId> = {};
const completedEvolutionKeys = new Set<string>();
let evolutionRemasterPromise: { key: string; promise: Promise<void> } | null = null;
try {
  const raw = window.localStorage.getItem(VISUAL_PROFILE_STORAGE_KEY);
  const parsed: unknown = raw ? JSON.parse(raw) : {};
  if (parsed && typeof parsed === "object" && !Array.isArray(parsed)) {
    visualProfileSelections = Object.fromEntries(Object.entries(parsed).filter(([key, value]) =>
      key.length > 0 && ["original", "aprimorado_hd", "crt_classic", "evolution"].includes(String(value)))) as Record<string, VisualProfileId>;
  }
} catch { visualProfileSelections = {}; }
function currentVisualProfileKey(): string | null {
  const platform = selectedPlatform();
  const entry = state.gamePage?.entries.find((item) => item.originalIndex === state.selectedGameIndex);
  return platform && entry ? `${platform.stableKey}::${entry.path}` : null;
}
function currentVisualGameTitle(): string {
  const entry = state.gamePage?.entries.find((item) => item.originalIndex === state.selectedGameIndex);
  return entry?.name?.trim() || entry?.path.split(/[\\/]/).pop()?.replace(/\.[^.]+$/, "") || "Jogo";
}
function saveVisualProfileSelection(): void {
  const key = currentVisualProfileKey();
  if (!key) return;
  visualProfileSelections[key] = visualProfileSelect.value as VisualProfileId;
  try { window.localStorage.setItem(VISUAL_PROFILE_STORAGE_KEY, JSON.stringify(visualProfileSelections)); } catch { /* seleção permanece nesta sessão */ }
}
function restoreVisualProfileSelection(): void {
  const key = currentVisualProfileKey();
  const platform = selectedPlatform();
  const atari = platform?.id.replace(/[^a-z0-9]/gi, "").toLowerCase() === "atari2600";
  for (const option of [...visualProfileSelect.options]) option.disabled = !atari && option.value !== "original";
  const selected = atari && key ? visualProfileSelections[key] || "original" : "original";
  visualProfileSelect.value = selected;
  if (!atari) {
    visualProfileStatus.dataset.state = "idle";
    visualProfileStatus.textContent = "Os quatro perfis gráficos estão integrados nesta etapa para Atari 2600. Neste sistema, mantenha Original.";
  } else {
    updateVisualProfileHint();
  }
}
function updateVisualProfileHint(): void {
  const profile = visualProfileSelect.value as VisualProfileId;
  const currentKey = currentVisualProfileKey();
  visualProfileStatus.dataset.state = profile === "evolution" && currentKey && completedEvolutionKeys.has(currentKey) ? "ready" : "idle";
  const hints: Record<VisualProfileId, string> = {
    original: "Original: mantém a imagem original, sem shader.",
    aprimorado_hd: "Aprimorado HD: aumenta a definição com Sharp Bilinear, sem criar ou trocar sprites.",
    crt_classic: "CRT Clássico: mantém o jogo original e aplica scanlines e máscara RGB sutis.",
    evolution: "Evolução IA: gera monopostos F1, cenário e HUD; o backend instala o pacote automaticamente. A renderização desses novos sprites em tempo real ainda depende da ponte de frames do Stella."
  };
  if (profile === "evolution" && currentKey && completedEvolutionKeys.has(currentKey)) {
    visualProfileStatus.textContent = "Pacote de Evolução IA instalado e ativado. A substituição visual durante a partida ainda aguarda a ponte de frames do Stella.";
  } else {
    visualProfileStatus.textContent = hints[profile];
  }
}
function waitForEvolutionPoll(ms: number): Promise<void> {
  return new Promise((resolve) => window.setTimeout(resolve, ms));
}
async function ensureEvolutionRemaster(): Promise<void> {
  const key = currentVisualProfileKey();
  const platform = selectedPlatform();
  const systemsPath = state.systemsPath;
  const gameTitle = currentVisualGameTitle();
  if (!key || !platform || !systemsPath) throw new Error("Selecione um jogo antes de iniciar Evolução IA.");
  if (platform.id.replace(/[^a-z0-9]/gi, "").toLowerCase() !== "atari2600") {
    throw new Error("Evolução IA nesta entrega está habilitada para Atari 2600.");
  }
  if (completedEvolutionKeys.has(key)) return;
  if (evolutionRemasterPromise) {
    if (evolutionRemasterPromise.key === key) return evolutionRemasterPromise.promise;
    await evolutionRemasterPromise.promise.catch(() => undefined);
    return ensureEvolutionRemaster();
  }
  const running = (async () => {
    visualProfileSelect.disabled = true;
    if (currentVisualProfileKey() === key) {
      visualProfileStatus.dataset.state = "running";
      visualProfileStatus.textContent = "Analisando o jogo e preparando prompts de sprites automaticamente...";
    }
    try {
      const started = await invoke<{jobId:string}>("start_evolution_remaster", {
        systemsPath,
        gameTitle,
        platform: platform.id,
        profile: "evolution"
      });
      for (let attempt = 0; attempt < 1800; attempt += 1) {
        const job = await invoke<{state:string;progress:number;message:string;error?:string}>("get_evolution_remaster_status", {
          systemsPath,
          jobId: started.jobId
        });
        if (currentVisualProfileKey() === key) {
          visualProfileStatus.textContent = `${job.progress ?? 0}% — ${job.message || "Produzindo assets..."}`;
        }
        if (job.state === "failed") throw new Error(job.error || job.message || "Falha na geração Evolução IA.");
        if (job.state === "ready") {
          const activation = await invoke<{packageId:string;packageVersion:string;assets:number}>("activate_evolution_remaster", {
            systemsPath,
            jobId: started.jobId
          });
          completedEvolutionKeys.add(key);
          if (currentVisualProfileKey() === key) {
            visualProfileStatus.dataset.state = "ready";
            visualProfileStatus.textContent = `Evolução IA pronta: ${activation.packageId} ${activation.packageVersion}, ${activation.assets} assets instalados e ativados. A exibição ao vivo dos novos sprites depende da ponte de frames do Stella.`;
          }
          showToast(`Evolução IA de ${gameTitle} produzida, validada e ativada.`);
          return;
        }
        await waitForEvolutionPoll(1000);
      }
      throw new Error("O processamento excedeu o limite de 30 minutos.");
    } catch (error) {
      if (currentVisualProfileKey() === key) {
        visualProfileStatus.dataset.state = "error";
        visualProfileStatus.textContent = `Evolução IA não concluída: ${String(error)}`;
      }
      throw error;
    } finally {
      visualProfileSelect.disabled = false;
      if (evolutionRemasterPromise?.key === key) evolutionRemasterPromise = null;
      if (currentVisualProfileKey() === key && visualProfileSelect.value === "evolution") updateVisualProfileHint();
    }
  })();
  evolutionRemasterPromise = { key, promise: running };
  return running;
}
function onVisualProfileChanged(): void {
  saveVisualProfileSelection();
  clearLaunchPlan();
  if (visualProfileSelect.value === "evolution") {
    void ensureEvolutionRemaster().catch((error) => showToast(`Falha na Evolução IA: ${String(error)}`, true));
  } else {
    updateVisualProfileHint();
  }
}

'@
  $main=Replace-Once $main 'async function loadInputProfiles(platform: PlatformSummary): Promise<void> {' ($profileCode+'async function loadInputProfiles(platform: PlatformSummary): Promise<void> {') 'serviços de perfil gráfico e Evolução IA'
}
# Current launch contract: send the profile to both Tauri preparation and session launch.
if(-not $main.Contains('visualProfile: string;')) {
  $argumentTypeMarker = @'
  coreId: string | null;
  runtimeBindings: Record<string, string>;
'@
  $argumentTypeReplacement = @'
  coreId: string | null;
  visualProfile: string;
  runtimeBindings: Record<string, string>;
'@
  $main=Replace-Once $main $argumentTypeMarker $argumentTypeReplacement 'tipo de argumentos de lançamento'
}
if(-not $main.Contains('    visualProfile: visualProfileSelect.value,')) {
  $main=Replace-Once $main '    coreId,' "    coreId,`r`n    visualProfile: visualProfileSelect.value," 'envio de perfil ao backend'
}
if(-not $main.Contains('visualProfileSelect.addEventListener("change"')) {
  $eventInsertion = @'
  startGameButton.addEventListener("click", () => void startSelectedGame());
  visualProfileSelect.addEventListener("change", onVisualProfileChanged);
'@
  $main=Replace-Once $main '  startGameButton.addEventListener("click", () => void startSelectedGame());' $eventInsertion 'evento de seleção gráfica'
}
if(-not $main.Contains('restoreVisualProfileSelection();')) {
  $main=Replace-Once $main '  state.selectedGameIndex = entry.originalIndex;' "  state.selectedGameIndex = entry.originalIndex;`r`n  restoreVisualProfileSelection();" 'restauração do perfil ao trocar jogo'
}
if(-not $main.Contains('      await ensureEvolutionRemaster();')) {
  $startGuard = @'
  if (visualProfileSelect.value === "evolution") {
    try {
      await ensureEvolutionRemaster();
    } catch (error) {
      showToast(`Não foi possível preparar Evolução IA: ${String(error)}`, true);
      return;
    }
  }
  const accepted = window.confirm(
'@
  $main=Replace-Once $main '  const accepted = window.confirm(' $startGuard 'produção antes de iniciar jogo'
}

$css0=[IO.File]::ReadAllText($cssPath); $css=$css0
if(-not $css.Contains('.visual-remaster-control')){
  $css += @'

/* Seletor dos quatro perfis gráficos do UGEE. */
.visual-remaster-control { display:grid; grid-template-columns:minmax(240px,.8fr) minmax(260px,1.5fr); gap:14px; align-items:end; margin:14px 0 18px; padding:14px 16px; border:1px solid rgba(83,151,215,.24); border-radius:12px; background:rgba(9,18,31,.72); }
.visual-remaster-control label { display:grid; gap:7px; }
.visual-remaster-control label>span { color:var(--muted,#9aa8b7); font-size:10px; font-weight:700; letter-spacing:.12em; }
.visual-remaster-control select { min-height:42px; width:100%; color:var(--text,#f2f5f8); background:rgba(18,28,43,.98); border:1px solid rgba(89,161,224,.42); border-radius:8px; padding:8px 12px; }
.visual-remaster-control p { margin:0; min-height:42px; display:flex; align-items:center; color:var(--muted,#9aa8b7); font-size:12px; line-height:1.5; }
.visual-remaster-control p[data-state="running"] { color:#f3c56b; }
.visual-remaster-control p[data-state="ready"] { color:#82d7a5; }
.visual-remaster-control p[data-state="error"] { color:#ef8585; }
@media(max-width:760px){.visual-remaster-control{grid-template-columns:1fr;}}
'@
}

# Commit only after every marker and transformation has succeeded.
if($lib -cne $lib0){Backup-Write $libPath $lib}
if($html -cne $html0){Backup-Write $htmlPath $html}
if($main -cne $main0){Backup-Write $mainPath $main}
if($css -cne $css0){Backup-Write $cssPath $css}
Write-Host 'Perfis gráficos integrados: Original, Aprimorado HD, CRT Clássico e Evolução IA.' -ForegroundColor Green
Write-Host 'A geração de assets acontece exclusivamente em Evolução IA.'
Write-Host 'O perfil visual é salvo por jogo e enviado ao backend antes da execução.'
