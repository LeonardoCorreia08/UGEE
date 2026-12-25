import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import "./style.css";

interface AppInfo {
  name: string;
  version: string;
  engine: string;
}

interface InstallationInfo {
  rootDirectory: string | null;
  configDirectory: string | null;
  systemsPath: string | null;
  settingsPath: string | null;
  romsDirectory: string | null;
  source: string;
  configFilesFound: boolean;
  romsDirectoryExists: boolean;
}

interface PlatformSummary {
  stableKey: string;
  id: string;
  name: string;
  manufacturer: string | null;
  hardware: string | null;
  group: string | null;
  romPathTemplate: string;
  gamelistPath: string | null;
  acceptedExtensions: string[];
  emulatorCount: number;
  coreCount: number;
  emulators: EmulatorOption[];
}

interface EmulatorOption {
  id: string;
  cores: string[];
}

interface DuplicatePlatformId {
  id: string;
  occurrences: number;
}

interface CatalogSummary {
  lastSelectedPlatformKey: string | null;
  platformCount: number;
  uniquePlatformIds: number;
  emulatorBindings: number;
  distinctEmulators: number;
  coreBindings: number;
  distinctCores: number;
  platformsWithoutEmulators: number;
  duplicateIds: DuplicatePlatformId[];
  platforms: PlatformSummary[];
}

interface GameLibraryEntry {
  originalIndex: number;
  kind: "game" | "folder";
  name: string | null;
  path: string;
  description: string | null;
  genre: string | null;
  releaseDate: string | null;
  developer: string | null;
  publisher: string | null;
  players: string | null;
  rating: string | null;
  favorite: boolean | null;
  playCount: string | null;
  lastPlayed: string | null;
  isFavorite: boolean;
  isRecent: boolean;
  launchCount: number | null;
  hasImage: boolean;
  hasVideo: boolean;
  hasMarquee: boolean;
  hasFanart: boolean;
}

interface GameLibraryPage {
  platformId: string;
  gamelistPath: string;
  catalogGameCount: number;
  page: number;
  pageSize: number;
  totalEntries: number;
  totalPages: number;
  entries: GameLibraryEntry[];
}

interface MediaAssetSummary {
  mediaType: string;
  originalPath: string;
  resolvedPath: string;
  availability: string;
}

interface GameDetailsSummary {
  originalIndex: number;
  kind: "game" | "folder";
  name: string | null;
  path: string;
  description: string | null;
  genre: string | null;
  releaseDate: string | null;
  developer: string | null;
  publisher: string | null;
  players: string | null;
  rating: string | null;
  favorite: boolean | null;
  playCount: string | null;
  lastPlayed: string | null;
  isFavorite: boolean;
  isRecent: boolean;
  launchCount: number | null;
  mediaAssets: MediaAssetSummary[];
  imageDataUrl: string | null;
  videoDataUrl: string | null;
}

interface LaunchBindingSummary {
  placeholder: string;
  value: string | null;
  kind: string;
}

interface LaunchWarningSummary {
  kind: "romExtensionNotDeclared" | "runtimePlaceholderRequired";
  extension?: string;
  placeholder?: string;
}

interface LaunchPlanSummary {
  platformId: string;
  platformKey: string;
  gamePath: string;
  gameName: string | null;
  emulatorId: string;
  coreId: string | null;
  commandTemplate: string;
  commandTemplateSource: "platform" | "emulatorOverride";
  bindings: LaunchBindingSummary[];
  readiness: "bindingsResolved" | "requiresRuntimeBindings";
  warnings: LaunchWarningSummary[];
}

interface PreparedLaunchSummary {
  platformId: string;
  gamePath: string;
  emulatorId: string;
  coreId: string | null;
  program: string;
  args: string[];
}

interface SessionSnapshot {
  id: number;
  platformId: string;
  gamePath: string;
  emulatorId: string;
  coreId: string | null;
  processId: number;
  state: { state: "running" } | { state: "exited"; code: number | null } | { state: "terminated"; code: number | null };
  elapsedMs: number;
}

interface SessionStartResult {
  session: SessionSnapshot;
  persistenceWarning: string | null;
}

interface InputProfileBinding {
  control: string;
  source:
    | { kind: "button"; index: number }
    | { kind: "axis"; index: number; direction: "negative" | "positive" }
    | { kind: "hat"; index: number; direction: "up" | "down" | "left" | "right" };
}

interface InputProfileOption {
  id: string;
  displayName: string;
  deadzonePercent: number;
  bindingCount: number;
  bindings: InputProfileBinding[];
}

interface InputProfilesSummary {
  sourceFile: string | null;
  profiles: InputProfileOption[];
}

interface DesktopState {
  rootDirectory: string | null;
  romsDirectory: string | null;
  systemsPath: string | null;
  settingsPath: string | null;
  catalog: CatalogSummary | null;
  selectedPlatformKey: string | null;
  gamelistsByPlatform: Record<string, string>;
  gamelistPath: string | null;
  gamePage: GameLibraryPage | null;
  selectedGameIndex: number | null;
  busy: boolean;
  gamesBusy: boolean;
  gamesRequestId: number;
  detailsRequestId: number;
  selectedGameKind: "game" | "folder" | null;
  launchPlan: LaunchPlanSummary | null;
  launchBusy: boolean;
  gameFilter: "all" | "favorites" | "recent";
  preparedLaunch: PreparedLaunchSummary | null;
  sessions: SessionSnapshot[];
  inputProfiles: InputProfileOption[];
  inputProfileSource: string | null;
  selectedInputProfileId: string | null;
}

const state: DesktopState = {
  rootDirectory: null,
  romsDirectory: null,
  systemsPath: null,
  settingsPath: null,
  catalog: null,
  selectedPlatformKey: null,
  gamelistsByPlatform: {},
  gamelistPath: null,
  gamePage: null,
  selectedGameIndex: null,
  busy: false,
  gamesBusy: false,
  gamesRequestId: 0,
  detailsRequestId: 0,
  selectedGameKind: null,
  launchPlan: null,
  launchBusy: false,
  gameFilter: "all",
  preparedLaunch: null,
  sessions: [],
  inputProfiles: [],
  inputProfileSource: null,
  selectedInputProfileId: null
};

let preparedLaunchArgumentsJson: string | null = null;

function element<T extends HTMLElement>(id: string): T {
  const found = document.getElementById(id);
  if (!found) {
    throw new Error(`Elemento obrigatório não encontrado: #${id}`);
  }
  return found as T;
}

const systemsPathLabel = element<HTMLSpanElement>("systems-path");
const settingsPathLabel = element<HTMLSpanElement>("settings-path");
const rootDirectoryInput = element<HTMLInputElement>("root-directory-input");
const installationSource = element<HTMLSpanElement>("installation-source");
const installationPathHint = element<HTMLParagraphElement>("installation-path-hint");
const loadButton = element<HTMLButtonElement>("load-catalog");
const feedback = element<HTMLParagraphElement>("setup-feedback");
const platformList = element<HTMLDivElement>("platform-list");
const toast = element<HTMLDivElement>("toast");
const chooseGamelistButton = element<HTMLButtonElement>("choose-gamelist");
const gamelistPathLabel = element<HTMLSpanElement>("gamelist-path");
const gameSearchInput = element<HTMLInputElement>("game-search");
const searchGamesButton = element<HTMLButtonElement>("search-games");
const clearSearchButton = element<HTMLButtonElement>("clear-game-search");
const gameList = element<HTMLDivElement>("game-list");
const previousPageButton = element<HTMLButtonElement>("previous-game-page");
const nextPageButton = element<HTMLButtonElement>("next-game-page");
const launchPanel = element<HTMLElement>("launch-panel");
const launchEmulatorSelect = element<HTMLSelectElement>("launch-emulator");
const launchCoreSelect = element<HTMLSelectElement>("launch-core");
const prepareLaunchButton = element<HTMLButtonElement>("prepare-launch");
const launchPlanPanel = element<HTMLDivElement>("launch-plan");
const launchPlanReadiness = element<HTMLSpanElement>("launch-plan-readiness");
const launchPlanBindings = element<HTMLDivElement>("launch-plan-bindings");
const launchPlanWarnings = element<HTMLDivElement>("launch-plan-warnings");
const launchCommandTemplate = element<HTMLElement>("launch-command-template");
const favoriteToggleButton = element<HTMLButtonElement>("toggle-favorite");
const runtimeBindingsInput = element<HTMLTextAreaElement>("runtime-bindings");
const prepareExecutionButton = element<HTMLButtonElement>("prepare-execution");
const startGameButton = element<HTMLButtonElement>("start-game");
const preparedCommandPanel = element<HTMLDivElement>("prepared-command-panel");
const preparedCommand = element<HTMLPreElement>("prepared-command");
const gameVideo = element<HTMLVideoElement>("game-video");
const sessionsList = element<HTMLDivElement>("sessions-list");
const sessionsCount = element<HTMLSpanElement>("sessions-count");
const inputProfileSelect = element<HTMLSelectElement>("input-profile-select");
const inputDeviceStatus = element<HTMLSpanElement>("input-device-status");
const inputProfileHint = element<HTMLParagraphElement>("input-profile-hint");

function showToast(message: string, isError = false): void {
  toast.textContent = message;
  toast.classList.toggle("error", isError);
  toast.classList.add("visible");
  window.setTimeout(() => toast.classList.remove("visible"), 3600);
}

function setFeedback(message: string, isError = false): void {
  feedback.textContent = message;
  feedback.classList.toggle("error-text", isError);
}

function updateLoadButton(): void {
  loadButton.disabled = state.busy || !state.systemsPath || !state.settingsPath;
  loadButton.classList.toggle("loading", state.busy);
}

function displayPath(path: string | null): string {
  if (!path) return "Nenhum arquivo selecionado";
  const maxLength = 58;
  return path.length > maxLength ? `…${path.slice(-maxLength + 1)}` : path;
}

function applyInstallationInfo(info: InstallationInfo): void {
  state.rootDirectory = info.rootDirectory;
  state.romsDirectory = info.romsDirectory;

  rootDirectoryInput.value = info.rootDirectory ?? "";
  installationSource.textContent = info.source;

  state.systemsPath = info.systemsPath;
  state.settingsPath = info.settingsPath;
  systemsPathLabel.textContent = displayPath(info.systemsPath);
  settingsPathLabel.textContent = displayPath(info.settingsPath);

  if (info.configFilesFound) {
    installationPathHint.textContent =
      `Configurações encontradas em ${info.configDirectory}. Biblioteca de ROMs: ${info.romsDirectory ?? "não definida"}.`;
    setFeedback("Configuração encontrada automaticamente. O catálogo será carregado sem seleção manual.");
  } else if (info.rootDirectory) {
    installationPathHint.textContent =
      `Pasta raiz definida: ${info.rootDirectory}. Esperados config\\es_systems.cfg, config\\es_settings.cfg e roms\\[plataforma]\\gamelist.xml.`;
    setFeedback("A pasta raiz foi localizada, mas os dois arquivos CFG não foram encontrados em config.");
  } else {
    installationPathHint.textContent =
      "Informe a pasta raiz que contém as pastas config e roms. O caminho será salvo para as próximas inicializações.";
    setFeedback("Pasta de instalação não localizada automaticamente. Informe a pasta raiz uma única vez.");
  }

  updateLoadButton();
}

async function saveRootDirectory(): Promise<void> {
  const rootDirectory = rootDirectoryInput.value.trim();
  if (!rootDirectory) {
    setFeedback("Informe a pasta raiz do UGEE.", true);
    return;
  }

  try {
    installationSource.textContent = "SALVANDO...";
    const info = await invoke<InstallationInfo>("save_installation_root", {
      rootDirectory
    });
    applyInstallationInfo(info);
    showToast("Pasta raiz salva nas configurações do UGEE.");

    if (info.configFilesFound && info.systemsPath && info.settingsPath) {
      await loadCatalog();
    } else {
      showToast("Pasta salva, mas os arquivos CFG não foram encontrados em config.", true);
    }
  } catch (error) {
    installationSource.textContent = "ERRO AO SALVAR";
    setFeedback(`Não foi possível salvar a pasta raiz: ${String(error)}`, true);
    showToast("Falha ao salvar a pasta de instalação.", true);
  }
}

async function browseRootDirectory(): Promise<void> {
  try {
    const selected = await open({
      multiple: false,
      directory: true,
      title: "Selecione a pasta raiz do UGEE"
    });
    if (typeof selected === "string") {
      rootDirectoryInput.value = selected;
    }
  } catch (error) {
    showToast(`Não foi possível abrir o seletor de pastas: ${String(error)}`, true);
  }
}

function selectedPlatform(): PlatformSummary | null {
  if (!state.catalog || !state.selectedPlatformKey) return null;
  return state.catalog.platforms.find(
    (platform) => platform.stableKey === state.selectedPlatformKey
  ) ?? null;
}

function updateLibraryControls(): void {
  const platformIsReady = Boolean(state.catalog && selectedPlatform());
  chooseGamelistButton.disabled = !platformIsReady || state.gamesBusy;
  searchGamesButton.disabled = !state.gamelistPath || state.gamesBusy;
  clearSearchButton.disabled = !state.gamelistPath || state.gamesBusy;
  gameSearchInput.disabled = !state.gamelistPath || state.gamesBusy;
  previousPageButton.disabled =
    !state.gamePage || state.gamePage.page <= 1 || state.gamesBusy;
  nextPageButton.disabled =
    !state.gamePage ||
    state.gamePage.page >= state.gamePage.totalPages ||
    state.gamesBusy;
}

async function chooseConfigFile(kind: "systems" | "settings"): Promise<void> {
  try {
    const selected = await open({
      multiple: false,
      directory: false,
      filters: [
        {
          name: "Configuração EmulationStation",
          extensions: ["cfg"]
        }
      ]
    });

    if (typeof selected !== "string") return;

    if (kind === "systems") {
      state.systemsPath = selected;
      systemsPathLabel.textContent = displayPath(selected);
    } else {
      state.settingsPath = selected;
      settingsPathLabel.textContent = displayPath(selected);
    }

    updateLoadButton();
    setFeedback("Arquivos selecionados. Carregue o catálogo para validar as configurações.");
  } catch (error) {
    setFeedback(`Não foi possível abrir o seletor de arquivos: ${String(error)}`, true);
    showToast("Falha ao selecionar arquivo.", true);
  }
}

function selectPlatform(platform: PlatformSummary): void {
  if (state.selectedPlatformKey === platform.stableKey) return;

  state.selectedPlatformKey = platform.stableKey;
  state.gamesRequestId += 1;
  state.detailsRequestId += 1;
  state.gamesBusy = false;
  state.gamelistPath = state.gamelistsByPlatform[platform.stableKey] ?? null;
  state.gamePage = null;
  state.selectedGameIndex = null;
  gameSearchInput.value = "";

  renderPlatformList();
  renderSelectedPlatform(platform);
  renderGameLibraryState();
  void invoke("remember_platform_selection", { platformKey: platform.stableKey }).catch((error) => {
    showToast(`Não foi possível salvar a plataforma selecionada: ${String(error)}`, true);
  });
  void loadInputProfiles(platform);

  if (state.gamelistPath) {
    statusMessage("Gamelist encontrada na pasta roms. Carregando biblioteca...");
    void loadPlatformGames(state.gamelistPath, 1);
  } else {
    statusMessage("Não encontrei gamelist.xml para esta plataforma em roms. Selecione o XML manualmente ou confira o nome da pasta.");
  }
}

function renderSelectedPlatform(platform: PlatformSummary | null): void {
  const title = element<HTMLHeadingElement>("selected-platform-name");
  const description = element<HTMLParagraphElement>("selected-platform-description");
  const eyebrow = element<HTMLSpanElement>("hero-eyebrow");
  const kicker = element<HTMLParagraphElement>("hero-kicker");
  const meta = element<HTMLDivElement>("selected-platform-meta");

  if (!platform) {
    title.textContent = "Bem-vindo ao UGEE";
    description.textContent =
      "Carregue as configurações da sua instalação para importar o catálogo real de plataformas. O núcleo Rust continuará responsável pelos dados e pelas operações.";
    eyebrow.textContent = "AMBIENTE DE JOGOS";
    kicker.textContent = "SEU ACERVO, SOB SEU CONTROLE";
    meta.replaceChildren();
    appendChip(meta, "NÚCLEO RUST");
    appendChip(meta, "CATÁLOGO NÃO CARREGADO");
    element("selected-platform-id").textContent = "—";
    element("selected-emulator-count").textContent = "—";
    element("selected-extension-count").textContent = "—";
    return;
  }

  title.textContent = platform.name || platform.id;
  description.textContent = [
    platform.manufacturer,
    platform.hardware,
    platform.group ? `Grupo: ${platform.group}` : null,
    `Diretório configurado: ${platform.romPathTemplate}`
  ].filter(Boolean).join(" · ") || "Plataforma importada do catálogo.";

  eyebrow.textContent = "PLATAFORMA IMPORTADA";
  kicker.textContent = "SISTEMA SELECIONADO";
  meta.replaceChildren();
  appendChip(meta, platform.id.toUpperCase());
  appendChip(meta, `${platform.coreCount} NÚCLEOS`);
  element("selected-platform-id").textContent = platform.id;
  element("selected-emulator-count").textContent = String(platform.emulatorCount);
  element("selected-extension-count").textContent = String(platform.acceptedExtensions.length);
}

function appendChip(parent: HTMLElement, text: string): void {
  const chip = document.createElement("span");
  chip.className = "meta-chip";
  chip.textContent = text;
  parent.append(chip);
}

function renderPlatformList(): void {
  const catalog = state.catalog;
  platformList.replaceChildren();

  if (!catalog || catalog.platforms.length === 0) {
    const empty = document.createElement("div");
    empty.className = "empty-platforms";
    const symbol = document.createElement("div");
    symbol.className = "empty-symbol";
    symbol.textContent = "+";
    const strong = document.createElement("strong");
    strong.textContent = "Nenhuma plataforma";
    const detail = document.createElement("span");
    detail.textContent = "O catálogo importado não contém plataformas.";
    empty.append(symbol, strong, detail);
    platformList.append(empty);
    return;
  }

  catalog.platforms.forEach((platform, index) => {
    const button = document.createElement("button");
    button.type = "button";
    button.className = "platform-item";
    button.classList.toggle("selected", platform.stableKey === state.selectedPlatformKey);
    button.setAttribute("aria-pressed", String(platform.stableKey === state.selectedPlatformKey));

    const number = document.createElement("span");
    number.className = "platform-index";
    number.textContent = String(index + 1).padStart(2, "0");

    const copy = document.createElement("span");
    copy.className = "platform-copy";

    const name = document.createElement("strong");
    name.textContent = platform.name || platform.id;

    const subtitle = document.createElement("small");
    subtitle.textContent = [
      platform.manufacturer,
      platform.hardware
    ].filter(Boolean).join(" · ") || platform.id;

    copy.append(name, subtitle);

    const arrow = document.createElement("span");
    arrow.className = "platform-arrow";
    arrow.textContent = "↗";

    button.append(number, copy, arrow);
    button.addEventListener("click", () => selectPlatform(platform));
    platformList.append(button);
  });
}

function renderCatalog(catalog: CatalogSummary): void {
  state.catalog = catalog;
  state.selectedPlatformKey =
    catalog.platforms.find((platform) => platform.stableKey === catalog.lastSelectedPlatformKey)?.stableKey
    ?? catalog.platforms[0]?.stableKey
    ?? null;
  state.gamelistsByPlatform = Object.fromEntries(
    catalog.platforms
      .filter((platform) => Boolean(platform.gamelistPath))
      .map((platform) => [platform.stableKey, platform.gamelistPath as string])
  );
  state.gamelistPath = state.selectedPlatformKey
    ? state.gamelistsByPlatform[state.selectedPlatformKey] ?? null
    : null;
  state.gamePage = null;
  state.selectedGameIndex = null;
  state.gamesRequestId += 1;
  state.detailsRequestId += 1;
  state.gamesBusy = false;
  gameSearchInput.value = "";

  element("platform-total").textContent = String(catalog.platformCount).padStart(2, "0");
  element("rail-summary-text").textContent =
    `${catalog.uniquePlatformIds} IDs distintos · ${catalog.distinctEmulators} emuladores`;

  const duplicateCount = catalog.duplicateIds.length;
  element("catalog-state").textContent =
    duplicateCount > 0 ? `${duplicateCount} ID(S) REPETIDO(S)` : "CATÁLOGO CARREGADO";
  element("catalog-state").classList.toggle("warning", duplicateCount > 0);

  renderPlatformList();
  renderSelectedPlatform(selectedPlatform());
  renderGameLibraryState();
  const currentPlatform = selectedPlatform();
  if (currentPlatform) void loadInputProfiles(currentPlatform);

  if (state.gamelistPath) {
    statusMessage("Gamelist encontrada automaticamente na pasta roms. Carregando biblioteca...");
    void loadPlatformGames(state.gamelistPath, 1);
  } else {
    statusMessage("Nenhuma gamelist correspondente foi encontrada em roms\\[pasta da plataforma]\\gamelist.xml. A seleção manual continua disponível.");
  }
}

async function loadCatalog(): Promise<void> {
  if (!state.systemsPath || !state.settingsPath || state.busy) return;

  state.busy = true;
  updateLoadButton();
  setFeedback("O núcleo Rust está lendo e validando os arquivos selecionados.");

  try {
    const catalog = await invoke<CatalogSummary>("load_platform_catalog", {
      systemsPath: state.systemsPath,
      settingsPath: state.settingsPath
    });

    renderCatalog(catalog);
    setFeedback(
      `Catálogo importado: ${catalog.platformCount} registros, ${catalog.uniquePlatformIds} IDs distintos e ${catalog.distinctEmulators} emuladores.`
    );
    showToast("Catálogo carregado pelo núcleo Rust.");
  } catch (error) {
    const message = String(error);
    setFeedback(`Não foi possível carregar o catálogo: ${message}`, true);
    showToast("Falha ao importar as configurações.", true);
  } finally {
    state.busy = false;
    updateLoadButton();
    updateLibraryControls();
  }
}

function renderGameLibraryState(message?: string): void {
  const platform = selectedPlatform();
  const title = element<HTMLSpanElement>("game-platform-label");
  const status = element<HTMLSpanElement>("game-library-state");

  if (!state.catalog || !platform) {
    title.textContent = "Aguardando catálogo de plataformas";
    status.textContent = "SEM CATÁLOGO";
    gamelistPathLabel.textContent = "Importe as configurações para habilitar a biblioteca.";
    renderEmptyGameList("A biblioteca será vinculada após a importação das plataformas.");
    clearGameDetails("Selecione uma plataforma para começar.");
  } else {
    title.textContent = `${platform.name || platform.id} · ${platform.id}`;
    if (state.gamelistPath) {
      gamelistPathLabel.textContent = displayPath(state.gamelistPath);
      status.textContent = state.gamesBusy ? "CARREGANDO" : "GAMELIST VINCULADA";
    } else {
      gamelistPathLabel.textContent =
        `Não encontrada em roms\\[plataforma]\\gamelist.xml${state.romsDirectory ? ` · ${displayPath(state.romsDirectory)}` : ""}`;
      status.textContent = "GAMELIST NÃO ENCONTRADA";
    }

    if (message) {
      renderEmptyGameList(message);
      clearGameDetails("Selecione um jogo na lista para ver seus detalhes.");
    } else if (!state.gamePage) {
      renderEmptyGameList(
        state.gamelistPath
          ? "Carregue a gamelist para visualizar os jogos."
          : "Não foi encontrada uma gamelist automática. Confira roms\\[pasta da plataforma] ou selecione o XML manualmente."
      );
      clearGameDetails("Os metadados e as mídias aparecerão aqui.");
    }
  }

  updateLibraryControls();
}

function renderEmptyGameList(message: string): void {
  gameList.replaceChildren();
  const empty = document.createElement("div");
  empty.className = "game-list-empty";
  const marker = document.createElement("span");
  marker.className = "game-empty-marker";
  marker.textContent = "—";
  const title = document.createElement("strong");
  title.textContent = "Biblioteca sem jogos";
  const detail = document.createElement("span");
  detail.textContent = message;
  empty.append(marker, title, detail);
  gameList.append(empty);

  element<HTMLSpanElement>("game-count").textContent = "00";
  element<HTMLSpanElement>("game-page-label").textContent = "PÁGINA —";
}

function fileName(path: string): string {
  return path.split(/[\\/]/).filter(Boolean).pop() ?? path;
}

async function chooseGamelist(): Promise<void> {
  const platform = selectedPlatform();
  if (!platform || !state.systemsPath || !state.settingsPath) return;

  try {
    const selected = await open({
      multiple: false,
      directory: false,
      filters: [
        {
          name: "Lista de jogos EmulationStation",
          extensions: ["xml"]
        }
      ]
    });

    if (typeof selected !== "string") return;
    if (state.selectedPlatformKey !== platform.stableKey) {
      showToast("A plataforma mudou durante a seleção. Selecione a gamelist novamente.", true);
      return;
    }

    state.gamelistPath = selected;
    state.gamelistsByPlatform[platform.stableKey] = selected;
    gameSearchInput.value = "";
    renderGameLibraryState();
    await loadPlatformGames(selected, 1);
  } catch (error) {
    showToast(`Não foi possível selecionar a gamelist: ${String(error)}`, true);
  }
}

async function loadPlatformGames(gamelistPath: string, page: number): Promise<void> {
  const platform = selectedPlatform();
  if (!platform || !state.systemsPath || !state.settingsPath) return;

  const requestId = ++state.gamesRequestId;
  state.gamesBusy = true;
  state.gamePage = null;
  state.selectedGameIndex = null;
  state.detailsRequestId += 1;
  state.gamelistPath = gamelistPath;
  state.gamelistsByPlatform[platform.stableKey] = gamelistPath;
  renderGameLibraryState();
  statusMessage("O núcleo Rust está importando e pesquisando a gamelist.");

  try {
    const result = await invoke<GameLibraryPage>("load_platform_games", {
      systemsPath: state.systemsPath,
      settingsPath: state.settingsPath,
      platformKey: platform.stableKey,
      gamelistPath,
      searchText: gameSearchInput.value.trim() || null,
      favoritesOnly: state.gameFilter === "favorites",
      recentOnly: state.gameFilter === "recent",
      page
    });

    if (requestId !== state.gamesRequestId) return;

    state.gamePage = result;
    state.selectedGameIndex = result.entries[0]?.originalIndex ?? null;
    statusMessage(
      `${result.totalEntries} resultado(s) nesta consulta · ${result.catalogGameCount} jogo(s) no catálogo de origem.`
    );
    renderGamePage();

    if (state.selectedGameIndex !== null) {
      await loadGameDetails(state.selectedGameIndex);
    } else {
      clearGameDetails("Nenhum jogo corresponde à pesquisa atual.");
    }
  } catch (error) {
    if (requestId === state.gamesRequestId) {
      statusMessage("A importação foi interrompida. Verifique se o arquivo selecionado é uma gamelist de jogos.");
      state.gamePage = null;
      state.selectedGameIndex = null;
      renderGameLibraryState("Não foi possível ler esta gamelist. Confira o XML e a plataforma selecionada.");
      showToast(`Falha ao importar a gamelist: ${String(error)}`, true);
    }
  } finally {
    if (requestId === state.gamesRequestId) {
      state.gamesBusy = false;
      renderGamePage();
      updateLibraryControls();
    }
  }
}

function statusMessage(message: string): void {
  element<HTMLParagraphElement>("game-library-feedback").textContent = message;
}

function renderGamePage(): void {
  const page = state.gamePage;
  gameList.replaceChildren();

  if (!page) {
    renderEmptyGameList("Selecione uma plataforma e abra a gamelist.xml correspondente.");
    updateLibraryControls();
    return;
  }

  element<HTMLSpanElement>("game-count").textContent =
    String(page.totalEntries).padStart(2, "0");
  element<HTMLSpanElement>("game-page-label").textContent =
    page.totalPages > 0 ? `PÁGINA ${page.page} / ${page.totalPages}` : "PÁGINA —";

  if (page.entries.length === 0) {
    renderEmptyGameList("Nenhum jogo encontrado com o filtro informado.");
    updateLibraryControls();
    return;
  }

  page.entries.forEach((entry, offset) => {
    const button = document.createElement("button");
    button.type = "button";
    button.className = "game-row";
    button.classList.toggle("selected", entry.originalIndex === state.selectedGameIndex);
    button.setAttribute("aria-pressed", String(entry.originalIndex === state.selectedGameIndex));

    const index = document.createElement("span");
    index.className = "game-row-index";
    index.textContent = String((page.page - 1) * page.pageSize + offset + 1).padStart(3, "0");

    const copy = document.createElement("span");
    copy.className = "game-row-copy";

    const name = document.createElement("strong");
    name.textContent = entry.name || fileName(entry.path);

    const subtitle = document.createElement("small");
    subtitle.textContent = [
      entry.genre,
      entry.kind === "folder" ? "PASTA" : fileName(entry.path)
    ].filter(Boolean).join(" · ");

    copy.append(name, subtitle);

    const indicators = document.createElement("span");
    indicators.className = "game-row-indicators";
    if (entry.isFavorite) {
      const favorite = document.createElement("span");
      favorite.className = "game-favorite";
      favorite.textContent = "★";
      favorite.title = "Favorito";
      indicators.append(favorite);
    }
    if (entry.hasImage) {
      const image = document.createElement("span");
      image.className = "game-media-indicator";
      image.textContent = "IMG";
      image.title = "Possui referência de imagem";
      indicators.append(image);
    }
    if (entry.isRecent) {
      const recent = document.createElement("span");
      recent.className = "game-media-indicator recent-indicator";
      recent.textContent = "REC";
      recent.title = entry.launchCount ? `Iniciado ${entry.launchCount} vez(es)` : "Jogo recente";
      indicators.append(recent);
    }

    button.append(index, copy, indicators);
    button.addEventListener("click", () => {
      state.selectedGameIndex = entry.originalIndex;
      renderGamePage();
      void loadGameDetails(entry.originalIndex);
    });
    gameList.append(button);
  });

  updateLibraryControls();
}

async function loadGameDetails(entryIndex: number): Promise<void> {
  const platform = selectedPlatform();
  if (!platform || !state.systemsPath || !state.settingsPath || !state.gamelistPath) return;

  const requestId = ++state.detailsRequestId;
  showGameDetailsLoading();

  try {
    const details = await invoke<GameDetailsSummary>("load_game_details", {
      systemsPath: state.systemsPath,
      settingsPath: state.settingsPath,
      platformKey: platform.stableKey,
      gamelistPath: state.gamelistPath,
      entryIndex
    });

    if (requestId !== state.detailsRequestId) return;
    renderGameDetails(details);
  } catch (error) {
    if (requestId === state.detailsRequestId) {
      clearGameDetails(`Não foi possível carregar os detalhes: ${String(error)}`);
    }
  }
}

function clearLaunchPlan(): void {
  state.launchPlan = null;
  launchPlanPanel.hidden = true;
  launchPlanBindings.replaceChildren();
  launchPlanWarnings.replaceChildren();
  launchCommandTemplate.textContent = "";
  state.preparedLaunch = null;
  preparedLaunchArgumentsJson = null;
  preparedCommandPanel.hidden = true;
  preparedCommand.textContent = "";
  startGameButton.hidden = true;
  startGameButton.disabled = true;
  prepareExecutionButton.disabled = false;
}

function selectedEmulator(): EmulatorOption | null {
  const platform = selectedPlatform();
  if (!platform || !launchEmulatorSelect.value) return null;
  return platform.emulators.find((item) => item.id === launchEmulatorSelect.value) ?? null;
}

function updatePrepareLaunchButton(): void {
  const emulator = selectedEmulator();
  const coreRequired = Boolean(emulator && emulator.cores.length > 0);
  const validCore = !coreRequired || Boolean(launchCoreSelect.value);
  prepareLaunchButton.disabled =
    state.launchBusy ||
    state.selectedGameKind !== "game" ||
    !state.selectedPlatformKey ||
    !state.gamelistPath ||
    state.selectedGameIndex === null ||
    !emulator ||
    !validCore;
  prepareLaunchButton.classList.toggle("loading", state.launchBusy);
}

function refreshLaunchCoreOptions(): void {
  const emulator = selectedEmulator();
  launchCoreSelect.replaceChildren();

  const prompt = document.createElement("option");
  prompt.value = "";
  prompt.textContent = emulator?.cores.length ? "Selecione o núcleo" : "Não se aplica";
  launchCoreSelect.append(prompt);

  if (emulator?.cores.length) {
    emulator.cores.forEach((coreId) => {
      const option = document.createElement("option");
      option.value = coreId;
      option.textContent = coreId;
      launchCoreSelect.append(option);
    });
    launchCoreSelect.disabled = false;
  } else {
    launchCoreSelect.disabled = true;
  }

  clearLaunchPlan();
  updatePrepareLaunchButton();
}

function renderLaunchControls(kind: "game" | "folder"): void {
  const platform = selectedPlatform();
  state.selectedGameKind = kind;
  launchPanel.hidden = kind !== "game";
  launchEmulatorSelect.replaceChildren();

  if (!platform || platform.emulators.length === 0) {
    const option = document.createElement("option");
    option.value = "";
    option.textContent = "Nenhum emulador associado";
    launchEmulatorSelect.append(option);
    launchEmulatorSelect.disabled = true;
    launchCoreSelect.replaceChildren();
    launchCoreSelect.disabled = true;
    clearLaunchPlan();
    updatePrepareLaunchButton();
    return;
  }

  launchEmulatorSelect.disabled = false;
  platform.emulators.forEach((emulator) => {
    const option = document.createElement("option");
    option.value = emulator.id;
    option.textContent = emulator.id;
    launchEmulatorSelect.append(option);
  });

  refreshLaunchCoreOptions();
}

function appendLaunchWarning(warning: LaunchWarningSummary): void {
  const item = document.createElement("div");
  item.className = "launch-warning";
  item.textContent = warning.kind === "runtimePlaceholderRequired"
    ? `Vinculação pendente: ${warning.placeholder ?? "variável de execução"}`
    : `Extensão não declarada na plataforma: ${warning.extension ?? "desconhecida"}`;
  launchPlanWarnings.append(item);
}

function renderLaunchPlan(plan: LaunchPlanSummary): void {
  state.launchPlan = plan;
  launchPlanPanel.hidden = false;

  const ready = plan.readiness === "bindingsResolved";
  launchPlanReadiness.textContent = ready
    ? "VINCULAÇÕES CONHECIDAS"
    : "EXIGE VINCULAÇÕES DE AMBIENTE";
  launchPlanReadiness.classList.toggle("ready", ready);
  launchPlanReadiness.classList.toggle("warning", !ready);

  launchCommandTemplate.textContent = plan.commandTemplate;
  launchPlanBindings.replaceChildren();

  if (plan.bindings.length === 0) {
    const empty = document.createElement("p");
    empty.className = "launch-empty";
    empty.textContent = "O template não contém marcadores para vincular.";
    launchPlanBindings.append(empty);
  } else {
    plan.bindings.forEach((binding) => {
      const row = document.createElement("div");
      row.className = "launch-binding";
      const key = document.createElement("code");
      key.textContent = binding.placeholder;
      const value = document.createElement("span");
      value.textContent = binding.value ?? "PENDENTE · RESOLUÇÃO EM TEMPO DE EXECUÇÃO";
      value.classList.toggle("pending", binding.value === null);
      row.append(key, value);
      launchPlanBindings.append(row);
    });
  }

  launchPlanWarnings.replaceChildren();
  if (plan.warnings.length === 0) {
    const noWarnings = document.createElement("p");
    noWarnings.className = "launch-empty";
    noWarnings.textContent = "Nenhum aviso nesta preparação.";
    launchPlanWarnings.append(noWarnings);
  } else {
    plan.warnings.forEach(appendLaunchWarning);
  }

  prepareExecutionButton.hidden = false;
  prepareExecutionButton.disabled = false;
  showToast("Plano de execução validado pelo núcleo Rust.");
}

async function prepareLaunch(): Promise<void> {
  const platform = selectedPlatform();
  if (
    !platform ||
    !state.systemsPath ||
    !state.settingsPath ||
    !state.gamelistPath ||
    state.selectedGameIndex === null ||
    state.selectedGameKind !== "game"
  ) {
    return;
  }

  const emulator = selectedEmulator();
  if (!emulator) {
    showToast("A plataforma não possui um emulador selecionado.", true);
    return;
  }

  const coreId = emulator.cores.length > 0 ? launchCoreSelect.value || null : null;
  if (emulator.cores.length > 0 && !coreId) {
    showToast("Selecione o núcleo do emulador antes de preparar a execução.", true);
    return;
  }

  state.launchBusy = true;
  clearLaunchPlan();
  updatePrepareLaunchButton();

  try {
    const plan = await invoke<LaunchPlanSummary>("build_launch_preview", {
      systemsPath: state.systemsPath,
      settingsPath: state.settingsPath,
      platformKey: platform.stableKey,
      gamelistPath: state.gamelistPath,
      entryIndex: state.selectedGameIndex,
      emulatorId: emulator.id,
      coreId
    });
    renderLaunchPlan(plan);
  } catch (error) {
    showToast(`Não foi possível preparar o plano: ${String(error)}`, true);
  } finally {
    state.launchBusy = false;
    updatePrepareLaunchButton();
  }
}

function showGameDetailsLoading(): void {
  state.selectedGameKind = null;
  clearLaunchPlan();
  launchPanel.hidden = true;
  updatePrepareLaunchButton();
  const content = element<HTMLDivElement>("game-details-content");
  const empty = element<HTMLDivElement>("game-details-empty");
  content.hidden = true;
  empty.hidden = false;
  empty.querySelector("strong")!.textContent = "Carregando detalhes";
  empty.querySelector("span")!.textContent = "O núcleo Rust está resolvendo os metadados e as referências de mídia.";
}

function clearGameDetails(message: string): void {
  state.selectedGameKind = null;
  clearLaunchPlan();
  launchPanel.hidden = true;
  const content = element<HTMLDivElement>("game-details-content");
  const empty = element<HTMLDivElement>("game-details-empty");
  content.hidden = true;
  empty.hidden = false;
  empty.querySelector("strong")!.textContent = "Nenhum jogo selecionado";
  empty.querySelector("span")!.textContent = message;
  element<HTMLImageElement>("game-cover").removeAttribute("src");
  element<HTMLDivElement>("game-cover-placeholder").hidden = false;
  favoriteToggleButton.hidden = true;
  gameVideo.pause();
  gameVideo.removeAttribute("src");
  gameVideo.load();
  gameVideo.hidden = true;
}

function appendDetail(parent: HTMLElement, label: string, value: string | null): void {
  if (!value) return;
  const item = document.createElement("div");
  item.className = "game-detail-field";
  const key = document.createElement("span");
  key.textContent = label;
  const content = document.createElement("strong");
  content.textContent = value;
  item.append(key, content);
  parent.append(item);
}

function renderGameDetails(details: GameDetailsSummary): void {
  element<HTMLDivElement>("game-details-empty").hidden = true;
  renderLaunchControls(details.kind);
  const content = element<HTMLDivElement>("game-details-content");
  content.hidden = false;

  element<HTMLHeadingElement>("game-detail-title").textContent =
    details.name || fileName(details.path);
  element<HTMLParagraphElement>("game-detail-path").textContent = details.path;
  element<HTMLParagraphElement>("game-description").textContent =
    details.description || "Esta entrada não possui descrição cadastrada.";

  const image = element<HTMLImageElement>("game-cover");
  const placeholder = element<HTMLDivElement>("game-cover-placeholder");
  if (details.imageDataUrl) {
    image.src = details.imageDataUrl;
    image.alt = details.name || "Arte do jogo";
    image.hidden = false;
    placeholder.hidden = true;
  } else {
    image.removeAttribute("src");
    image.hidden = true;
    placeholder.hidden = false;
  }

  const metadata = element<HTMLDivElement>("game-detail-metadata");
  metadata.replaceChildren();
  appendDetail(metadata, "GÊNERO", details.genre);
  appendDetail(metadata, "LANÇAMENTO", details.releaseDate);
  appendDetail(metadata, "DESENVOLVEDORA", details.developer);
  appendDetail(metadata, "PUBLICADORA", details.publisher);
  appendDetail(metadata, "JOGADORES", details.players);
  appendDetail(metadata, "NOTA", details.rating);
  appendDetail(metadata, "EXECUÇÕES", details.playCount);
  appendDetail(metadata, "ÚLTIMA EXECUÇÃO", details.lastPlayed);

  const media = element<HTMLDivElement>("game-media-status");
  media.replaceChildren();
  if (details.mediaAssets.length === 0) {
    const none = document.createElement("span");
    none.className = "media-chip missing";
    none.textContent = "SEM REFERÊNCIAS DE MÍDIA";
    media.append(none);
  } else {
    details.mediaAssets.forEach((asset) => {
      const chip = document.createElement("span");
      chip.className = `media-chip ${asset.availability === "file" ? "available" : "missing"}`;
      chip.textContent = `${asset.mediaType.toUpperCase()} · ${asset.availability.toUpperCase()}`;
      media.append(chip);
    });
  }

  const favorite = details.favorite === true ? "FAVORITO" : "JOGO";
  element<HTMLSpanElement>("game-detail-kind").textContent =
    details.kind === "folder" ? "PASTA" : favorite;
  favoriteToggleButton.hidden = details.kind !== "game";
  favoriteToggleButton.textContent = details.isFavorite ? "★ Remover dos favoritos" : "☆ Adicionar aos favoritos";
  favoriteToggleButton.classList.toggle("is-favorite", details.isFavorite);

  if (details.videoDataUrl) {
    gameVideo.src = details.videoDataUrl;
    gameVideo.hidden = false;
  } else {
    gameVideo.pause();
    gameVideo.removeAttribute("src");
    gameVideo.load();
    gameVideo.hidden = true;
  }
}


function readRuntimeBindings(): Record<string, string> {
  const raw = runtimeBindingsInput.value.trim();
  if (!raw) return {};
  const parsed: unknown = JSON.parse(raw);
  if (typeof parsed !== "object" || parsed === null || Array.isArray(parsed)) {
    throw new Error("As vinculações adicionais devem ser um objeto JSON.");
  }
  const result: Record<string, string> = {};
  for (const [key, value] of Object.entries(parsed)) {
    if (typeof value !== "string") {
      throw new Error(`A vinculação ${key} precisa ter um valor textual.`);
    }
    result[key] = value;
  }
  return result;
}

function currentLaunchArguments(): {
  systemsPath: string;
  settingsPath: string;
  platformKey: string;
  gamelistPath: string;
  entryIndex: number;
  emulatorId: string;
  coreId: string | null;
  runtimeBindings: Record<string, string>;
} | null {
  const platform = selectedPlatform();
  const emulator = selectedEmulator();
  if (
    !platform || !emulator || !state.systemsPath || !state.settingsPath ||
    !state.gamelistPath || state.selectedGameIndex === null
  ) return null;
  const coreId = emulator.cores.length > 0 ? launchCoreSelect.value || null : null;
  if (emulator.cores.length > 0 && !coreId) {
    throw new Error("Selecione o núcleo do emulador.");
  }
  return {
    systemsPath: state.systemsPath,
    settingsPath: state.settingsPath,
    platformKey: platform.stableKey,
    gamelistPath: state.gamelistPath,
    entryIndex: state.selectedGameIndex,
    emulatorId: emulator.id,
    coreId,
    runtimeBindings: readRuntimeBindings()
  };
}

async function prepareFinalExecution(): Promise<void> {
  try {
    const args = currentLaunchArguments();
    if (!args) {
      showToast("Selecione um jogo, emulador e núcleo antes de preparar o comando.", true);
      return;
    }

    prepareExecutionButton.disabled = true;
    prepareExecutionButton.classList.add("loading");
    state.preparedLaunch = await invoke<PreparedLaunchSummary>("prepare_game_execution", args);
    preparedLaunchArgumentsJson = JSON.stringify(args);

    preparedCommand.textContent = [
      `Executável: ${state.preparedLaunch.program}`,
      "",
      "Argumentos:",
      ...(state.preparedLaunch.args.length > 0
        ? state.preparedLaunch.args.map((argument, index) => `  [${index + 1}] ${argument}`)
        : ["  (nenhum)"])
    ].join("\n");

    preparedCommandPanel.hidden = false;
    startGameButton.hidden = false;
    startGameButton.disabled = false;
    showToast("Comando final preparado. Nenhum processo foi iniciado.");
  } catch (error) {
    state.preparedLaunch = null;
    preparedLaunchArgumentsJson = null;
    preparedCommandPanel.hidden = true;
    startGameButton.hidden = true;
    showToast(`Não foi possível preparar a execução: ${String(error)}`, true);
  } finally {
    prepareExecutionButton.disabled = false;
    prepareExecutionButton.classList.remove("loading");
  }
}

async function startSelectedGame(): Promise<void> {
  if (!state.preparedLaunch || !preparedLaunchArgumentsJson) {
    showToast("Prepare o comando final antes de iniciar o jogo.", true);
    return;
  }

  let args: ReturnType<typeof currentLaunchArguments>;
  try {
    args = currentLaunchArguments();
  } catch (error) {
    showToast(String(error), true);
    return;
  }
  if (!args) {
    showToast("A seleção atual do jogo não está completa.", true);
    return;
  }
  if (JSON.stringify(args) !== preparedLaunchArgumentsJson) {
    clearLaunchPlan();
    showToast("A seleção ou os argumentos mudaram. Prepare o comando novamente antes de iniciar.", true);
    return;
  }

  const accepted = window.confirm(
    `Iniciar o jogo com este emulador?\n\n${state.preparedLaunch.program}\n\nO UGEE iniciará o processo diretamente.`
  );
  if (!accepted) return;

  try {
    startGameButton.disabled = true;
    startGameButton.classList.add("loading");

    const result = await invoke<SessionStartResult>("start_game_session", args);
    showToast(
      result.persistenceWarning
        ? result.persistenceWarning
        : `Jogo iniciado. Sessão ${result.session.id} · PID ${result.session.processId}.`,
      Boolean(result.persistenceWarning)
    );
    await refreshSessions();
  } catch (error) {
    showToast(`Falha ao iniciar o jogo: ${String(error)}`, true);
  } finally {
    startGameButton.disabled = false;
    startGameButton.classList.remove("loading");
  }
}

function renderSessions(): void {
  sessionsList.replaceChildren();
  const active = state.sessions.filter((session) => session.state.state === "running").length;
  sessionsCount.textContent = `${active} ATIVA(S) · ${state.sessions.length} REGISTRADA(S)`;

  if (state.sessions.length === 0) {
    const empty = document.createElement("div");
    empty.className = "sessions-empty";
    empty.textContent = "Nenhum jogo iniciado nesta sessão do UGEE.";
    sessionsList.append(empty);
    return;
  }

  [...state.sessions].sort((left, right) => right.id - left.id).forEach((session) => {
    const row = document.createElement("article");
    row.className = "session-row";

    const details = document.createElement("div");
    details.className = "session-copy";
    const title = document.createElement("strong");
    title.textContent = fileName(session.gamePath);
    const subtitle = document.createElement("span");
    subtitle.textContent = `${session.platformId} · ${session.emulatorId}${session.coreId ? ` / ${session.coreId}` : ""} · PID ${session.processId}`;
    const status = document.createElement("small");
    status.className = session.state.state === "running" ? "session-running" : "session-finished";
    status.textContent = session.state.state === "running"
      ? `EM EXECUÇÃO · ${Math.floor(session.elapsedMs / 1000)} s`
      : `${session.state.state === "terminated" ? "ENCERRADA PELO UGEE" : "FINALIZADA"} · código ${session.state.code ?? "indisponível"}`;
    details.append(title, subtitle, status);

    const actions = document.createElement("div");
    actions.className = "session-actions";
    if (session.state.state === "running") {
      const stop = document.createElement("button");
      stop.type = "button";
      stop.className = "secondary-button danger-button";
      stop.textContent = "Encerrar";
      stop.addEventListener("click", () => void terminateSession(session.id));
      actions.append(stop);
    } else {
      const forget = document.createElement("button");
      forget.type = "button";
      forget.className = "secondary-button";
      forget.textContent = "Remover";
      forget.addEventListener("click", () => void forgetSession(session.id));
      actions.append(forget);
    }

    row.append(details, actions);
    sessionsList.append(row);
  });
}

async function refreshSessions(): Promise<void> {
  try {
    state.sessions = await invoke<SessionSnapshot[]>("list_game_sessions");
    renderSessions();
  } catch (error) {
    showToast(`Não foi possível atualizar as sessões: ${String(error)}`, true);
  }
}

async function terminateSession(sessionId: number): Promise<void> {
  if (!window.confirm(`Encerrar a sessão ${sessionId}? O processo do emulador será finalizado.`)) return;
  try {
    await invoke<SessionSnapshot>("terminate_game_session", { sessionId });
    await refreshSessions();
    showToast(`Sessão ${sessionId} encerrada.`);
  } catch (error) {
    showToast(`Não foi possível encerrar a sessão: ${String(error)}`, true);
  }
}

async function forgetSession(sessionId: number): Promise<void> {
  try {
    await invoke("forget_game_session", { sessionId });
    await refreshSessions();
  } catch (error) {
    showToast(`Não foi possível remover a sessão: ${String(error)}`, true);
  }
}

async function toggleSelectedFavorite(): Promise<void> {
  const platform = selectedPlatform();
  const entry = state.gamePage?.entries.find((item) => item.originalIndex === state.selectedGameIndex);
  if (!platform || !entry || entry.kind !== "game") return;

  try {
    const favorite = await invoke<boolean>("toggle_game_favorite", {
      platformKey: platform.stableKey,
      gamePath: entry.path
    });
    favoriteToggleButton.textContent = favorite ? "★ Remover dos favoritos" : "☆ Adicionar aos favoritos";
    favoriteToggleButton.classList.toggle("is-favorite", favorite);

    if (state.gameFilter === "favorites" && !favorite) {
      await loadPlatformGames(state.gamelistPath!, state.gamePage?.page ?? 1);
    } else if (state.gamePage) {
      state.gamePage.entries = state.gamePage.entries.map((item) =>
        item.originalIndex === entry.originalIndex
          ? { ...item, isFavorite: favorite }
          : item
      );
      renderGamePage();
      await loadGameDetails(entry.originalIndex);
    }

    showToast(favorite ? "Jogo adicionado aos favoritos." : "Jogo removido dos favoritos.");
  } catch (error) {
    showToast(`Não foi possível atualizar o favorito: ${String(error)}`, true);
  }
}

async function loadInputProfiles(platform: PlatformSummary): Promise<void> {
  state.inputProfiles = [];
  state.inputProfileSource = null;
  state.selectedInputProfileId = null;
  inputProfileSelect.replaceChildren();
  inputProfileSelect.disabled = true;

  try {
    if (!state.systemsPath || !state.settingsPath) return;
    const summary = await invoke<InputProfilesSummary>("load_input_profiles", {
      systemsPath: state.systemsPath,
      settingsPath: state.settingsPath,
      platformKey: platform.stableKey
    });
    if (state.selectedPlatformKey !== platform.stableKey) return;

    state.inputProfiles = summary.profiles;
    state.inputProfileSource = summary.sourceFile;
    const prompt = document.createElement("option");
    prompt.value = "";
    prompt.textContent = summary.profiles.length ? "Selecione um perfil" : "Sem perfil configurado";
    inputProfileSelect.append(prompt);

    summary.profiles.forEach((profile) => {
      const option = document.createElement("option");
      option.value = profile.id;
      option.textContent = `${profile.displayName} · ${profile.deadzonePercent}% zona morta`;
      inputProfileSelect.append(option);
    });

    inputProfileSelect.disabled = summary.profiles.length === 0;
    inputProfileHint.textContent = summary.sourceFile
      ? `${summary.profiles.length} perfil(is) personalizado(s) disponível(is) em ${summary.sourceFile}.`
      : "Perfil padrão da Gamepad API carregado automaticamente. Para personalizar os botões, copie config\\input_profiles.example.json para config\\input_profiles.json.";
    if (summary.profiles.length > 0) {
      inputProfileSelect.value = summary.profiles[0].id;
      state.selectedInputProfileId = summary.profiles[0].id;
    }
  } catch (error) {
    inputProfileHint.textContent = `Não foi possível carregar os perfis de controle: ${String(error)}`;
  }
}

function activeInputProfile(): InputProfileOption | null {
  return state.inputProfiles.find((profile) => profile.id === state.selectedInputProfileId) ?? null;
}

function focusListItem(containerSelector: string, itemSelector: string, delta: number): void {
  const container = document.querySelector<HTMLElement>(containerSelector);
  if (!container) return;
  const items = [...container.querySelectorAll<HTMLButtonElement>(itemSelector)]
    .filter((item) => !item.disabled);
  if (items.length === 0) return;

  const current = items.indexOf(document.activeElement as HTMLButtonElement);
  const next = current < 0
    ? 0
    : Math.max(0, Math.min(items.length - 1, current + delta));
  items[next].focus();
  items[next].scrollIntoView({ block: "nearest" });
}

function applyNavigationControl(control: string): void {
  if (control === "up" || control === "down") {
    const focus = document.activeElement;
    if (focus instanceof HTMLElement && focus.closest("#platform-list")) {
      focusListItem("#platform-list", ".platform-item", control === "up" ? -1 : 1);
    } else if (focus instanceof HTMLElement && focus.closest("#game-list")) {
      focusListItem("#game-list", ".game-row", control === "up" ? -1 : 1);
    } else {
      focusListItem("#platform-list", ".platform-item", 0);
    }
    return;
  }

  if (control === "left" || control === "right") {
    const focus = document.activeElement;
    if (control === "right" && focus instanceof HTMLElement && focus.closest("#platform-list")) {
      focusListItem("#game-list", ".game-row", 0);
    } else if (control === "left" && focus instanceof HTMLElement && focus.closest("#game-list")) {
      const selected = platformList.querySelector<HTMLButtonElement>(".platform-item.selected");
      selected?.focus();
    }
    return;
  }

  if (control === "a") {
    const focused = document.activeElement;
    if (focused instanceof HTMLElement && focused !== document.body) {
      focused.click();
    } else {
      focusListItem("#platform-list", ".platform-item", 0);
    }
    return;
  }

  if (control === "b") {
    const selected = platformList.querySelector<HTMLButtonElement>(".platform-item.selected");
    selected?.focus();
    return;
  }

  if (control === "select" && !favoriteToggleButton.hidden) {
    favoriteToggleButton.click();
  } else if (control === "start" && !prepareLaunchButton.disabled) {
    prepareLaunchButton.click();
  }
}

function gamepadBindingPressed(
  gamepad: Gamepad,
  binding: InputProfileBinding,
  deadzone: number
): boolean {
  const source = binding.source;
  if (source.kind === "button") {
    return Boolean(gamepad.buttons[source.index]?.pressed);
  }
  if (source.kind === "axis") {
    const value = gamepad.axes[source.index] ?? 0;
    return source.direction === "negative" ? value < -deadzone : value > deadzone;
  }
  const dpadButton = {
    up: 12,
    down: 13,
    left: 14,
    right: 15
  }[source.direction];
  return Boolean(gamepad.buttons[dpadButton]?.pressed);
}

let previousGamepadControls = new Set<string>();
function pollGamepadNavigation(): void {
  const connected = Array.from(navigator.getGamepads?.() ?? []).find(
    (gamepad): gamepad is Gamepad => Boolean(gamepad?.connected)
  );
  if (connected) {
    const profile = activeInputProfile();
    if (profile) {
      const active = new Set<string>();
      const deadzone = Math.max(0.1, Math.min(0.9, profile.deadzonePercent / 100));
      for (const binding of profile.bindings) {
        if (gamepadBindingPressed(connected, binding, deadzone)) active.add(binding.control);
      }
      for (const control of active) {
        if (!previousGamepadControls.has(control)) applyNavigationControl(control);
      }
      previousGamepadControls = active;
    }
  } else {
    previousGamepadControls = new Set<string>();
  }
  window.requestAnimationFrame(pollGamepadNavigation);
}

function configureKeyboardNavigation(): void {
  window.addEventListener("keydown", (event) => {
    const target = event.target;
    if (target instanceof HTMLInputElement || target instanceof HTMLTextAreaElement ||
        target instanceof HTMLSelectElement || (target instanceof HTMLElement && target.isContentEditable)) {
      return;
    }

    const focused = document.activeElement;
    const inPlatforms = focused instanceof HTMLElement && Boolean(focused.closest("#platform-list"));
    const inGames = focused instanceof HTMLElement && Boolean(focused.closest("#game-list"));
    const selectedPlatform = platformList.querySelector<HTMLButtonElement>(".platform-item.selected");

    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      if (inPlatforms) {
        focusListItem("#platform-list", ".platform-item", event.key === "ArrowUp" ? -1 : 1);
      } else if (inGames) {
        focusListItem("#game-list", ".game-row", event.key === "ArrowUp" ? -1 : 1);
      } else {
        // A navegação começa da janela, sem exigir clique prévio na lista.
        focusListItem("#platform-list", ".platform-item", 0);
      }
    } else if (event.key === "ArrowRight") {
      if (inPlatforms || (!inGames && selectedPlatform)) {
        event.preventDefault();
        focusListItem("#game-list", ".game-row", 0);
      }
    } else if (event.key === "ArrowLeft") {
      if (inGames) {
        event.preventDefault();
        selectedPlatform?.focus();
      }
    } else if (event.key === "Escape") {
      selectedPlatform?.focus();
    }
  });
}

function configureGamepadEvents(): void {
  window.addEventListener("gamepadconnected", (event) => {
    const gamepadEvent = event as GamepadEvent;
    inputDeviceStatus.textContent = `CONTROLE CONECTADO · ${gamepadEvent.gamepad.id.slice(0, 32)}`;
  });
  window.addEventListener("gamepaddisconnected", () => {
    inputDeviceStatus.textContent = "TECLADO DISPONÍVEL";
    previousGamepadControls = new Set<string>();
  });
  window.requestAnimationFrame(pollGamepadNavigation);
}

function configureGameFilters(): void {
  document.querySelectorAll<HTMLButtonElement>("[data-game-filter]").forEach((button) => {
    button.addEventListener("click", () => {
      const filter = button.dataset.gameFilter;
      if (filter !== "all" && filter !== "favorites" && filter !== "recent") return;
      state.gameFilter = filter;
      document.querySelectorAll("[data-game-filter]").forEach((item) => {
        item.classList.toggle("active", item === button);
      });
      if (state.gamelistPath) void loadPlatformGames(state.gamelistPath, 1);
    });
  });
}

function configureNavigation(): void {
  document.querySelectorAll<HTMLButtonElement>("[data-nav]").forEach((button) => {
    button.addEventListener("click", () => {
      const target = button.dataset.nav;
      document.querySelectorAll("[data-nav]").forEach((item) => {
        item.classList.toggle("active", item === button);
      });

      if (target === "settings") {
        element("catalog-setup").scrollIntoView({ behavior: "smooth", block: "center" });
      } else if (target === "platforms") {
        // O trilho permanece fixo na coluna direita; apenas reposiciona a lista interna.
        platformList.scrollTo({ top: 0, behavior: "smooth" });
      } else if (target === "sessions") {
        element("sessions-panel").scrollIntoView({ behavior: "smooth", block: "start" });
      } else if (target === "controls") {
        element("input-panel").scrollIntoView({ behavior: "smooth", block: "start" });
      } else {
        element("game-library-panel").scrollIntoView({ behavior: "smooth", block: "start" });
      }
    });
  });
}

async function initialize(): Promise<void> {
  element("choose-systems").addEventListener("click", () => void chooseConfigFile("systems"));
  element("choose-settings").addEventListener("click", () => void chooseConfigFile("settings"));
  element("browse-root-directory").addEventListener("click", () => void browseRootDirectory());
  element("save-root-directory").addEventListener("click", () => void saveRootDirectory());
  rootDirectoryInput.addEventListener("keydown", (event) => {
    if (event.key === "Enter") void saveRootDirectory();
  });
  loadButton.addEventListener("click", () => void loadCatalog());
  chooseGamelistButton.addEventListener("click", () => void chooseGamelist());
  searchGamesButton.addEventListener("click", () => {
    if (state.gamelistPath) void loadPlatformGames(state.gamelistPath, 1);
  });
  clearSearchButton.addEventListener("click", () => {
    gameSearchInput.value = "";
    if (state.gamelistPath) void loadPlatformGames(state.gamelistPath, 1);
  });
  gameSearchInput.addEventListener("keydown", (event) => {
    if (event.key === "Enter" && state.gamelistPath) {
      void loadPlatformGames(state.gamelistPath, 1);
    }
  });
  previousPageButton.addEventListener("click", () => {
    if (state.gamelistPath && state.gamePage && state.gamePage.page > 1) {
      void loadPlatformGames(state.gamelistPath, state.gamePage.page - 1);
    }
  });
  nextPageButton.addEventListener("click", () => {
    if (
      state.gamelistPath &&
      state.gamePage &&
      state.gamePage.page < state.gamePage.totalPages
    ) {
      void loadPlatformGames(state.gamelistPath, state.gamePage.page + 1);
    }
  });
  launchEmulatorSelect.addEventListener("change", refreshLaunchCoreOptions);
  launchCoreSelect.addEventListener("change", () => {
    clearLaunchPlan();
    updatePrepareLaunchButton();
  });
  prepareLaunchButton.addEventListener("click", () => void prepareLaunch());
  prepareExecutionButton.addEventListener("click", () => void prepareFinalExecution());
  startGameButton.addEventListener("click", () => void startSelectedGame());
  favoriteToggleButton.addEventListener("click", () => void toggleSelectedFavorite());
  inputProfileSelect.addEventListener("change", () => {
    state.selectedInputProfileId = inputProfileSelect.value || null;
    previousGamepadControls = new Set<string>();
  });

  configureGameFilters();
  configureKeyboardNavigation();
  configureGamepadEvents();
  configureNavigation();
  renderGameLibraryState();

  try {
    const info = await invoke<AppInfo>("app_info");
    element("app-version").textContent = `v${info.version}`;
    element("footer-version").textContent = info.version;
  } catch {
    element("app-version").textContent = "CORE OFFLINE";
  }

  try {
    const installation = await invoke<InstallationInfo>("get_installation_info");
    applyInstallationInfo(installation);
    if (
      installation.configFilesFound &&
      installation.systemsPath &&
      installation.settingsPath
    ) {
      setFeedback("Arquivos es_systems.cfg e es_settings.cfg encontrados. Importando automaticamente...");
      await loadCatalog();
    }
  } catch (error) {
    setFeedback(`Não foi possível detectar a instalação automaticamente: ${String(error)}`, true);
    installationSource.textContent = "FALHA NA DETECÇÃO";
  }

  updateLoadButton();
  updateLibraryControls();
  renderSessions();
  await refreshSessions();
  window.setInterval(() => void refreshSessions(), 2500);
}

void initialize();
