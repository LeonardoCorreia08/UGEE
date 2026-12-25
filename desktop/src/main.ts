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
}

interface DuplicatePlatformId {
  id: string;
  occurrences: number;
}

interface CatalogSummary {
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
  mediaAssets: MediaAssetSummary[];
  imageDataUrl: string | null;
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
  detailsRequestId: 0
};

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
  state.selectedPlatformKey = catalog.platforms[0]?.stableKey ?? null;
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

function showGameDetailsLoading(): void {
  const content = element<HTMLDivElement>("game-details-content");
  const empty = element<HTMLDivElement>("game-details-empty");
  content.hidden = true;
  empty.hidden = false;
  empty.querySelector("strong")!.textContent = "Carregando detalhes";
  empty.querySelector("span")!.textContent = "O núcleo Rust está resolvendo os metadados e as referências de mídia.";
}

function clearGameDetails(message: string): void {
  const content = element<HTMLDivElement>("game-details-content");
  const empty = element<HTMLDivElement>("game-details-empty");
  content.hidden = true;
  empty.hidden = false;
  empty.querySelector("strong")!.textContent = "Nenhum jogo selecionado";
  empty.querySelector("span")!.textContent = message;
  element<HTMLImageElement>("game-cover").removeAttribute("src");
  element<HTMLDivElement>("game-cover-placeholder").hidden = false;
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
}

void initialize();
