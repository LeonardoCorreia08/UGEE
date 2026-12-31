import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { GameSessionGate, GamepadEdges, suspendPreview } from "./game-session";
import { open } from "@tauri-apps/plugin-dialog";
import { keyboardControl, isDirection, mappedControls, pageStep, buttonPressed,
  deviceKey, updateFaceMapping, FACE_CONTROLS, type FaceControl, type FaceMapping,
  type InputBinding } from "./navigation";
import {
  CarouselEngine,
  DEFAULT_GAME_CAROUSEL,
  DEFAULT_SYSTEM_CAROUSEL,
  type CarouselItem,
  type CarouselConfig
} from "./carousel-engine";
import {
  loadGamePartsTheme,
  resolveSystemThemeId,
  gamePartsAsset,
  systemStandaloneAsset,
  systemThemeAsset,
  type ThemeProfile
} from "./theme-engine";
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
  themeId: string;
  romPathTemplate: string;
  romDirectory: string;
  gamelistPath: string | null;
  gamelistGenerated: boolean;
  acceptedExtensions: string[];
  romFileCount: number;
  emulatorCount: number;
  coreCount: number;
  emulators: EmulatorOption[];
}

interface PlatformCarouselItem extends CarouselItem {
  platform: PlatformSummary;
}

interface GameCarouselItem extends CarouselItem {
  entry: GameLibraryEntry;
}

interface GameCarouselAsset {
  originalIndex: number;
  imageDataUrl: string | null;
  mediaType: string | null;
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
  romsDirectory: string | null;
  romsDirectoryExists: boolean;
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
  previewVideoIndices?: number[];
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
  screenshotDataUrl: string | null;
  fanartDataUrl: string | null;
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

interface InputProfileOption {
  id: string;
  displayName: string;
  deadzonePercent: number;
  bindingCount: number;
  bindings: InputBinding[];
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
  inputProfileSelectionsByPlatform: Record<string, string>;
}

const INPUT_PROFILE_SELECTIONS_KEY = "ugee.inputProfileSelectionsByPlatform";

function readInputProfileSelections(): Record<string, string> {
  try {
    const raw = window.localStorage.getItem(INPUT_PROFILE_SELECTIONS_KEY);
    const parsed: unknown = raw ? JSON.parse(raw) : {};
    if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) return {};
    return Object.fromEntries(
      Object.entries(parsed).filter(([key, value]) => key.length > 0 && typeof value === "string")
    );
  } catch {
    return {};
  }
}

function saveInputProfileSelections(): void {
  try {
    window.localStorage.setItem(
      INPUT_PROFILE_SELECTIONS_KEY,
      JSON.stringify(state.inputProfileSelectionsByPlatform)
    );
  } catch {
    // A seleção continua válida durante a sessão mesmo se a persistência local estiver indisponível.
  }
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
  selectedInputProfileId: null,
  inputProfileSelectionsByPlatform: readInputProfileSelections()
};

let consoleLaunchExpanded = false;
type OptionsPage = "browse" | "game" | "advanced" | "main" | "quick" | "hardware" | "search" | "audio" | "interface";
let optionsPage: OptionsPage | null = null;
const optionsHistory: OptionsPage[] = [];
let listSort = "source";
let initialLetter = "";
let draftLetter = "";
let draftSort = "source";
let draftFilter: "all" | "favorites" | "recent" = "all";
let previewMuted = false;
let previewVolume = 40;
let previewEnabled = true;
let titleOnlyView = false;
let currentGameDetails: GameDetailsSummary | null = null;
const gameSession = new GameSessionGate();
const gamepadEdges = new GamepadEdges();
let sessionPreviewReload = false;
let pendingLaunchRequest: number | null = null;
let pendingPageTurn = false;
const FACE_MAPPING_KEY = "ugee.controllerFaceMapping.v1";
let faceMappings: Record<string, FaceMapping> = Object.create(null);
try {
  const raw = JSON.parse(window.localStorage.getItem(FACE_MAPPING_KEY) ?? "{}");
  if (raw && typeof raw === "object" && !Array.isArray(raw)) {
    for (const [key, value] of Object.entries(raw)) {
      if (!value || typeof value !== "object") continue;
      const mapping: FaceMapping = {};
      for (const action of FACE_CONTROLS) {
        const index = (value as Record<string, unknown>)[action];
        if (typeof index === "number" && Number.isInteger(index) && index >= 0 && index < 256) mapping[action] = index;
      }
      faceMappings[key] = mapping;
    }
  }
} catch { /* defaults remain usable */ }
let calibration: { action: FaceControl; armed: boolean } | null = null;
let lastDeviceKey: string | null = null;
function persistFaceMappings(): void {
  try { window.localStorage.setItem(FACE_MAPPING_KEY, JSON.stringify(faceMappings)); } catch { /* settings remain in memory */ }
}
const splashStartedAt = performance.now();

function updateSplashProgress(percent: number, message: string): void {
  const bounded = Math.max(0, Math.min(100, Math.round(percent)));
  splashStatus.textContent = message;
  splashPercent.textContent = `${bounded}%`;
  splashProgressFill.style.width = `${bounded}%`;
}

function finishStartupSplash(): void {
  updateSplashProgress(100, "Biblioteca carregada. Bom jogo!");
  const minimumVisibleMs = 850;
  const remaining = Math.max(0, minimumVisibleMs - (performance.now() - splashStartedAt));
  window.setTimeout(() => {
    startupSplash.classList.add("is-hidden");
    window.setTimeout(() => startupSplash.remove(), 520);
  }, remaining);
}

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
const visualProfileSelect = element<HTMLSelectElement>("visual-profile-select");
const visualProfileStatus = element<HTMLParagraphElement>("visual-profile-status");
const prepareLaunchButton = element<HTMLButtonElement>("prepare-launch");
const launchPlanPanel = element<HTMLDivElement>("launch-plan");
const launchPlanReadiness = element<HTMLSpanElement>("launch-plan-readiness");
const launchPlanBindings = element<HTMLDivElement>("launch-plan-bindings");
const launchPlanWarnings = element<HTMLDivElement>("launch-plan-warnings");
const launchCommandTemplate = element<HTMLElement>("launch-command-template");
const favoriteToggleButton = element<HTMLButtonElement>("toggle-favorite");
const prepareExecutionButton = element<HTMLButtonElement>("prepare-execution");
const startGameButton = element<HTMLButtonElement>("start-game");
const preparedCommandPanel = element<HTMLDivElement>("prepared-command-panel");
const preparedCommand = element<HTMLPreElement>("prepared-command");
const gameVideo = element<HTMLVideoElement>("game-video");
const startupSplash = element<HTMLElement>("startup-splash");
const splashStatus = element<HTMLSpanElement>("splash-status");
const splashPercent = element<HTMLElement>("splash-percent");
const splashProgressFill = element<HTMLElement>("splash-progress-fill");
const consoleArt = element<HTMLImageElement>("console-art");
const consoleBackdrop = element<HTMLImageElement>("console-backdrop");
const consoleThemeFrame = element<HTMLImageElement>("console-theme-frame");
const consoleGameMarquee = element<HTMLImageElement>("console-game-marquee");
const consoleSystemLogo = element<HTMLImageElement>("console-system-logo");
const consoleThemePointer = element<HTMLImageElement>("console-theme-pointer");
const consoleThemeBrand = element<HTMLImageElement>("console-theme-brand");
const systemCarouselHost = element<HTMLDivElement>("system-carousel");
const gameCarouselHost = element<HTMLDivElement>("game-carousel");
const consoleArtPlaceholder = element<HTMLDivElement>("console-art-placeholder");
const consolePreviewImage = element<HTMLImageElement>("console-preview-image");
const consolePreviewPlaceholder = element<HTMLDivElement>("console-preview-placeholder");
const consoleLaunchToggle = element<HTMLButtonElement>("console-launch-toggle");
const consoleGamesToggle = element<HTMLButtonElement>("console-games-toggle");
const consoleEnterPlatform = element<HTMLButtonElement>("console-enter-platform");
const consoleBackPlatforms = element<HTMLButtonElement>("console-back-platforms");
const consoleMenuToggle = element<HTMLButtonElement>("console-menu-toggle");
const consoleMenuDrawer = element<HTMLDivElement>("console-menu-drawer");
const consoleGamesDrawer = element<HTMLDivElement>("console-games-drawer");
const consoleLaunchHost = element<HTMLDivElement>("console-launch-host");
const consoleVideoHost = element<HTMLDivElement>("console-video-host");
const consoleBezel = element<HTMLImageElement>("console-bezel");
const consoleScreenFrame = element<HTMLDivElement>("console-screen-frame");
const sessionsList = element<HTMLDivElement>("sessions-list");
const sessionsCount = element<HTMLSpanElement>("sessions-count");
const inputProfileSelect = element<HTMLSelectElement>("input-profile-select");
const inputDeviceStatus = element<HTMLSpanElement>("input-device-status");
const inputProfileHint = element<HTMLParagraphElement>("input-profile-hint");
const workspace = element<HTMLElement>("workspace");
const consoleGameScene = element<HTMLDivElement>("console-game-scene");
const consoleScreenHeading = element<HTMLDivElement>("console-screen-heading");
const consoleGamesPlaceholder = element<HTMLDivElement>("console-games-placeholder");
const consoleGameDescription = element<HTMLParagraphElement>("console-game-description");
const consoleBottomBar = document.querySelector<HTMLDivElement>(".console-bottom-bar");
const consoleSceneDrawerNodes = [consoleMenuDrawer, consoleGamesDrawer, consoleLaunchHost];

// Os elementos de seleção de jogo são movidos para uma camada full-screen
// durante a navegação de jogos e voltam aos pais originais ao retornar à
// seleção de plataformas. Comentários-âncora preservam a posição original.
const consoleGameSceneNodes: HTMLElement[] = [
  consoleScreenHeading,
  consoleGamesPlaceholder,
  gameCarouselHost,
  consoleScreenFrame,
  consoleGameDescription,
  ...(consoleBottomBar ? [consoleBottomBar] : []),
  ...consoleSceneDrawerNodes
];
const consoleGameSceneAnchors = new Map<HTMLElement, Comment>();
for (const node of consoleGameSceneNodes) {
  const anchor = document.createComment(`UGEE game-scene anchor: ${node.id || node.className}`);
  node.parentNode?.insertBefore(anchor, node);
  consoleGameSceneAnchors.set(node, anchor);
}

function setConsoleGameScene(active: boolean): void {
  if (active) {
    consoleGameScene.hidden = false;
    for (const node of consoleGameSceneNodes) consoleGameScene.append(node);
    return;
  }

  for (const node of consoleGameSceneNodes) {
    const anchor = consoleGameSceneAnchors.get(node);
    const parent = anchor?.parentNode;
    if (parent) parent.insertBefore(node, anchor.nextSibling);
  }
  consoleGameScene.hidden = true;
}

const platformCarousel = new CarouselEngine<PlatformCarouselItem>(
  platformList,
  DEFAULT_SYSTEM_CAROUSEL,
  (item) => selectPlatform(item.platform),
  "system-carousel"
);
const systemCarousel = new CarouselEngine<PlatformCarouselItem>(
  systemCarouselHost,
  DEFAULT_SYSTEM_CAROUSEL,
  (item) => selectPlatform(item.platform),
  "system-carousel",
  (item) => previewPlatformSelection(item.platform)
);
const gameCarousel = new CarouselEngine<GameCarouselItem>(
  gameCarouselHost,
  DEFAULT_GAME_CAROUSEL,
  (item) => selectGameEntry(item.entry.originalIndex),
  "game-carousel",
  (_item, delta) => moveSelectedGame(delta)
);

let themeProfile: ThemeProfile = {
  systemCarousel: { ...DEFAULT_SYSTEM_CAROUSEL },
  gameCarousel: { ...DEFAULT_GAME_CAROUSEL },
  systemVideoViewport: { left: 0.35, top: 0.085, width: 0.6, height: 0.8, rotation: 0, roundCorners: 0.025 },
  videoViewport: { left: 0.35, top: 0.085, width: 0.6, height: 0.8, rotation: 0, roundCorners: 0.025 },
  fanartEnabled: true,
  systemAssetBase: "",
  systemWallpaperPaths: [],
  systemCharacterPaths: [],
  systemLogoPaths: [],
  gameFramePaths: [],
  gameLogoPaths: [],
  systemPointerPaths: [],
  gamePointerPaths: [],
  systemClientPaths: [],
  gameClientPaths: [],
  systemLogoPlacement: { left: 0.25, top: 0.01, width: 0.28, height: 0.28, rotation: -4, zIndex: 998 },
  gameLogoPlacement: { left: 0.837, top: 0.1, width: 0.1, height: 0.1, rotation: 0, zIndex: 400 },
  gameMarqueePlacement: { left: 0.4935, top: 0.0345, width: 0.253, height: 0.199, rotation: 0, zIndex: 900 },
  systemPointerPlacement: { left: 0.9285, top: 0.4125, width: 0.075, height: 0.175, rotation: 0, zIndex: 60 },
  gamePointerPlacement: { left: -0.0005, top: 0.4275, width: 0.045, height: 0.145, rotation: 0, zIndex: 999 },
  systemClientPlacement: { left: 0.02, top: 0.92, width: 0.08, height: 0.08, rotation: 0, zIndex: 999 },
  gameClientPlacement: { left: 0.9, top: 0.92, width: 0.08, height: 0.08, rotation: 0, zIndex: 999 }
};
let activatedPlatformKey: string | null = null;
let gameCarouselAssetRequestId = 0;
const gameCarouselAssets = new Map<number, string>();
const gameCarouselAssetTypes = new Map<number, string>();
const gameCarouselAssetsLoaded = new Set<number>();

function applyVideoViewport(platform: PlatformSummary | null, mode: ConsoleScreenMode): void {
  const viewport = mode === "platforms"
    ? themeProfile.systemVideoViewport
    : themeProfile.videoViewport;
  consoleScreenFrame.style.setProperty("--theme-video-left", `${viewport.left * 100}%`);
  consoleScreenFrame.style.setProperty("--theme-video-top", `${viewport.top * 100}%`);
  consoleScreenFrame.style.setProperty("--theme-video-width", `${viewport.width * 100}%`);
  consoleScreenFrame.style.setProperty("--theme-video-height", `${viewport.height * 100}%`);
  consoleScreenFrame.style.setProperty("--theme-video-rotation", `${viewport.rotation}deg`);
  consoleScreenFrame.style.setProperty("--theme-video-radius", `${viewport.roundCorners * 100}%`);
  consoleScreenFrame.dataset.themeMode = mode;
  if (platform) consoleScreenFrame.dataset.themeId = resolveSystemThemeId(platform);
}

function themePathCandidates(paths: string[] | undefined, themeId: string): string[] {
  return (paths ?? []).map((path) => gamePartsAsset(path, themeId));
}

function platformWallpaperCandidates(themeId: string): string[] {
  return [
    ...themePathCandidates(themeProfile.systemWallpaperPaths, themeId),
    gamePartsAsset("_inc/wallpaper1/" + themeId + ".jpg", themeId),
    gamePartsAsset("_inc/wallpaper1/" + themeId + ".png", themeId),
    systemThemeAsset("default", "wall.jpg"),
    new URL("./assets/gameparts/wallpaper.png", window.location.href).toString()
  ].filter((value, index, all) => all.indexOf(value) === index);
}

function setConsoleBackdrop(key: string, candidates: string[]): void {
  const usable = candidates.filter(Boolean);
  if (consoleBackdrop.dataset.requestedTheme === key && consoleBackdrop.complete && consoleBackdrop.naturalWidth > 0) {
    consoleBackdrop.hidden = false;
    return;
  }
  if (usable.length === 0) {
    consoleBackdrop.hidden = true;
    consoleBackdrop.removeAttribute("src");
    return;
  }
  consoleBackdrop.dataset.requestedTheme = key;
  consoleBackdrop.dataset.fallbackIndex = "0";
  consoleBackdrop.hidden = false;
  consoleBackdrop.onerror = () => {
    const next = Number(consoleBackdrop.dataset.fallbackIndex ?? "0") + 1;
    if (usable[next]) {
      consoleBackdrop.dataset.fallbackIndex = String(next);
      consoleBackdrop.src = usable[next];
      return;
    }
    consoleBackdrop.hidden = true;
    consoleBackdrop.removeAttribute("src");
  };
  consoleBackdrop.onload = () => { consoleBackdrop.hidden = false; };
  consoleBackdrop.src = usable[0];
}

function setThemeLayerImage(image: HTMLImageElement, key: string, candidates: string[]): void {
  const usable = candidates.filter(Boolean);
  if (image.dataset.requestedTheme === key && image.complete && image.naturalWidth > 0) {
    image.hidden = false;
    return;
  }
  if (!usable.length) {
    image.hidden = true;
    image.removeAttribute("src");
    return;
  }
  image.dataset.requestedTheme = key;
  image.dataset.fallbackIndex = "0";
  image.hidden = false;
  image.onerror = () => {
    const next = Number(image.dataset.fallbackIndex ?? "0") + 1;
    if (usable[next]) {
      image.dataset.fallbackIndex = String(next);
      image.src = usable[next];
      return;
    }
    image.hidden = true;
    image.removeAttribute("src");
  };
  image.onload = () => { image.hidden = false; };
  image.src = usable[0];
}

const UGEE_SYMBOL_URL = new URL("./assets/ugee/ugee-symbol-transparent.webp", window.location.href).href;

function showUgeeSymbol(placement: ThemeProfile["systemLogoPlacement"]): void {
  applyThemePlacement(consoleThemeBrand, placement);
  consoleThemeBrand.alt = "UGEE";
  consoleThemeBrand.hidden = false;
  if (consoleThemeBrand.dataset.ugeeSymbol !== "brand-v2") {
    consoleThemeBrand.dataset.ugeeSymbol = "brand-v2";
    consoleThemeBrand.src = UGEE_SYMBOL_URL;
  }
}

function applyThemePlacement(image: HTMLImageElement, placement: ThemeProfile["systemLogoPlacement"]): void {
  image.style.setProperty("--theme-image-left", `${placement.left * 100}%`);
  image.style.setProperty("--theme-image-top", `${placement.top * 100}%`);
  image.style.setProperty("--theme-image-width", `${placement.width * 100}%`);
  image.style.setProperty("--theme-image-height", `${placement.height * 100}%`);
  image.style.setProperty("--theme-image-rotation", `${placement.rotation}deg`);
  image.style.setProperty("--theme-image-z", String(placement.zIndex));
}

function updateConsoleThemeFrame(platform: PlatformSummary | null, mode: ConsoleScreenMode): void {
  if (!platform) {
    consoleThemeFrame.hidden = true;
    consoleThemeFrame.removeAttribute("src");
    consoleGameMarquee.hidden = true;
    consoleGameMarquee.removeAttribute("src");
    consoleSystemLogo.hidden = true;
    consoleSystemLogo.removeAttribute("src");
    consoleThemePointer.hidden = true;
    consoleThemePointer.removeAttribute("src");
    showUgeeSymbol(mode === "platforms" ? themeProfile.systemClientPlacement : themeProfile.gameClientPlacement);
    if (mode === "platforms") {
      consoleBackdrop.classList.add("is-system-background");
      setConsoleBackdrop("platform:default", [
        systemThemeAsset("default", "wall.jpg"),
        new URL("./assets/gameparts/wallpaper.png", window.location.href).toString()
      ]);
    } else {
      consoleBackdrop.hidden = true;
      consoleBackdrop.removeAttribute("src");
    }
    return;
  }

  const themeId = resolveSystemThemeId(platform);
  // Menu-01 usa wallpaper1 + char.png, com a roda de sistemas à direita.
  // gamecarousel usa character.png como composição 1920x1080 e mantém o vídeo
  // no recorte preto definido por md_video no XML.
  const frameCandidates = mode === "platforms"
    ? [
        ...themePathCandidates(themeProfile.systemCharacterPaths, themeId),
        systemStandaloneAsset(themeId, "char.png"),
        systemStandaloneAsset("default", "_inc/char-d.png"),
        systemThemeAsset("default", "char-d.png")
      ]
    : [
        ...themePathCandidates(themeProfile.gameFramePaths, themeId),
        systemThemeAsset(themeId, "character.png"),
        systemThemeAsset("default", "character.png")
      ];
  const logoCandidates = mode === "platforms"
    ? [
        ...themePathCandidates(themeProfile.systemLogoPaths, themeId),
        systemThemeAsset(themeId, "system2.png"),
        systemThemeAsset(themeId, "system1.png"),
        systemThemeAsset(themeId, "system.png")
      ]
    : [
        ...themePathCandidates(themeProfile.gameLogoPaths, themeId),
        systemThemeAsset(themeId, "system2.png"),
        systemThemeAsset(themeId, "system1.png"),
        systemThemeAsset(themeId, "system.png")
      ];

  if (mode === "platforms") {
    consoleGameMarquee.hidden = true;
    applyThemePlacement(consoleSystemLogo, themeProfile.systemLogoPlacement);
    applyThemePlacement(consoleThemePointer, themeProfile.systemPointerPlacement);
    applyThemePlacement(consoleThemeBrand, themeProfile.systemClientPlacement);
    consoleSystemLogo.hidden = false;
    if (consoleSystemLogo.dataset.requestedTheme !== `${mode}:${themeId}`) {
      consoleSystemLogo.dataset.requestedTheme = `${mode}:${themeId}`;
      consoleSystemLogo.dataset.fallbackIndex = "0";
      consoleSystemLogo.onerror = () => {
        const next = Number(consoleSystemLogo.dataset.fallbackIndex ?? "0") + 1;
        if (logoCandidates[next]) {
          consoleSystemLogo.dataset.fallbackIndex = String(next);
          consoleSystemLogo.src = logoCandidates[next];
          return;
        }
        consoleSystemLogo.hidden = true;
      };
      consoleSystemLogo.onload = () => { consoleSystemLogo.hidden = false; };
      consoleSystemLogo.src = logoCandidates[0];
    } else if (consoleSystemLogo.complete && consoleSystemLogo.naturalWidth > 0) {
      consoleSystemLogo.hidden = false;
    }
    consoleBackdrop.classList.add("is-system-background");
    setConsoleBackdrop(`platform:${themeId}`, platformWallpaperCandidates(themeId));
    setThemeLayerImage(
      consoleThemePointer,
      `platform:${themeId}`,
      themePathCandidates(themeProfile.systemPointerPaths, themeId)
    );
    showUgeeSymbol(themeProfile.systemClientPlacement);
  } else {
    applyThemePlacement(consoleSystemLogo, themeProfile.gameLogoPlacement);
    applyThemePlacement(consoleGameMarquee, themeProfile.gameMarqueePlacement);
    applyThemePlacement(consoleThemePointer, themeProfile.gamePointerPlacement);
    applyThemePlacement(consoleThemeBrand, themeProfile.gameClientPlacement);
    // A tela de jogos troca o backdrop por fanart; marcar esse estado garante
    // que a arte de plataforma seja recarregada ao voltar para a roda de sistemas.
    consoleBackdrop.dataset.requestedTheme = `game:${themeId}`;
    consoleBackdrop.classList.remove("is-system-background");
    // A composição character.png já contém a arte e a janela. Só uma fanart
    // real do jogo será aplicada por renderGameDetails; não reaproveitar wallpaper.
    consoleBackdrop.hidden = true;
    consoleBackdrop.removeAttribute("src");
    if (consoleSystemLogo.dataset.requestedTheme !== `${mode}:${themeId}`) {
      consoleSystemLogo.dataset.requestedTheme = `${mode}:${themeId}`;
      consoleSystemLogo.dataset.fallbackIndex = "0";
      consoleSystemLogo.onerror = () => {
        const next = Number(consoleSystemLogo.dataset.fallbackIndex ?? "0") + 1;
        if (logoCandidates[next]) {
          consoleSystemLogo.dataset.fallbackIndex = String(next);
          consoleSystemLogo.src = logoCandidates[next];
          return;
        }
        consoleSystemLogo.hidden = true;
      };
      consoleSystemLogo.onload = () => { consoleSystemLogo.hidden = false; };
      consoleSystemLogo.src = logoCandidates[0];
    } else if (consoleSystemLogo.complete && consoleSystemLogo.naturalWidth > 0) {
      consoleSystemLogo.hidden = false;
    }
    setThemeLayerImage(
      consoleThemePointer,
      `games:${themeId}`,
      themePathCandidates(themeProfile.gamePointerPaths, themeId)
    );
    showUgeeSymbol(themeProfile.gameClientPlacement);
  }

  const frameRequestKey = `${mode}:${themeId}`;
  if (consoleThemeFrame.dataset.requestedTheme !== frameRequestKey) {
    consoleThemeFrame.dataset.requestedTheme = frameRequestKey;
    consoleThemeFrame.dataset.fallbackIndex = "0";
    consoleThemeFrame.onerror = () => {
      const next = Number(consoleThemeFrame.dataset.fallbackIndex ?? "0") + 1;
      if (frameCandidates[next]) {
        consoleThemeFrame.dataset.fallbackIndex = String(next);
        consoleThemeFrame.src = frameCandidates[next];
        return;
      }
      consoleThemeFrame.hidden = true;
      consoleThemeFrame.removeAttribute("src");
    };
    consoleThemeFrame.onload = () => {
      consoleThemeFrame.hidden = false;
      consoleThemeFrame.dataset.themeId = themeId;
      // A moldura GameParts já contém o recorte do vídeo; não sobrepor com
      // o bezel genérico de console que era usado na interface anterior.
      consoleBezel.hidden = true;
      consoleScreenFrame.classList.remove("has-bezel");
    };
    consoleThemeFrame.src = frameCandidates[0];
  } else if (consoleThemeFrame.complete && consoleThemeFrame.naturalWidth > 0) {
    consoleThemeFrame.hidden = false;
  }
  applyVideoViewport(platform, mode);
}

function platformWheelItems(platforms: PlatformSummary[]): PlatformCarouselItem[] {
  return platforms.map((platform) => {
    const themeId = resolveSystemThemeId(platform);
    const title = platformDisplayLabel(platform);
    return {
      id: platform.stableKey,
      title,
      subtitle: [platform.manufacturer, platform.hardware].filter(Boolean).join(" · ") || platform.id,
      imageUrl: systemThemeAsset(themeId, "system2.png"),
      imageFallbackUrls: [
        systemThemeAsset(themeId, "system1.png"),
        systemThemeAsset(themeId, "system.png"),
        systemThemeAsset("default", "system2.png"),
        systemThemeAsset("default", "system1.png")
      ],
      fallback: platform.id.replace(/[^a-z0-9]/gi, "").slice(0, 4).toUpperCase(),
      metadata: `${platform.emulatorCount} emulador(es)`,
      platform
    };
  });
}

type ConsoleScreenMode = "platforms" | "games";
let consoleScreenMode: ConsoleScreenMode = "platforms";

function focusSelected(): void {
  const host = consoleScreenMode === "games" ? gameCarouselHost : systemCarouselHost;
  const item = host.querySelector<HTMLButtonElement>(".carousel-card.is-selected");
  (item ?? (consoleScreenMode === "games" ? consoleBackPlatforms : consoleEnterPlatform)).focus({ preventScroll: true });
}

function setMenuOpen(open: boolean): void {
  if (open) { openOptions("main"); }
  else if (optionsPage === "main" || optionsHistory.includes("main")) closeOptions();
  consoleMenuDrawer.hidden = true;
}
function setGameListOpen(open: boolean): void {
  // The old technical list is no longer opened in console mode.
  consoleGamesDrawer.hidden = true;
  if (open) openOptions("search");
}
function setOptionsOpen(open: boolean): void {
  if (open && consoleScreenMode === "games" && state.gamelistPath && !state.gamesBusy) openOptions("browse");
  else if (!open && optionsPage !== null) closeOptions();
  launchPanel.hidden = true;
}
function closeOptions(): void {
  optionsPage = null;
  optionsHistory.length = 0;
  consoleLaunchExpanded = false;
  element("ugee-options").hidden = true;
  element("app").inert = false;
  consoleGamesToggle.setAttribute("aria-expanded", "false");
  consoleMenuToggle.setAttribute("aria-expanded", "false");
}
function openOptions(page: OptionsPage, child = false): void {
  pendingLaunchRequest = null;
  if (child && optionsPage) optionsHistory.push(optionsPage);
  else optionsHistory.length = 0;
  optionsPage = page;
  if (page === "browse") { draftLetter = initialLetter; draftSort = listSort; draftFilter = state.gameFilter; }
  element("app").inert = true;
  consoleLaunchExpanded = true; // protects focus and pending launch from asynchronous media
  consoleMenuDrawer.hidden = true;
  consoleGamesDrawer.hidden = true;
  launchPanel.hidden = true;
  consoleGamesToggle.setAttribute("aria-expanded", String(page !== "main"));
  consoleMenuToggle.setAttribute("aria-expanded", String(page === "main"));
  element("ugee-options").hidden = false;
  renderOptions();
}
function backOptions(): void {
  const previous = optionsHistory.pop();
  if (previous) { optionsPage = previous; renderOptions(); }
  else { closeOptions(); focusSelected(); }
}
type OptionRow = { id: string; label: string; value?: string; description?: string; action?: () => void; change?: (delta: number) => void; disabled?: boolean; };
type OptionGroup = { title: string; rows: OptionRow[] };
function optionCycle<T>(values: readonly T[], current: T, delta: number): T {
  return values[(Math.max(0, values.indexOf(current)) + delta + values.length) % values.length];
}
function reloadOptionsGames(): void {
  closeOptions(); focusSelected();
  if (state.gamelistPath) void loadPlatformGames(state.gamelistPath, 1);
}
function openView(target: string): void {
  closeOptions();
  document.querySelector<HTMLButtonElement>(`[data-nav="${target}"]`)?.click();
}
function selectRandomGame(): void {
  const page = state.gamePage;
  if (!page?.totalEntries || !state.gamelistPath) return;
  const offset = Math.floor(Math.random() * page.totalEntries);
  const targetPage = Math.floor(offset / page.pageSize) + 1;
  closeOptions();
  if (targetPage === page.page) {
    const entry = page.entries[offset % page.pageSize];
    if (entry) selectGameEntry(entry.originalIndex);
  } else void loadPlatformGames(state.gamelistPath, targetPage, false, true, offset % page.pageSize);
}
function renderOptions(): void {
  const page = optionsPage;
  if (!page) return;
  const list = element<HTMLElement>("ugee-options-list");
  const description = element<HTMLElement>("ugee-options-description");
  const prior = (document.activeElement as HTMLElement | null)?.dataset.optionId;
  let groups: OptionGroup[] = [];
  const titles: Record<OptionsPage, string> = { browse: "Opções da biblioteca", game: "Opções do jogo", advanced: "Configuração do jogo", main: "Menu principal", quick: "Acesso rápido", hardware: "Ir para hardware", search: "Filtrar jogos", audio: "Áudio das prévias", interface: "Interface" };
  element("ugee-options").dataset.page = page;
  element("ugee-options-title").textContent = titles[page];
  const entry = selectedPlayableEntry();
  element("ugee-options-context").textContent = consoleScreenMode === "games" && entry
    ? (entry.name || fileName(entry.path)) : (selectedPlatform()?.name || "UGEE");
  const route = (id: OptionsPage, label: string, disabled = false): OptionRow => ({ id, label, action: () => openOptions(id, true), disabled });
  const filterNames = {all: "Todos",favorites: "Favoritos",recent: "Recentes"};
  const sorts = ["source","nameAsc","nameDesc","pathAsc","pathDesc"] as const;
  const sortNames: Record<string,string> = {source:"Catálogo original",nameAsc:"Nome A–Z",nameDesc:"Nome Z–A",pathAsc:"Arquivo A–Z",pathDesc:"Arquivo Z–A"};
  if((page === "game" || page === "advanced") && entry) renderLaunchControls("game");
  const profileRow: OptionRow = {
    id:"profile", label:"Perfil gráfico", value:visualProfileSelect.selectedOptions[0]?.textContent || "Original",
    description:visualProfileStatus.textContent || "Escolha como o jogo será renderizado.",
    change:delta => {
      const choices = Array.from(visualProfileSelect.options).map(o=>o.value);
      visualProfileSelect.value = optionCycle(choices,visualProfileSelect.value,delta);
      visualProfileSelect.dispatchEvent(new Event("change",{bubbles:true}));
      renderOptions();
    }
  };
  const selectRow = (id: string,label:string,select:HTMLSelectElement): OptionRow => ({
    id,label,value:select.selectedOptions[0]?.textContent || "Automático",disabled:select.disabled,
    change:delta=>{const choices=Array.from(select.options).filter(o=>!o.disabled && o.value).map(o=>o.value);
      if(!choices.length)return;select.value=optionCycle(choices,select.value,delta);
      select.dispatchEvent(new Event("change",{bubbles:true}));renderOptions();}
  });
  if (page === "browse") groups = [
    {title:"Navegação",rows:[
      {...route("search","Filtrar jogos por texto"),value:gameSearchInput.value || "Todos"},
      {id:"letter",label:"Filtrar pela letra inicial",value:draftLetter || "Todas",change:delta=>{draftLetter=optionCycle(["",..."ABCDEFGHIJKLMNOPQRSTUVWXYZ","#"],draftLetter,delta);renderOptions();},action:()=>{initialLetter=draftLetter;reloadOptionsGames();},description:"Use esquerda/direita para escolher; A aplica à biblioteca inteira."},
      {id:"random",label:"Selecionar jogo aleatório",action:selectRandomGame,disabled:!state.gamePage?.totalEntries},
      {id:"sort",label:"Ordenar jogos por",value:sortNames[draftSort],change:delta=>{draftSort=optionCycle([...sorts],draftSort as typeof sorts[number],delta);renderOptions();},action:()=>{listSort=draftSort;reloadOptionsGames();},description:"A aplica a ordenação a todas as páginas."},
      {id:"filter",label:"Coleção",value:filterNames[draftFilter],change:delta=>{draftFilter=optionCycle(["all","favorites","recent"],draftFilter,delta);renderOptions();},action:()=>{state.gameFilter=draftFilter;reloadOptionsGames();}},
    ]},
    {title:"Visualização",rows:[{id:"viewMode",label:"Modo de visualização",value:titleOnlyView?"Nomes dos jogos":"Carrossel de artes",action:()=>{titleOnlyView=!titleOnlyView;workspace.dataset.titleOnly=String(titleOnlyView);renderOptions();}},route("interface","Personalização da interface"),route("audio","Áudio das prévias")]},
    {title:"Jogo selecionado",rows:[route("game","Opções do jogo",!entry),route("advanced","Emulador e gráficos",!entry)]}
  ];
  else if (page === "game" || page === "advanced") {
    groups = [{title:"Renderização",rows:[profileRow,...(page==="advanced"?[selectRow("emulator","Emulador",launchEmulatorSelect),selectRow("core","Núcleo",launchCoreSelect)]:[route("advanced","Opções avançadas do jogo")])]},
      {title:"Coleção",rows:[{id:"favorite",label:entry?.isFavorite?"Remover dos favoritos":"Adicionar aos favoritos",disabled:!entry,action:()=>{closeOptions();void toggleSelectedFavorite();}}]},
      {title:"Executar",rows:[{id:"play",label:"Iniciar jogo",disabled:!entry,action:()=>{closeOptions();void startSelectedGame();}}]}];
  } else if(page==="main") groups=[
    {title:"Biblioteca",rows:[{id:"browse",label:"Opções de jogos",disabled:consoleScreenMode!=="games",action:()=>openOptions("browse",true)},route("hardware","Ir para hardware"),route("interface","Opções da interface"),route("audio","Opções de áudio")]},
    {title:"Sistema",rows:[{id:"controllers",label:"Configuração e controles",action:()=>openView("settings")},{id:"sessions",label:"Sessões de jogo",action:()=>openView("sessions")},{id:"platforms",label:"Gerenciar plataformas",action:()=>openView("platforms")},route("quick","Acesso rápido")]}
  ];
  else if(page==="hardware") {
    const platforms=state.catalog?.platforms ?? [];
    const byGroup=new Map<string,PlatformSummary[]>();
    for(const p of platforms){const group=p.hardware || p.group || "Plataformas";byGroup.set(group,[...(byGroup.get(group)??[]),p]);}
    groups=[...byGroup].map(([title,items])=>({title,rows:items.map(p=>({id:p.stableKey,label:p.name,value:`${p.romFileCount} jogos`,action:()=>{closeOptions();setConsoleScreen("platforms");selectPlatform(p);focusSelected();}}))}));
  } else if(page==="quick") groups=[{title:"Ações",rows:[
    {id:"reload",label:"Atualizar biblioteca",action:()=>{closeOptions();void loadCatalog();}},
    route("hardware","Trocar plataforma"),route("audio","Áudio da prévia"),
    {id:"settings",label:"Configurações",action:()=>openView("settings")},
    {id:"return",label:"Voltar à seleção de plataformas",action:returnToPlatformSelection}
  ]}];
  else if(page==="audio") groups=[{title:"Prévia de jogos",rows:[
    {id:"sound",label:"Som da prévia",value:previewMuted?"Desligado":"Ligado",action:()=>{previewMuted=!previewMuted;gameVideo.muted=previewMuted;renderOptions();}},
    {id:"volume",label:"Volume",value:`${previewVolume}%`,change:delta=>{previewVolume=Math.min(100,Math.max(0,previewVolume+delta*10));gameVideo.volume=previewVolume/100;renderOptions();}}
  ]}];
  else if(page==="interface") groups=[{title:"Apresentação",rows:[
    {id:"preview",label:"Reproduzir vídeo de demonstração",value:previewEnabled?"Ligado":"Desligado",action:()=>{previewEnabled=!previewEnabled;if(!previewEnabled)gameVideo.pause();else if(gameVideo.hasAttribute("src"))void gameVideo.play().catch(()=>{});renderOptions();}},
    {id:"list",label:"Voltar ao carrossel",action:()=>{closeOptions();focusSelected();}}
  ]}];
  list.replaceChildren(); description.textContent="";
  if(page==="search"){
    const form=document.createElement("form");form.className="ugee-options-search";
    const input=document.createElement("input");input.type="search";input.placeholder="Nome, gênero ou caminho";input.value=gameSearchInput.value;input.setAttribute("aria-label","Pesquisar jogo");
    const submit=document.createElement("button");submit.type="submit";submit.textContent="Aplicar pesquisa";
    const clear=document.createElement("button");clear.type="button";clear.textContent="Limpar pesquisa";
    clear.onclick=()=>{gameSearchInput.value="";initialLetter="";reloadOptionsGames();};
    form.onsubmit=e=>{e.preventDefault();gameSearchInput.value=input.value;initialLetter="";reloadOptionsGames();};
    form.append(input,submit,clear);list.append(form);input.focus();return;
  }
  for(const group of groups){
    const heading=document.createElement("h3");heading.textContent=group.title;list.append(heading);
    for(const row of group.rows){
      const button=document.createElement("button");button.type="button";button.className="ugee-option-row";button.dataset.optionId=row.id;button.disabled=!!row.disabled;
      const label=document.createElement("span");label.textContent=row.label;button.append(label);
      const value=document.createElement("span");value.className="ugee-option-value";value.textContent=row.change?`‹  ${row.value ?? ""}  ›`:row.value??"›";button.append(value);
      button.onfocus=()=>{description.textContent=row.description || "";button.scrollIntoView?.({block:"nearest"});};
      button.onclick=()=>{if(row.action)row.action();else row.change?.(1);};
      if(row.change)button.addEventListener("ugee-adjust",event=>row.change?.((event as CustomEvent<number>).detail));
      list.append(button);
    }
  }
  const rows=Array.from(list.querySelectorAll<HTMLButtonElement>("button:not(:disabled)"));
  (rows.find(r=>r.dataset.optionId===prior) ?? rows[0] ?? element<HTMLButtonElement>("ugee-options-close")).focus({preventScroll:true});
}
function optionsControl(control: string): void {
  if(control==="b"){backOptions();return;}
  if(control==="x" || control==="y"){closeOptions();focusSelected();return;}
  const list=element<HTMLElement>("ugee-options-list");
  const target=document.activeElement;
  if(control==="up"||control==="down"){focusOverlay(list,control==="up"?-1:1);return;}
  if((control==="left"||control==="right") && target instanceof HTMLButtonElement && list.contains(target)){
    target.dispatchEvent(new CustomEvent("ugee-adjust",{detail:control==="left"?-1:1}));return;
  }
  if(control==="a"){
    if(target instanceof HTMLInputElement && optionsPage==="search")target.form?.requestSubmit();
    else if(target instanceof HTMLButtonElement && element("ugee-options").contains(target))target.click();
  }
}
function closeConsoleOverlays(): void {
  setMenuOpen(false);
  setGameListOpen(false);
  setOptionsOpen(false);
}

function syncConsoleGamesPlaceholder(): void {
  const hasGames = Boolean(state.gamePage?.entries.length);
  const gamesScreenActive = consoleScreenMode === "games";

  // The placeholder must disappear as soon as the page contains games.
  // The CSS also explicitly honors [hidden] because theme rules use !important.
  consoleGamesPlaceholder.hidden = !gamesScreenActive || hasGames;
  gameCarouselHost.hidden = !gamesScreenActive || !hasGames;

  if (!gamesScreenActive || hasGames) return;

  const title = consoleGamesPlaceholder.querySelector("strong");
  const message = consoleGamesPlaceholder.querySelector("small");
  if (title) title.textContent = state.gamesBusy ? "CARREGANDO JOGOS" : "NENHUM JOGO ENCONTRADO";
  if (message) {
    message.textContent = state.gamesBusy
      ? "Lendo a lista de jogos e preparando o carrossel desta plataforma."
      : "Confira a pasta roms da plataforma e as extensões configuradas para este sistema.";
  }
}

function setConsoleScreen(mode: ConsoleScreenMode): void {
  if (consoleScreenMode !== mode) {
    state.detailsRequestId += 1;
    pendingLaunchRequest = null;
    closeConsoleOverlays();
  }
  consoleScreenMode = mode;
  setConsoleGameScene(mode === "games");
  workspace.dataset.consoleScreen = mode;
  const platformScreen = mode === "platforms";
  const currentPlatform = selectedPlatform();
  syncConsoleGamesPlaceholder();
  systemCarouselHost.hidden = !platformScreen;
  updateConsoleThemeFrame(currentPlatform, mode);
  const sectionLabel = element<HTMLSpanElement>("console-section-label");
  const featureLabel = element<HTMLSpanElement>("console-feature-label");

  sectionLabel.textContent = platformScreen ? "ESCOLHA A PLATAFORMA" : "BIBLIOTECA DA PLATAFORMA";
  featureLabel.textContent = platformScreen ? "PRÉVIA DA PLATAFORMA" : "JOGO SELECIONADO";
  consoleEnterPlatform.hidden = !platformScreen;
  consoleBackPlatforms.hidden = platformScreen;
  consoleGamesToggle.hidden = false;
  if (consoleGamesToggle.lastChild) consoleGamesToggle.lastChild.textContent = platformScreen ? " HARDWARE" : " OPÇÕES DO JOGO";
  consoleLaunchToggle.hidden = platformScreen;
  element<HTMLElement>("console-control-hints-platforms").hidden = !platformScreen;
  element<HTMLElement>("console-control-hints-games").hidden = platformScreen;

  if (platformScreen) {
    gameCarouselHost.hidden = true;
    consoleGamesDrawer.hidden = true;
    consoleGamesToggle.setAttribute("aria-expanded", "false");
    closeOptions();
    launchPanel.hidden = true;
    consoleLaunchToggle.setAttribute("aria-expanded", "false");
    const platform = selectedPlatform();
    element("console-game-title-main").textContent = platform?.name || "Escolha uma plataforma";
    element("console-game-genre").textContent = "SELEÇÃO DE SISTEMA";
    element("console-game-description").textContent = platform
      ? `${state.gamePage?.totalEntries ?? 0} jogos disponíveis. Pressione A ou Enter para abrir a biblioteca.`
      : "As plataformas encontradas em roms aparecerão à direita.";
    consoleEnterPlatform.disabled = !platform;
  } else {
    gameCarouselHost.hidden = !state.gamePage?.entries.length;
    renderGameCarousel();
    void loadGameCarouselAssets();
    if (state.selectedGameIndex !== null) void loadGameDetails(state.selectedGameIndex);
    const selectedTitle = currentGameDetails
      ? currentGameDetails.name || fileName(currentGameDetails.path)
      : "Escolha um jogo";
    element("console-game-title-main").textContent = selectedTitle;
    element("console-game-genre").textContent = currentGameDetails?.genre
      || selectedPlatform()?.id.toUpperCase()
      || "BIBLIOTECA DE JOGOS";
    element("console-game-description").textContent = currentGameDetails?.description
      || [currentGameDetails?.developer, currentGameDetails?.releaseDate].filter(Boolean).join(" · ")
      || "Use as setas ou o direcional para percorrer os jogos. Pressione A para executar o jogo.";
    consoleEnterPlatform.disabled = true;
    consoleLaunchToggle.hidden = false;
    consoleGamesToggle.hidden = false;

    syncConsoleGamesPlaceholder();
  }
}

function openSelectedPlatform(): void {
  if (gameSession.blocked) return;
  const platform = selectedPlatform();
  if (!platform) {
    showToast("Nenhuma plataforma está selecionada.", true);
    return;
  }
  if (activatedPlatformKey !== platform.stableKey || (!state.gamePage && !state.gamesBusy && state.gamelistPath)) {
    activatePlatform(platform);
  }
  setConsoleScreen("games");
  closeConsoleOverlays();
  scheduleLaunchPreload();
  focusSelected();
}

function returnToPlatformSelection(): void {
  if (gameSession.blocked) return;
  pendingLaunchRequest = null;
  closeConsoleOverlays();
  setConsoleScreen("platforms");
  focusSelected();
}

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

function setPlatformSelection(platform: PlatformSummary): boolean {
  if (gameSession.blocked) return false;
  if (state.selectedPlatformKey === platform.stableKey) return false;

  cancelLaunchPreload();
  state.selectedPlatformKey = platform.stableKey;
  launchEmulatorSelect.replaceChildren();
  launchCoreSelect.replaceChildren();
  currentGameDetails = null;
  consoleGamesDrawer.hidden = true;
  consoleGamesToggle.setAttribute("aria-expanded", "false");
  closeOptions();
  launchPanel.hidden = true;
  consoleLaunchToggle.setAttribute("aria-expanded", "false");
  consoleLaunchToggle.disabled = true;
  state.gamesRequestId += 1;
  pendingLaunchRequest = null;
  pendingPageTurn = false;
  state.detailsRequestId += 1;
  state.gamesBusy = false;
  state.gamelistPath = state.gamelistsByPlatform[platform.stableKey] ?? null;
  state.gamePage = null;
  state.selectedGameIndex = null;
  consoleGameMarquee.hidden = true;
  consoleGameMarquee.removeAttribute("src");
  delete consoleGameMarquee.dataset.requestedGameMarquee;
  gameCarouselAssets.clear();
  gameCarouselAssetTypes.clear();
  gameCarouselAssetsLoaded.clear();
  setConsoleScreen("platforms");
  gameSearchInput.value = "";
  initialLetter = ""; listSort = "source"; state.gameFilter = "all";

  renderPlatformList();
  renderSelectedPlatform(platform);
  updateConsoleThemeFrame(platform, "platforms");
  consoleEnterPlatform.disabled = false;
  element("console-game-count").textContent = String(selectedPlatform()?.romFileCount ?? 0).padStart(2, "0");
  element("console-game-title").textContent = "Pronto para abrir";
  element("console-game-title-main").textContent = platform.name || platform.id;
  element("console-game-description").textContent = state.gamelistPath
    ? "Plataforma disponível. Pressione A ou Enter para entrar no carrossel de jogos."
    : "Plataforma detectada, mas não há gamelist.xml nem arquivos de ROM com extensões cadastradas nesta pasta.";
  clearConsolePreview();
  renderGameLibraryState();
  return true;
}

function activatePlatform(platform: PlatformSummary): void {
  if (gameSession.blocked) return;
  if (activatedPlatformKey === platform.stableKey && (state.gamePage || state.gamesBusy || !state.gamelistPath)) {
    return;
  }
  activatedPlatformKey = platform.stableKey;
  void invoke("remember_platform_selection", { platformKey: platform.stableKey }).catch((error) => {
    showToast(`Não foi possível salvar a plataforma selecionada: ${String(error)}`, true);
  });
  void loadInputProfiles(platform);

  if (state.gamelistPath) {
    statusMessage(platform.gamelistGenerated
      ? `Lista de jogos gerada automaticamente a partir de ${platform.romDirectory}.`
      : "Gamelist encontrada na pasta da plataforma. Carregando carrossel de jogos...");
    void loadPlatformGames(state.gamelistPath, 1);
  } else {
    statusMessage(`Não encontrei uma gamelist.xml nem ROMs compatíveis em ${platform.romDirectory}. Confira as extensões cadastradas em es_systems.cfg.`);
  }
}

function previewPlatformSelection(platform: PlatformSummary): void {
  if (gameSession.blocked) return;
  setPlatformSelection(platform);
  platformCarousel.setSelected(platform.stableKey);
  systemCarousel.setSelected(platform.stableKey);
  activatePlatform(platform);
}

function movePlatformCarousel(offset: number): void {
  if (optionsPage !== null) return;
  const platforms = state.catalog?.platforms ?? [];
  if (platforms.length <= 1) return;
  const current = platforms.findIndex((platform) => platform.stableKey === state.selectedPlatformKey);
  const nextIndex = (Math.max(0, current) + offset + platforms.length) % platforms.length;
  const target = platforms[nextIndex];
  if (target) {
    previewPlatformSelection(target);
    systemCarouselHost.querySelector<HTMLButtonElement>(".carousel-card.is-selected")?.focus();
  }
}

function selectPlatform(platform: PlatformSummary): void {
  if (gameSession.blocked) return;
  setPlatformSelection(platform);
  platformCarousel.setSelected(platform.stableKey);
  systemCarousel.setSelected(platform.stableKey);
  activatePlatform(platform);
}

const PLATFORM_BEZEL_ALIASES: Record<string, string> = {
  sonyvplaystation1: "psx",
  sonyplaystation1: "psx",
  playstation1: "psx",
  sonyplaystation2: "ps2",
  playstation2: "ps2",
  supernintendoentertainmentsystem: "snes",
  supernintendo: "snes",
  nintendosupernes: "snes",
  gameboyadvance: "gba",
  gameboycolor: "gbc",
  gameboy: "gb",
  nintendo64: "n64",
  segagenesis: "megadrive",
  genesis: "megadrive",
  playstationportable: "psp",
  arcade: "fba",
  mame: "fba"
};

const AVAILABLE_PLATFORM_BEZELS = new Set([
  "3do", "3ds", "amiga", "amigacd32", "amstradcpc", "apple2", "atari2600", "atari5200",
  "atari7800", "atari800", "atarist", "atomiswave", "c64", "colecovision", "dos", "dreamcast",
  "fba", "fba_libretro", "fds", "gamecube", "gamegear", "gb", "gba", "gbc", "gx4000",
  "intellivision", "jaguar", "lightgun", "lynx", "mastersystem", "megadrive", "msx", "n64",
  "naomi", "nds", "neogeo", "neogeocd", "nes", "ngp", "ngpc", "pc98", "pcengine",
  "pcenginecd", "pcfx", "pokemini", "prboom", "ps2", "psp", "psx", "satellaview", "saturn",
  "scummvm", "sega32x", "segacd", "sg1000", "snes", "sufami", "supergrafx", "thomson",
  "vectrex", "videopac", "virtualboy", "wii", "wswan", "wswanc", "x68000", "zx81", "zxspectrum"
]);

let platformBezelRequestId = 0;

function normalizedAssetId(value: string): string {
  return value.normalize("NFD").replace(/[\u0300-\u036f]/g, "").toLowerCase().replace(/[^a-z0-9]/g, "");
}

function platformDisplayLabel(platform: PlatformSummary): string {
  const candidates = [normalizedAssetId(platform.id), normalizedAssetId(platform.name || "")];
  const assetId = candidates
    .map((candidate) => PLATFORM_BEZEL_ALIASES[candidate] || candidate)
    .find((candidate) => AVAILABLE_PLATFORM_BEZELS.has(candidate));
  const labels: Record<string, string> = {
    ps2: "PS2", psx: "PS1", psp: "PSP", snes: "SUPER NINTENDO", nes: "NINTENDO",
    n64: "NINTENDO 64", atari2600: "ATARI 2600", atari5200: "ATARI 5200",
    atari7800: "ATARI 7800", megadrive: "MEGA DRIVE", dreamcast: "DREAMCAST",
    saturn: "SEGA SATURN", neogeo: "NEOGEO", gba: "GAME BOY ADVANCE", gbc: "GAME BOY COLOR",
    gb: "GAME BOY", gamecube: "GAMECUBE", wii: "WII", nds: "NINTENDO DS"
  };
  return (assetId && labels[assetId]) || platform.name || platform.id;
}

function updatePlatformBezel(platform: PlatformSummary | null): void {
  consoleBezel.hidden = true;
  consoleBezel.removeAttribute("src");
  consoleScreenFrame.classList.remove("has-bezel");
  if (!platform) return;

  const requestId = ++platformBezelRequestId;
  const candidates = [normalizedAssetId(platform.id), normalizedAssetId(platform.name || "")];
  const assetId = candidates
    .map((candidate) => PLATFORM_BEZEL_ALIASES[candidate] || candidate)
    .find((candidate) => AVAILABLE_PLATFORM_BEZELS.has(candidate));
  if (!assetId) return;

  consoleBezel.onload = () => {
    if (requestId !== platformBezelRequestId) return;
    consoleBezel.hidden = false;
    consoleScreenFrame.classList.add("has-bezel");
  };
  consoleBezel.onerror = () => {
    if (requestId !== platformBezelRequestId) return;
    consoleBezel.hidden = true;
    consoleScreenFrame.classList.remove("has-bezel");
  };
  consoleBezel.src = new URL(`./assets/gameparts/systems/${assetId}.png`, window.location.href).href;
}

function renderSelectedPlatform(platform: PlatformSummary | null): void {
  updatePlatformBezel(platform);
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
    element("console-platform-name").textContent = "UGEE";
    element("console-platform-mark").textContent = "UG";
    element("console-platform-maker").textContent = "Biblioteca de jogos";
    element("selected-emulator-count").textContent = "—";
    element("selected-extension-count").textContent = "—";
    consoleEnterPlatform.disabled = true;
    return;
  }

  title.textContent = platform.name || platform.id;
  element("console-platform-name").textContent = platformDisplayLabel(platform);
  element("console-platform-mark").textContent = platformDisplayLabel(platform).slice(0, 4).toUpperCase();
  element("console-platform-maker").textContent = [platform.manufacturer, platform.hardware]
    .filter(Boolean).join(" · ") || platform.id;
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
  consoleEnterPlatform.disabled = false;
}

function appendChip(parent: HTMLElement, text: string): void {
  const chip = document.createElement("span");
  chip.className = "meta-chip";
  chip.textContent = text;
  parent.append(chip);
}

function renderPlatformList(): void {
  const catalog = state.catalog;
  if (!catalog || catalog.platforms.length === 0) {
    const romsPath = catalog?.romsDirectory ?? state.romsDirectory ?? "D:\\Github\\UGEE\\roms";
    const emptyMessage = catalog?.platformCount
      ? `${catalog.platformCount} sistema(s) configurado(s); aguardando vínculo com as pastas em roms.`
      : catalog?.romsDirectoryExists
        ? "Os logos visíveis fazem parte da arte do tema; a seleção funcional é vinculada às pastas em roms."
        : `Seleção de plataformas · pasta roms a verificar em ${romsPath}`;
    platformCarousel.setEmptyMessage(emptyMessage);
    systemCarousel.setEmptyMessage(emptyMessage);
    platformCarousel.setItems([], null);
    systemCarousel.setItems([], null);
    return;
  }

  const orderedPlatforms = [...catalog.platforms].sort((left, right) =>
    left.name.localeCompare(right.name, "pt-BR", { sensitivity: "base" }) ||
    left.id.localeCompare(right.id, "pt-BR", { sensitivity: "base" })
  );
  const items = platformWheelItems(orderedPlatforms);
  platformCarousel.setEmptyMessage("Seleção de plataformas");
  systemCarousel.setEmptyMessage("Seleção de plataformas");
  platformCarousel.setConfig(themeProfile.systemCarousel);
  platformCarousel.setItems(items, state.selectedPlatformKey);
  systemCarousel.setConfig(themeProfile.systemCarousel);
  systemCarousel.setItems(items, state.selectedPlatformKey);
}

function renderCatalog(catalog: CatalogSummary): void {
  const orderedPlatforms = [...catalog.platforms].sort((left, right) =>
    left.name.localeCompare(right.name, "pt-BR", { sensitivity: "base" }) ||
    left.id.localeCompare(right.id, "pt-BR", { sensitivity: "base" })
  );
  state.catalog = { ...catalog, platforms: orderedPlatforms };
  catalog = state.catalog;
  state.romsDirectory = catalog.romsDirectory;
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
  activatedPlatformKey = state.selectedPlatformKey;
  state.gamePage = null;
  state.selectedGameIndex = null;
  state.gamesRequestId += 1;
  pendingLaunchRequest = null;
  pendingPageTurn = false;
  state.detailsRequestId += 1;
  state.gamesBusy = false;
  gameSearchInput.value = "";

  element("platform-total").textContent = String(catalog.platformCount).padStart(2, "0");
  element("rail-summary-text").textContent = catalog.platformCount > 0
    ? `${catalog.platformCount} plataforma(s) encontrada(s) em ${catalog.romsDirectory ?? "roms"}`
    : `Sistemas ilustrados pelo tema · diretórios ativos vinculados a ${catalog.romsDirectory ?? "roms"}`;

  // IDs repetidos podem representar variantes legítimas com diretórios ROM distintos.
  // O parser mantém essas entradas e a interface não as apresenta como falha.
  element("catalog-state").textContent = "CATÁLOGO CARREGADO";
  element("catalog-state").classList.remove("warning");

  renderPlatformList();
  renderSelectedPlatform(selectedPlatform());
  updateConsoleThemeFrame(selectedPlatform(), "platforms");
  setConsoleScreen("platforms");
  renderGameLibraryState();
  const currentPlatform = selectedPlatform();
  if (currentPlatform) void loadInputProfiles(currentPlatform);

  if (state.gamelistPath) {
    const selected = selectedPlatform();
    statusMessage(selected?.gamelistGenerated
      ? `Nenhuma gamelist.xml encontrada. ${selected.romDirectory} foi examinada e a lista de jogos foi montada a partir das ROMs.`
      : "Gamelist encontrada na pasta da plataforma. Carregando biblioteca...");
    void loadPlatformGames(state.gamelistPath, 1);
  } else if (catalog.platforms.length === 0) {
    statusMessage(
      catalog.romsDirectoryExists
        ? `Nenhuma pasta de plataforma reconhecida em ${catalog.romsDirectory}. Os diretórios de tema em desktop\\public\\themes\\gameparts são apenas artes e não são usados para procurar ROMs.`
        : `A pasta de ROMs não foi encontrada. O UGEE verificou: ${catalog.romsDirectory ?? "caminho não identificado"}. Esperado: D:\\Github\\UGEE\\roms\\<sistema>.`
    );
  } else {
    const platformsWithoutGames = catalog.platforms.filter((platform) => !platform.gamelistPath).length;
    statusMessage(platformsWithoutGames === 0
      ? "Biblioteca carregada. Gamelists existentes e listas geradas a partir das ROMs estão disponíveis."
      : `${catalog.platformCount} plataforma(s) ativada(s). ${platformsWithoutGames} não possui gamelist.xml nem ROMs com extensões reconhecidas.`);
  }
}

async function loadCatalog(): Promise<void> {
  if (!state.systemsPath || !state.settingsPath || state.busy) return;

  state.busy = true;
  updateLoadButton();
  updateSplashProgress(70, "Lendo o catálogo de plataformas...");
  setFeedback("O núcleo Rust está lendo e validando os arquivos selecionados.");

  try {
    const catalog = await invoke<CatalogSummary>("load_platform_catalog", {
      systemsPath: state.systemsPath,
      settingsPath: state.settingsPath
    });

    renderCatalog(catalog);
    updateSplashProgress(86, "Plataformas encontradas. Abrindo a biblioteca...");
    setFeedback(
      `Catálogo carregado: ${catalog.platformCount} plataforma(s) ativada(s) pelas pastas encontradas em roms, com ${catalog.distinctEmulators} emuladores disponíveis.`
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

  if (!state.catalog) {
    title.textContent = "Aguardando plataformas";
    status.textContent = "AGUARDANDO CATÁLOGO";
    gamelistPathLabel.textContent = "O UGEE detectará as pastas de plataforma em roms automaticamente.";
    renderEmptyGameList("As plataformas serão ativadas automaticamente quando suas pastas forem encontradas em roms.");
    clearGameDetails("Selecione uma plataforma para começar.");
  } else if (!platform) {
    title.textContent = "Seleção de plataformas";
    status.textContent = "AGUARDANDO SISTEMAS ATIVOS";
    gamelistPathLabel.textContent = state.romsDirectory
      ? `Os sistemas selecionáveis são vinculados aos diretórios existentes em ${displayPath(state.romsDirectory)}`
      : "O diretório roms será verificado na instalação.";
    renderEmptyGameList("A tela apresenta a arte do tema; a navegação funcional é preenchida pelos sistemas vinculados às pastas reais em roms.");
    clearGameDetails("Aguardando a seleção de um sistema ativo.");
  } else {
    title.textContent = `${platform.name || platform.id} · ${platform.id}`;
    if (state.gamelistPath) {
      gamelistPathLabel.textContent = displayPath(state.gamelistPath);
      status.textContent = state.gamesBusy ? "CARREGANDO" : "GAMELIST VINCULADA";
    } else {
      gamelistPathLabel.textContent =
        `Pasta encontrada: ${displayPath(platform.romDirectory)} · gamelist.xml ainda não localizada`;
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

async function loadPlatformGames(gamelistPath: string, page: number, selectLastEntry = false, preservePage = false, selectOffset?: number): Promise<void> {
  if (gameSession.blocked) return;
  const platform = selectedPlatform();
  if (!platform || !state.systemsPath || !state.settingsPath) return;

  const requestId = ++state.gamesRequestId;
  pendingLaunchRequest = null;
  const previous = preservePage && state.gamelistPath === gamelistPath ? state.gamePage : null;
  const previousIndex = previous ? state.selectedGameIndex : null;
  pendingPageTurn = Boolean(previous);
  state.gamesBusy = true;
  state.detailsRequestId += 1;
  if (!previous) {
    state.gamePage = null;
    state.selectedGameIndex = null;
    consoleGameMarquee.hidden = true;
    consoleGameMarquee.removeAttribute("src");
    delete consoleGameMarquee.dataset.requestedGameMarquee;
    renderGameLibraryState();
  }
  state.gamelistPath = gamelistPath;
  state.gamelistsByPlatform[platform.stableKey] = gamelistPath;
  gameCarouselHost.setAttribute("aria-busy", "true");
  syncConsoleGamesPlaceholder();
  updatePlayButton();
  updateLibraryControls();
  statusMessage("Carregando a lista de jogos…");

  try {
    const result = await invoke<GameLibraryPage>("load_platform_games", {
      systemsPath: state.systemsPath,
      settingsPath: state.settingsPath,
      platformKey: platform.stableKey,
      gamelistPath,
      romDirectory: platform.romDirectory,
      searchText: gameSearchInput.value.trim() || null,
      favoritesOnly: state.gameFilter === "favorites",
      recentOnly: state.gameFilter === "recent",
      sortMode: listSort,
      initialLetter: initialLetter || null,
      page
    });

    if (requestId !== state.gamesRequestId || platform.stableKey !== state.selectedPlatformKey) return;
    state.gamePage = result;
    state.gamelistPath = result.gamelistPath;
    state.gamelistsByPlatform[platform.stableKey] = result.gamelistPath;
    const initialEntry = selectOffset !== undefined ? result.entries[selectOffset] ?? result.entries[0] : selectLastEntry ? result.entries[result.entries.length - 1] : result.entries[0];
    state.selectedGameIndex = initialEntry?.originalIndex ?? null;
    restoreVisualProfileSelection();
    state.gamesBusy = false;
    scheduleLaunchPreload();
    pendingPageTurn = false;
    gameCarouselHost.setAttribute("aria-busy", "false");
    statusMessage(String(result.totalEntries) + " resultado(s) · " + String(result.catalogGameCount) + " jogo(s) no catálogo.");
    renderGamePage();
    renderGameLibraryState();

    const launchQueued = pendingLaunchRequest === requestId && consoleScreenMode === "games" &&
      workspace.dataset.view === "library" && consoleMenuDrawer.hidden && consoleGamesDrawer.hidden && !consoleLaunchExpanded;
    pendingLaunchRequest = null;
    if (state.selectedGameIndex !== null) {
      if (consoleScreenMode === "games" && consoleMenuDrawer.hidden && consoleGamesDrawer.hidden && !consoleLaunchExpanded) focusSelected();
      if (launchQueued) {
        void startSelectedGame();
      } else {
        const videos = result.previewVideoIndices ?? [];
        const preview = consoleScreenMode === "platforms" && videos.length
          ? videos[Math.floor(Math.random() * videos.length)] : state.selectedGameIndex;
        void loadGameDetails(preview);
      }
    } else {
      clearGameDetails("Nenhum jogo corresponde à pesquisa atual.");
    }
  } catch (error) {
    if (requestId !== state.gamesRequestId) return;
    pendingLaunchRequest = null;
    state.gamePage = previous;
    state.selectedGameIndex = previousIndex;
    state.gamesBusy = false;
    pendingPageTurn = false;
    gameCarouselHost.setAttribute("aria-busy", "false");
    statusMessage("Não foi possível carregar a lista.");
    renderGamePage();
    if (previous && previousIndex !== null) void loadGameDetails(previousIndex);
    else renderGameLibraryState("Não foi possível ler esta gamelist. Confira o XML e a plataforma selecionada.");
    showToast("Falha ao importar a gamelist: " + String(error), true);
  } finally {
    if (requestId === state.gamesRequestId) {
      state.gamesBusy = false;
      pendingPageTurn = false;
      gameCarouselHost.setAttribute("aria-busy", "false");
      syncConsoleGamesPlaceholder();
      updatePlayButton();
      updateLibraryControls();
    }
  }
}

function statusMessage(message: string): void {
  element<HTMLParagraphElement>("game-library-feedback").textContent = message;
}

function gameCarouselRailConfig(): CarouselConfig {
  // Reutiliza o carrossel completo do XML. O pos -0.39 do GameParts
  // coloca naturalmente a roda de marquees no lado esquerdo do canvas 16:9.
  // O host permanece do tamanho da tela para respeitar pos, logoSize e pivô.
  return { ...themeProfile.gameCarousel };
}

function updateSelectedGameMarquee(): void {
  const selectedIndex = state.selectedGameIndex;
  const selectedEntry = state.gamePage?.entries.find((entry) => entry.originalIndex === selectedIndex);
  const imageUrl = selectedIndex === null ? null : gameCarouselAssets.get(selectedIndex) ?? null;
  const mediaType = selectedIndex === null ? null : gameCarouselAssetTypes.get(selectedIndex) ?? null;
  const isActualMarquee = mediaType === "marquee";

  if (consoleScreenMode !== "games" || !selectedEntry || !imageUrl || !isActualMarquee) {
    consoleGameMarquee.hidden = true;
    consoleGameMarquee.removeAttribute("src");
    delete consoleGameMarquee.dataset.requestedGameMarquee;
    consoleGameMarquee.alt = "";
    return;
  }

  applyThemePlacement(consoleGameMarquee, themeProfile.gameMarqueePlacement);
  const requestedKey = `${state.selectedPlatformKey ?? "platform"}:${selectedIndex}:${imageUrl.slice(0, 64)}`;
  if (consoleGameMarquee.dataset.requestedGameMarquee !== requestedKey) {
    consoleGameMarquee.dataset.requestedGameMarquee = requestedKey;
    consoleGameMarquee.onload = () => { consoleGameMarquee.hidden = false; };
    consoleGameMarquee.onerror = () => {
      consoleGameMarquee.hidden = true;
      consoleGameMarquee.removeAttribute("src");
    };
    consoleGameMarquee.alt = `${selectedEntry.name || fileName(selectedEntry.path)} — logotipo do jogo`;
    consoleGameMarquee.src = imageUrl;
  }
  consoleGameMarquee.hidden = !(consoleGameMarquee.complete && consoleGameMarquee.naturalWidth > 0);
}

function renderGameCarousel(): void {
  const page = state.gamePage;
  if (!page || page.entries.length === 0) {
    gameCarousel.setItems([], null);
    gameCarouselHost.hidden = true;
    updateSelectedGameMarquee();
    return;
  }
  const items: GameCarouselItem[] = page.entries.map((entry) => ({
    id: String(entry.originalIndex),
    title: entry.name || fileName(entry.path),
    subtitle: entry.genre || (entry.kind === "folder" ? "PASTA" : fileName(entry.path)),
    imageUrl: gameCarouselAssets.get(entry.originalIndex) ?? null,
    fallback: (entry.name || fileName(entry.path)).slice(0, 18),
    entry
  }));
  gameCarousel.setConfig(gameCarouselRailConfig());
  gameCarousel.setItems(items, state.selectedGameIndex === null ? null : String(state.selectedGameIndex));
  gameCarouselHost.hidden = consoleScreenMode !== "games";
  updateSelectedGameMarquee();
}

async function loadGameCarouselAssets(): Promise<void> {
  const platform = selectedPlatform();
  const page = state.gamePage;
  if (!platform || !page || !state.systemsPath || !state.settingsPath || !state.gamelistPath) return;
  const requestId = ++gameCarouselAssetRequestId;
  const visible = gameCarousel.getVisibleItems();
  const indices = visible
    .map((item) => item.entry.originalIndex)
    .filter((index) => !gameCarouselAssetsLoaded.has(index));
  if (indices.length === 0) return;
  try {
    const result = await invoke<GameCarouselAsset[]>("load_game_carousel_assets", {
      systemsPath: state.systemsPath,
      settingsPath: state.settingsPath,
      platformKey: platform.stableKey,
      gamelistPath: state.gamelistPath,
      entryIndices: indices,
      imageSource: themeProfile.gameCarousel.imageSource
    });
    if (requestId !== gameCarouselAssetRequestId || state.selectedPlatformKey !== platform.stableKey || state.gamePage !== page) return;
    result.forEach((asset) => {
      gameCarouselAssetsLoaded.add(asset.originalIndex);
      if (asset.imageDataUrl) gameCarouselAssets.set(asset.originalIndex, asset.imageDataUrl);
      else gameCarouselAssets.delete(asset.originalIndex);
      if (asset.mediaType) gameCarouselAssetTypes.set(asset.originalIndex, asset.mediaType);
      else gameCarouselAssetTypes.delete(asset.originalIndex);
    });
    renderGameCarousel();
    updateSelectedGameMarquee();
  } catch {
    // O carrossel continua navegável com títulos quando o jogo não possui marquee compatível.
  }
}

function renderGamePage(): void {
  updatePlayButton();
  const page = state.gamePage;
  syncConsoleGamesPlaceholder();
  gameList.replaceChildren();

  if (!page) {
    element("console-game-count").textContent = String(selectedPlatform()?.romFileCount ?? 0).padStart(2, "0");
    consoleEnterPlatform.disabled = !selectedPlatform();
    renderEmptyGameList("Selecione uma plataforma e abra a gamelist.xml correspondente.");
    renderGameCarousel();
    updateLibraryControls();
    return;
  }

  element<HTMLSpanElement>("game-count").textContent =
    String(page.totalEntries).padStart(2, "0");
  element("console-game-count").textContent = String(page.totalEntries).padStart(2, "0");
  consoleEnterPlatform.disabled = !selectedPlatform();
  element<HTMLSpanElement>("game-page-label").textContent =
    page.totalPages > 0 ? `PÁGINA ${page.page} / ${page.totalPages}` : "PÁGINA —";

  if (page.entries.length === 0) {
    renderEmptyGameList("Nenhum jogo encontrado com o filtro informado.");
    renderGameCarousel();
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
    button.addEventListener("click", () => selectGameEntry(entry.originalIndex));
    gameList.append(button);
  });

  renderGameCarousel();
  updateLibraryControls();
  if (consoleScreenMode === "games") void loadGameCarouselAssets();
}

function selectGameEntry(entryIndex: number, keepDrawer = false): void {
  if (gameSession.blocked || state.gamesBusy || optionsPage !== null) return;
  const entry = state.gamePage?.entries.find(candidate => candidate.originalIndex === entryIndex);
  if (!entry) return;
  state.selectedGameIndex = entry.originalIndex;
  restoreVisualProfileSelection();
  scheduleLaunchPreload();
  if (!keepDrawer) setGameListOpen(false);
  renderGamePage();
  if (keepDrawer) {
    const row = gameList.querySelector<HTMLButtonElement>(".game-row.selected");
    row?.focus({ preventScroll: true });
    row?.scrollIntoView?.({ block: "nearest" });
  } else {
    focusSelected();
  }
  void loadGameDetails(entry.originalIndex);
}

function moveSelectedGame(offset: number): void {
  if (gameSession.blocked || state.gamesBusy || optionsPage !== null) return;
  const page = state.gamePage;
  if (!page) return;
  const step = pageStep(page.entries.map(entry => entry.originalIndex), state.selectedGameIndex, page.page, page.totalPages, offset);
  if (step.kind === "page" && state.gamelistPath) {
    void loadPlatformGames(state.gamelistPath, step.page, step.last, true);
  } else if (step.kind === "select") {
    selectGameEntry(step.index, !consoleGamesDrawer.hidden);
  }
}

async function loadGameDetails(entryIndex: number): Promise<void> {
  if (gameSession.blocked) return;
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

    if (requestId !== state.detailsRequestId || gameSession.blocked) return;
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
  preparedCommandPanel.hidden = true;
  preparedCommand.textContent = "";
  startGameButton.hidden = true;
  startGameButton.disabled = true;
  prepareExecutionButton.disabled = false;
}

function selectedEmulator(): EmulatorOption | null {
  const platform = selectedPlatform();
  if (!platform) return null;
  return platform.emulators.find((item) => item.id === launchEmulatorSelect.value) ?? platform.emulators.find((item) => /retroarch|libretro/i.test(item.id)) ?? platform.emulators[0] ?? null;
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
    launchCoreSelect.value = emulator.cores[0];
  } else {
    launchCoreSelect.disabled = true;
  }

  clearLaunchPlan();
  updatePrepareLaunchButton();
}

function renderLaunchControls(kind: "game" | "folder"): void {
  const platform = selectedPlatform();
  const previousEmulator = selectedEmulator()?.id;
  const previousCore = launchCoreSelect.value;
  state.selectedGameKind = kind;
  launchPanel.hidden = true;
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

  if (previousEmulator) launchEmulatorSelect.value = previousEmulator;
  refreshLaunchCoreOptions();
  if (selectedEmulator()?.cores.includes(previousCore)) launchCoreSelect.value = previousCore;
  updatePrepareLaunchButton();
  scheduleLaunchPreload();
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

  const coreId = emulator.cores.length > 0 ? launchCoreSelect.value || emulator.cores[0] || null : null;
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

function clearConsolePreview(): void {
  stopPreview();
  currentGameDetails = null;
  const activePlatform = consoleScreenMode === "platforms" ? selectedPlatform() : null;
  if (activePlatform) {
    const systemBackground = systemThemeAsset(resolveSystemThemeId(activePlatform), "background.png");
    consoleBackdrop.src = systemBackground;
    consoleBackdrop.hidden = false;
    consoleBackdrop.classList.add("is-system-background");
  } else {
    consoleBackdrop.removeAttribute("src");
    consoleBackdrop.hidden = true;
    consoleBackdrop.classList.remove("is-system-background");
  }
  consoleArt.removeAttribute("src");
  consoleArt.hidden = true;
  consoleArtPlaceholder.hidden = false;
  consolePreviewImage.removeAttribute("src");
  consolePreviewImage.hidden = true;
  consolePreviewPlaceholder.hidden = false;
  updatePlayButton();
}

function showGameDetailsLoading(): void {
  state.selectedGameKind = selectedPlayableEntry() ? "game" : null;
  clearConsolePreview();
  const entry = selectedPlayableEntry();
  if (entry && consoleScreenMode === "games") element("console-game-title-main").textContent = entry.name || fileName(entry.path);
  updatePlayButton();
  clearLaunchPlan();
  updatePrepareLaunchButton();
  const content = element<HTMLDivElement>("game-details-content");
  const empty = element<HTMLDivElement>("game-details-empty");
  content.hidden = true;
  empty.hidden = false;
  empty.querySelector("strong")!.textContent = "Carregando detalhes";
  empty.querySelector("span")!.textContent = "O núcleo Rust está resolvendo os metadados e as referências de mídia.";
}

function clearGameDetails(message: string): void {
  state.selectedGameKind = selectedPlayableEntry() ? "game" : null;
  currentGameDetails = null;
  clearConsolePreview();
  element("console-game-title").textContent = "Nenhum jogo selecionado";
  element("console-game-title-main").textContent = consoleScreenMode === "platforms"
    ? selectedPlatform()?.name || "Escolha uma plataforma"
    : selectedPlayableEntry()?.name || (selectedPlayableEntry() ? fileName(selectedPlayableEntry()!.path) : "Escolha um jogo");
  element("console-game-description").textContent = consoleScreenMode === "platforms"
    ? `${state.gamePage?.totalEntries ?? 0} jogos disponíveis. ${message}`
    : message;
  element("console-game-genre").textContent = consoleScreenMode === "platforms"
    ? "SELEÇÃO DE SISTEMA"
    : "SEM PRÉVIA";
  clearLaunchPlan();
  if (selectedPlayableEntry() && consoleLaunchExpanded) renderLaunchControls("game");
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
  updatePlayButton();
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
  if (gameSession.blocked) return;
  currentGameDetails = details;
  element<HTMLDivElement>("game-details-empty").hidden = true;
  renderLaunchControls(details.kind);
  const content = element<HTMLDivElement>("game-details-content");
  content.hidden = false;

  const gameTitle = details.name || fileName(details.path);
  element<HTMLHeadingElement>("game-detail-title").textContent = gameTitle;
  element("console-game-title").textContent = gameTitle;
  element("console-game-title-main").textContent = consoleScreenMode === "platforms"
    ? selectedPlatform()?.name || "Escolha uma plataforma"
    : gameTitle;
  element("console-game-description").textContent = consoleScreenMode === "platforms"
    ? `${state.gamePage?.totalEntries ?? 0} jogos disponíveis. Pressione A ou Enter para abrir a biblioteca.`
    : details.description ||
    [details.genre, details.developer, details.releaseDate].filter(Boolean).join(" · ") ||
    "Prévia e informações do jogo selecionado.";
  element("console-game-genre").textContent = consoleScreenMode === "platforms"
    ? "SELEÇÃO DE SISTEMA"
    : details.genre || selectedPlatform()?.id.toUpperCase() || "JOGO";
  updatePlayButton();
  element<HTMLParagraphElement>("game-detail-path").textContent = details.path;
  element<HTMLParagraphElement>("game-description").textContent =
    details.description || "Esta entrada não possui descrição cadastrada.";

  const image = element<HTMLImageElement>("game-cover");
  const placeholder = element<HTMLDivElement>("game-cover-placeholder");
  const activePlatform = selectedPlatform();
  if (consoleScreenMode === "platforms" && activePlatform) {
    const themeId = resolveSystemThemeId(activePlatform);
    consoleBackdrop.classList.add("is-system-background");
    consoleBackdrop.dataset.themeId = themeId;
    setConsoleBackdrop(`platform:${themeId}`, platformWallpaperCandidates(themeId));
  } else {
    consoleBackdrop.classList.remove("is-system-background");
    const backgroundSource = themeProfile.fanartEnabled
      ? (details.fanartDataUrl || details.imageDataUrl)
      : details.imageDataUrl;
    if (backgroundSource) {
      consoleBackdrop.dataset.requestedTheme = `game:${activePlatform?.stableKey ?? "unknown"}:${details.originalIndex}`;
      consoleBackdrop.src = backgroundSource;
      consoleBackdrop.hidden = false;
    } else {
      consoleBackdrop.removeAttribute("src");
      consoleBackdrop.hidden = true;
    }
  }
  if (details.imageDataUrl) {
    image.src = details.imageDataUrl;
    image.alt = details.name || "Capa do jogo";
    image.hidden = false;
    placeholder.hidden = true;
  } else {
    image.removeAttribute("src");
    image.hidden = true;
    placeholder.hidden = false;
  }

  const sceneImage = details.screenshotDataUrl || details.imageDataUrl;
  if (sceneImage) {
    consoleArt.src = sceneImage;
    consoleArt.alt = `${gameTitle} — imagem de prévia`;
    consoleArt.hidden = false;
    consoleArtPlaceholder.hidden = true;
    consolePreviewImage.src = sceneImage;
    consolePreviewImage.alt = gameTitle;
    consolePreviewImage.hidden = false;
    consolePreviewPlaceholder.hidden = true;
  } else {
    consoleArt.removeAttribute("src");
    consoleArt.hidden = true;
    consoleArtPlaceholder.hidden = false;
    consolePreviewImage.removeAttribute("src");
    consolePreviewImage.hidden = true;
    consolePreviewPlaceholder.hidden = false;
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

  if (details.videoDataUrl && !gameSession.blocked) {
    // O preview deve tocar automaticamente com áudio moderado e sem UI nativa.
    // O Tauri/WebView2 recebe a política de autoplay no tauri.conf.json.
    gameVideo.controls = false;
    gameVideo.removeAttribute("controls");
    gameVideo.defaultMuted = false;
    gameVideo.muted = previewMuted;
    gameVideo.volume = previewVolume / 100;
    gameVideo.loop = true;
    gameVideo.playsInline = true;
    gameVideo.disablePictureInPicture = true;
    gameVideo.setAttribute("controlslist", "nodownload noplaybackrate noremoteplayback");
    gameVideo.setAttribute("disablepictureinpicture", "");
    gameVideo.tabIndex = -1;
    gameVideo.src = details.videoDataUrl;
    gameVideo.hidden = false;
    consolePreviewImage.hidden = true;
    consolePreviewPlaceholder.hidden = true;
    if (previewEnabled) void gameVideo.play().catch((error: unknown) => {
      // Não silencia o vídeo como fallback: mantém o volume solicitado e registra
      // a falha para diagnóstico caso o WebView não consiga iniciar a mídia.
      if (!gameSession.blocked && !gameVideo.hidden) console.warn("UGEE: não foi possível iniciar a prévia com áudio:", error);
    });
  } else {
    gameVideo.pause();
    gameVideo.removeAttribute("src");
    gameVideo.load();
    gameVideo.hidden = true;
    consolePreviewImage.hidden = !details.imageDataUrl;
    consolePreviewPlaceholder.hidden = Boolean(details.imageDataUrl);
  }
}


function selectedPlayableEntry(): GameLibraryEntry | undefined {
  return state.gamePage?.entries.find(entry => entry.originalIndex === state.selectedGameIndex && entry.kind === "game");
}

function updatePlayButton(): void {
  consoleLaunchToggle.disabled = gameSession.blocked || (state.gamesBusy ? !pendingPageTurn && !state.gamelistPath : !selectedPlayableEntry());
  consoleLaunchToggle.classList.toggle("loading", gameSession.starting || state.gamesBusy);
  consoleLaunchToggle.setAttribute("aria-busy", String(gameSession.starting || state.gamesBusy));
}

function stopPreview(): void {
  suspendPreview(gameVideo);
}

function currentLaunchArguments(): {
  systemsPath: string;
  settingsPath: string;
  platformKey: string;
  gamelistPath: string;
  entryIndex: number;
  emulatorId: string;
  coreId: string | null;
  visualProfile: string;
  runtimeBindings: Record<string, string>;
} | null {
  const platform = selectedPlatform();
  const emulator = selectedEmulator();
  if (
    !platform || !emulator || !state.systemsPath || !state.settingsPath ||
    !state.gamelistPath || state.selectedGameIndex === null || !selectedPlayableEntry()
  ) return null;
  const coreId = emulator.cores.length > 0 ? (emulator.cores.includes(launchCoreSelect.value) ? launchCoreSelect.value : emulator.cores[0]) || null : null;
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
    visualProfile: visualProfileSelect.value,
    runtimeBindings: {}
  };
}

// Debounced speculative request. A never waits for preload.
let primeTimer: number | undefined;
let primeActiveKey: string | null = null;
let primeActiveGeneration = -1;
let primePending: { key: string; args: NonNullable<ReturnType<typeof currentLaunchArguments>> } | null = null;
let lastPrimeKey: string | null = null;
let primeGeneration = 0;
function cancelLaunchPreload(): void {
  if (primeTimer !== undefined) window.clearTimeout(primeTimer);
  primeTimer = undefined;
  primePending = null;
  lastPrimeKey = null;
  primeGeneration++;
}
function scheduleLaunchPreload(): void {
  if (gameSession.blocked || state.gamesBusy || workspace.dataset.view !== "library") return;
  let args: ReturnType<typeof currentLaunchArguments>;
  try { args = currentLaunchArguments(); } catch { return; }
  if (!args) return;
  const key = JSON.stringify([args.systemsPath,args.settingsPath,args.platformKey,args.gamelistPath,args.entryIndex,args.emulatorId,args.coreId]);
  if (key === primePending?.key) return;
  if ((key === lastPrimeKey && primeActiveKey === null) || (key === primeActiveKey && primeActiveGeneration === primeGeneration)) {
    if (primeTimer !== undefined) window.clearTimeout(primeTimer);
    primeTimer = undefined; primePending = null; return;
  }
  primePending = { key, args };
  if (primeTimer !== undefined) window.clearTimeout(primeTimer);
  primeTimer = window.setTimeout(runLaunchPreload, 140);
}
async function runLaunchPreload(): Promise<void> {
  primeTimer = undefined;
  if (gameSession.blocked || primeActiveKey !== null || !primePending) return;
  const pending = primePending;
  primePending = null;
  const generation = primeGeneration;
  primeActiveKey = pending.key;
  primeActiveGeneration = generation;
  try {
    const result = await invoke<boolean>("prime_game_launch", pending.args);
    if (generation === primeGeneration) lastPrimeKey = result ? pending.key : null;
  } catch { lastPrimeKey = null; }
  finally {
    primeActiveKey = null;
    if (primePending && !gameSession.blocked) {
      if (primeTimer !== undefined) window.clearTimeout(primeTimer);
      primeTimer = window.setTimeout(runLaunchPreload, 140);
    }
  }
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
    preparedCommandPanel.hidden = true;
    startGameButton.hidden = true;
    showToast(`Não foi possível preparar a execução: ${String(error)}`, true);
  } finally {
    prepareExecutionButton.disabled = false;
    prepareExecutionButton.classList.remove("loading");
  }
}

function restoreAfterGame(): void {
  synchronizeGamepadEdges();
  startGameButton.disabled = !state.preparedLaunch;
  startGameButton.classList.remove("loading");
  updatePlayButton();
  scheduleLaunchPreload();
  if (sessionPreviewReload && state.selectedGameIndex !== null) {
    sessionPreviewReload = false;
    void loadGameDetails(state.selectedGameIndex);
  }
}

async function startSelectedGame(): Promise<void> {
  if (gameSession.blocked) return;
  if (state.gamesBusy) {
    if (consoleScreenMode === "games" && workspace.dataset.view === "library") {
      pendingLaunchRequest = state.gamesRequestId;
      showToast("Aguardando o carregamento do jogo…");
    }
    return;
  }
  let args: ReturnType<typeof currentLaunchArguments>;
  try { args = currentLaunchArguments(); }
  catch (error) { showToast(String(error), true); return; }
  if (!args) { showToast("Selecione um jogo e um emulador.", true); return; }
  if (!gameSession.begin()) return;
  cancelLaunchPreload();
  gamepadEdges.suspend();
  sessionPreviewReload = true;
  state.detailsRequestId += 1; // stale media responses cannot restart sound
  stopPreview();
  startGameButton.disabled = true;
  startGameButton.classList.add("loading");
  updatePlayButton();
  showToast("Iniciando jogo…");
  try {
    const result = await invoke<SessionStartResult>("start_game_session", args);
    if (gameSession.started(result.session.id)) restoreAfterGame();
    if (result.persistenceWarning) showToast(result.persistenceWarning, true);
    else toast.classList.remove("visible");
    void refreshSessions();
  } catch (error) {
    gameSession.failed();
    restoreAfterGame();
    showToast("Falha ao iniciar o jogo: " + String(error), true);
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
    subtitle.textContent = `${session.platformId} · ${session.emulatorId}${session.coreId ? ` / ${session.coreId}` : ""}`;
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
    const activeId = gameSession.activeId;
    if (activeId !== null && state.sessions.some(session => session.id === activeId && session.state.state !== "running")) {
      if (gameSession.finished(activeId)) restoreAfterGame();
    }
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

const VISUAL_PROFILE_STORAGE_KEY = "ugee.visualProfilesByGame";
type VisualProfileId = "original" | "aprimorado_hd" | "crt_classic" | "evolution";
let visualProfileSelections: Record<string, VisualProfileId> = {};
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
function saveVisualProfileSelection(): void {
  const key = currentVisualProfileKey();
  if (!key) return;
  visualProfileSelections[key] = visualProfileSelect.value as VisualProfileId;
  try { window.localStorage.setItem(VISUAL_PROFILE_STORAGE_KEY, JSON.stringify(visualProfileSelections)); } catch { /* seleção permanece nesta sessão */ }
}
function restoreVisualProfileSelection(): void {
  const key = currentVisualProfileKey();
  for (const option of visualProfileSelect.options) option.disabled = false;
  visualProfileSelect.value = key ? visualProfileSelections[key] || "original" : "original";
  updateVisualProfileHint();
}
function updateVisualProfileHint(): void {
  const profile = visualProfileSelect.value as VisualProfileId;
  visualProfileStatus.dataset.state = "idle";
  const hints: Record<VisualProfileId, string> = {
    original: "Original: imagem nativa, sem shader.",
    aprimorado_hd: "Aprimorado HD: escala nítida dos pixels em tempo real.",
    crt_classic: "CRT Clássico: simulação de linhas de varredura e máscara RGB.",
    evolution: "Bloco 9 AGE: melhora contornos e diagonais durante o jogo, usando a GPU ou, em cores compatíveis, a CPU automaticamente. Feche as opções com B e pressione A para executar. Não requer Python, download de modelo ou preparação de sprites."
  };
  visualProfileStatus.textContent = hints[profile];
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
      const savedProfileId = state.inputProfileSelectionsByPlatform[platform.stableKey];
      const selectedProfile = summary.profiles.find((profile) => profile.id === savedProfileId)
        ?? summary.profiles[0];
      inputProfileSelect.value = selectedProfile.id;
      state.selectedInputProfileId = selectedProfile.id;
      inputProfileHint.textContent = `${platform.name}: ${selectedProfile.displayName} ativo para esta plataforma. ${summary.sourceFile ? `Perfis lidos de ${summary.sourceFile}.` : "Perfil padrão carregado automaticamente."}`;
    }
  } catch (error) {
    inputProfileHint.textContent = `Não foi possível carregar os perfis de controle: ${String(error)}`;
  }
}

function activeInputProfile(): InputProfileOption | null {
  return state.inputProfiles.find((profile) => profile.id === state.selectedInputProfileId) ?? null;
}

function focusOverlay(container: HTMLElement, delta: number): void {
  const controls = [...container.querySelectorAll<HTMLElement>("button:not([hidden]):not(:disabled), select:not(:disabled), input:not(:disabled), textarea:not(:disabled)")]
    .filter(item => !item.closest("[hidden]"));
  if (!controls.length) return;
  const current = controls.indexOf(document.activeElement as HTMLElement);
  const next = current < 0 ? (delta > 0 ? 0 : controls.length - 1) : (current + delta + controls.length) % controls.length;
  controls[next].focus({ preventScroll: true });
}

function applyNavigationControl(control: string): void {
  if (gameSession.blocked) return;
  if (calibration) {
    if (control === "b") cancelCalibration();
    return;
  }
  if (workspace.dataset.view !== "library") {
    if (control === "b" || control === "y") {
      document.querySelector<HTMLButtonElement>('[data-nav="library"]')?.click();
      focusSelected();
    } else if (control === "a" && document.activeElement instanceof HTMLButtonElement) {
      document.activeElement.click();
    }
    return;
  }
  if (optionsPage !== null) { optionsControl(control); return; }
  if (control === "b") {
    pendingLaunchRequest = null;
    if (!consoleMenuDrawer.hidden) setMenuOpen(false);
    else if (consoleLaunchExpanded) setOptionsOpen(false);
    else if (!consoleGamesDrawer.hidden) setGameListOpen(false);
    else if (consoleScreenMode === "games") { returnToPlatformSelection(); return; }
    focusSelected();
    return;
  }
  if (control === "y") { openOptions("main"); return; }
  if (control === "x") {
    if(consoleScreenMode === "games") setOptionsOpen(true);
    else openOptions("hardware");
    return;
  }
  if (control === "start" && consoleScreenMode === "platforms") { openOptions("quick"); return; }
  if (control === "select" && consoleScreenMode === "platforms") { openOptions("hardware"); return; }
  if (isDirection(control)) {
    const delta = control === "up" || control === "left" ? -1 : 1;
    if (consoleScreenMode === "games") moveSelectedGame(delta);
    else movePlatformCarousel(delta);
    return;
  }
  if (control === "a") {
    if (consoleScreenMode === "platforms") openSelectedPlatform();
    else {
      if (!consoleGamesDrawer.hidden) setGameListOpen(false);
      void startSelectedGame();
    }
    return;
  }
  if (control === "select" && consoleScreenMode === "games" && !favoriteToggleButton.hidden) favoriteToggleButton.click();
  else if (control === "start" && consoleScreenMode === "games") void startSelectedGame();
}

function updateCalibrationStatus(): void {
  const status = element<HTMLParagraphElement>("controller-mapping-status");
  if (calibration) {
    status.textContent = "Solte os botões e pressione o botão físico para " + calibration.action.toUpperCase() + ". Esc cancela.";
    return;
  }
  const mapping = lastDeviceKey ? faceMappings[lastDeviceKey] : undefined;
  status.textContent = mapping && Object.keys(mapping).length
    ? FACE_CONTROLS.map(action => action.toUpperCase() + ": " + (mapping[action] === undefined ? "padrão" : "botão " + String(mapping[action]))).join(" · ")
    : "Mapeamento padrão ativo. Se A ou B não responder, use os botões abaixo para calibrar.";
}

function cancelCalibration(): void {
  calibration = null;
  gamepadEdges.suspend();
  updateCalibrationStatus();
}

function connectedGamepads(): Gamepad[] {
  return Array.from(navigator.getGamepads?.() ?? []).filter(
    (gamepad): gamepad is Gamepad => Boolean(gamepad?.connected)
  );
}

function currentGamepadControls(connected: Gamepad[]): Set<string> {
  const active = new Set<string>();
  const profile = activeInputProfile();
  for (const gamepad of connected) {
    for (const control of mappedControls(gamepad, profile, faceMappings[deviceKey(gamepad)] ?? {})) active.add(control);
  }
  return active;
}

function synchronizeGamepadEdges(): void {
  try {
    const connected = connectedGamepads();
    if (connected.length) gamepadEdges.synchronize(currentGamepadControls(connected));
    else gamepadEdges.suspend();
  } catch { gamepadEdges.suspend(); }
}

let gamepadReadFailed = false;
function pollGamepadNavigation(): void {
  try {
    const connected = connectedGamepads();
    gamepadReadFailed = false;
    if (connected.length && !lastDeviceKey) {
      lastDeviceKey = deviceKey(connected[0]);
      inputDeviceStatus.textContent = "CONTROLE CONECTADO · " + (connected[0].id || "Gamepad").slice(0, 32);
      updateCalibrationStatus();
    }
    if (calibration) {
      const pressed = connected.flatMap(gamepad => Array.from(gamepad.buttons).flatMap((button, index) =>
        buttonPressed(button) ? [{ gamepad, index }] : []));
      if (!pressed.length) calibration.armed = true;
      else if (calibration.armed && pressed.length === 1) {
        const { gamepad, index } = pressed[0];
        const key = deviceKey(gamepad);
        lastDeviceKey = key;
        faceMappings[key] = updateFaceMapping(faceMappings[key] ?? {}, calibration.action, index);
        persistFaceMappings();
        cancelCalibration();
      }
      gamepadEdges.read(new Set(), true);
      return;
    }
    const pressed = gamepadEdges.read(currentGamepadControls(connected), gameSession.blocked || document.hidden);
    // Cancel takes priority over confirm if two controls arrive in one frame.
    if (pressed.includes("b")) applyNavigationControl("b");
    else if (pressed.includes("a")) applyNavigationControl("a");
    else for (const control of pressed) applyNavigationControl(control);
  } catch (error) {
    if (!gamepadReadFailed) console.warn("UGEE: leitura do controle indisponível", error);
    gamepadReadFailed = true;
  } finally {
    window.requestAnimationFrame(pollGamepadNavigation);
  }
}

function configureKeyboardNavigation(): void {
  window.addEventListener("keydown", (event) => {
    if (event.isComposing || event.ctrlKey || event.metaKey || event.altKey) return;
    const control = keyboardControl(event.key);
    if (!control) return;
    const target = event.target;
    const editable = target instanceof HTMLInputElement || target instanceof HTMLTextAreaElement ||
      target instanceof HTMLSelectElement || (target instanceof HTMLElement && target.isContentEditable);
    // Keep text entry and native select behaviour, but Escape always cancels.
    if (editable && event.key !== "Escape" && !(optionsPage === "search" && event.key === "Enter")) return;
    if (workspace.dataset.view !== "library" && event.key === "Enter" && !calibration) return;
    if (workspace.dataset.view !== "library" && control !== "b" && control !== "y" && !calibration) return;
    event.preventDefault();
    event.stopPropagation();
    if (document.hidden || gameSession.blocked || (event.repeat && !isDirection(control))) return;
    applyNavigationControl(control);
  }, { capture: true });
}

function configureGamepadEvents(): void {
  window.addEventListener("gamepadconnected", (event) => {
    const gamepad = (event as GamepadEvent).gamepad;
    lastDeviceKey = deviceKey(gamepad);
    inputDeviceStatus.textContent = "CONTROLE CONECTADO · " + (gamepad.id || "Gamepad").slice(0, 32);
    updateCalibrationStatus();
  });
  window.addEventListener("gamepaddisconnected", () => {
    lastDeviceKey = null;
    inputDeviceStatus.textContent = "TECLADO DISPONÍVEL";
    gamepadEdges.suspend();
    updateCalibrationStatus();
  });
  document.querySelectorAll<HTMLButtonElement>("[data-map-face]").forEach(button => {
    button.addEventListener("click", () => {
      const action = button.dataset.mapFace as FaceControl;
      if (!FACE_CONTROLS.includes(action)) return;
      calibration = { action, armed: false };
      updateCalibrationStatus();
    });
  });
  element("reset-controller-mapping").addEventListener("click", () => {
    if (lastDeviceKey) delete faceMappings[lastDeviceKey];
    persistFaceMappings();
    cancelCalibration();
  });
  updateCalibrationStatus();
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
      if (gameSession.blocked) return;
      if (calibration) cancelCalibration();
      pendingLaunchRequest = null;
      cancelLaunchPreload();
      closeConsoleOverlays();
      const target = button.dataset.nav;
      if (!target || !["library", "platforms", "sessions", "settings"].includes(target)) return;

      workspace.dataset.view = target;
      element<HTMLElement>("app").classList.toggle("console-mode", target === "library");
      if (target === "library") setConsoleScreen("platforms");
      consoleMenuDrawer.hidden = true;
      consoleMenuToggle.setAttribute("aria-expanded", "false");
      document.querySelectorAll<HTMLButtonElement>("[data-nav]").forEach((item) => {
        item.classList.toggle("active", item === button);
      });

      if (target === "platforms") platformList.scrollTo({ top: 0, behavior: "smooth" });
      if (target === "settings" && state.catalog && selectedPlatform()) {
        // Atualiza o perfil correspondente à plataforma atual ao abrir Configurações.
        void loadInputProfiles(selectedPlatform()!);
      }
    });
  });
}

async function initialize(): Promise<void> {
  updateSplashProgress(8, "Carregando o motor de carrossel e os temas...");
  try {
    themeProfile = await loadGamePartsTheme();
    platformCarousel.setConfig(themeProfile.systemCarousel);
    systemCarousel.setConfig(themeProfile.systemCarousel);
    gameCarousel.setConfig(gameCarouselRailConfig());
  } catch (error) {
    showToast(`Tema GameParts indisponível; usando configuração padrão: ${String(error)}`, true);
  }
  updateSplashProgress(14, "Preparando a interface UGEE...");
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
  launchEmulatorSelect.addEventListener("change", () => { refreshLaunchCoreOptions(); scheduleLaunchPreload(); });
  launchCoreSelect.addEventListener("change", () => {
    clearLaunchPlan();
    updatePrepareLaunchButton();
    scheduleLaunchPreload();
  });
  prepareLaunchButton.addEventListener("click", () => void prepareLaunch());
  prepareExecutionButton.addEventListener("click", () => void prepareFinalExecution());
  startGameButton.addEventListener("click", () => void startSelectedGame());
  favoriteToggleButton.addEventListener("click", () => void toggleSelectedFavorite());
  inputProfileSelect.addEventListener("change", () => {
    state.selectedInputProfileId = inputProfileSelect.value || null;
    if (state.selectedPlatformKey && state.selectedInputProfileId) {
      state.inputProfileSelectionsByPlatform[state.selectedPlatformKey] = state.selectedInputProfileId;
      saveInputProfileSelections();
    }
    gamepadEdges.suspend();
  });

  visualProfileSelect.addEventListener("change", () => {
    saveVisualProfileSelection();
    clearLaunchPlan();
    updateVisualProfileHint();
  });

  element<HTMLElement>("workspace").dataset.view = "library";
  element<HTMLElement>("app").classList.add("console-mode");
  setConsoleScreen("platforms");

  const gameSourceFile = document.querySelector<HTMLElement>(".game-source-file");
  const gameSearchControls = document.querySelector<HTMLElement>(".game-search-controls");
  const gameFilterControls = document.querySelector<HTMLElement>(".game-filter-controls");
  const gameListPanel = document.querySelector<HTMLElement>(".game-list-panel");
  if (gameSourceFile) consoleGamesDrawer.append(gameSourceFile);
  if (gameSearchControls) consoleGamesDrawer.append(gameSearchControls);
  if (gameFilterControls) consoleGamesDrawer.append(gameFilterControls);
  if (gameListPanel) consoleGamesDrawer.append(gameListPanel);
  consoleVideoHost.append(gameVideo);
  consoleLaunchHost.append(launchPanel);

  element("ugee-options-close").addEventListener("click", backOptions);
  element("ugee-options-back").addEventListener("click", backOptions);
  element("ugee-options").addEventListener("click",event=>{if(event.target===element("ugee-options")){closeOptions();focusSelected();}});
  consoleMenuToggle.addEventListener("click", () => applyNavigationControl("y"));
  consoleGamesToggle.addEventListener("click", () => applyNavigationControl("x"));
  consoleLaunchToggle.addEventListener("click", () => {
    if (optionsPage !== null) return;
    applyNavigationControl("a");
  });
  consoleEnterPlatform.addEventListener("click", () => applyNavigationControl("a"));
  consoleBackPlatforms.addEventListener("click", () => applyNavigationControl("b"));
  element("console-search-toggle").addEventListener("click", () => openOptions("search"));

  try {
    await listen<number>("ugee-game-finished", ({ payload }) => {
      if (gameSession.finished(payload)) restoreAfterGame();
      void refreshSessions();
    });
  } catch (error) {
    console.warn("UGEE: evento de sessão indisponível; usando atualização periódica.", error);
  }
  try {
    await listen<boolean>("ugee-age-status", ({ payload }) => {
      const confirmed = payload === true;
      showToast(confirmed
        ? "Bloco 9 AGE: melhoramento gráfico carregado nesta partida."
        : "AGE não confirmado. Consulte os logs em teste/userdata/graphics-profiles. Se a tela ficar preta, F10 desativa o shader (modo GPU).",
        !confirmed);
    });
  } catch (error) {
    console.warn("UGEE: confirmação AGE indisponível", error);
  }
  window.addEventListener("focus", () => void refreshSessions());
  configureGameFilters();
  configureKeyboardNavigation();
  configureGamepadEvents();
  configureNavigation();
  renderGameLibraryState();

  try {
    updateSplashProgress(24, "Conectando ao núcleo Rust...");
    const info = await invoke<AppInfo>("app_info");
    element("app-version").textContent = `v${info.version}`;
    element("footer-version").textContent = info.version;
  } catch {
    element("app-version").textContent = "CORE OFFLINE";
  }

  try {
    updateSplashProgress(42, "Localizando a instalação e os arquivos de configuração...");
    const installation = await invoke<InstallationInfo>("get_installation_info");
    applyInstallationInfo(installation);
    if (
      installation.configFilesFound &&
      installation.systemsPath &&
      installation.settingsPath
    ) {
      setFeedback("Arquivos es_systems.cfg e es_settings.cfg encontrados. Importando automaticamente...");
      updateSplashProgress(63, "Carregando plataformas e biblioteca de jogos...");
      await loadCatalog();
    }
  } catch (error) {
    setFeedback(`Não foi possível detectar a instalação automaticamente: ${String(error)}`, true);
    installationSource.textContent = "FALHA NA DETECÇÃO";
  }

  updateLoadButton();
  updateLibraryControls();
  renderSessions();
  updateSplashProgress(92, "Finalizando a biblioteca e as sessões...");
  await refreshSessions();
  window.setInterval(() => void refreshSessions(), 2500);
  finishStartupSplash();
}

void initialize();
