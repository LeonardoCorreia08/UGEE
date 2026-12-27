import {
  DEFAULT_GAME_CAROUSEL,
  DEFAULT_SYSTEM_CAROUSEL,
  type CarouselConfig
} from "./carousel-engine";

export interface VideoViewport {
  left: number;
  top: number;
  width: number;
  height: number;
  rotation: number;
  roundCorners: number;
}

export interface ThemeImagePlacement {
  left: number;
  top: number;
  width: number;
  height: number;
  rotation: number;
  zIndex: number;
}

export interface ThemeProfile {
  systemCarousel: CarouselConfig;
  gameCarousel: CarouselConfig;
  systemVideoViewport: VideoViewport;
  videoViewport: VideoViewport;
  fanartEnabled: boolean;
  systemAssetBase: string;
  systemWallpaperPaths: string[];
  systemCharacterPaths: string[];
  systemLogoPaths: string[];
  gameFramePaths: string[];
  gameLogoPaths: string[];
  systemPointerPaths: string[];
  gamePointerPaths: string[];
  systemClientPaths: string[];
  gameClientPaths: string[];
  systemLogoPlacement: ThemeImagePlacement;
  gameLogoPlacement: ThemeImagePlacement;
  gameMarqueePlacement: ThemeImagePlacement;
  systemPointerPlacement: ThemeImagePlacement;
  gamePointerPlacement: ThemeImagePlacement;
  systemClientPlacement: ThemeImagePlacement;
  gameClientPlacement: ThemeImagePlacement;
}

const ASSET_BASE = new URL("./themes/gameparts/", window.location.href);

function textOf(root: ParentNode, selector: string, fallback: string): string {
  return root.querySelector(selector)?.textContent?.trim() || fallback;
}

function pathsOf(root: ParentNode, selector: string): string[] {
  const node = root.querySelector(selector);
  if (!node) return [];
  return Array.from(node.querySelectorAll(":scope > path"))
    .map((path) => path.textContent?.trim() ?? "")
    .filter(Boolean);
}

function themeSpecificFirst(paths: string[]): string[] {
  return [...paths].sort((left, right) => {
    const leftSpecific = left.includes("${system.theme}") ? 1 : 0;
    const rightSpecific = right.includes("${system.theme}") ? 1 : 0;
    return rightSpecific - leftSpecific;
  });
}

function numbersOf(value: string, fallback: [number, number]): [number, number] {
  const values = value.trim().split(/[\s,]+/).map(Number).filter(Number.isFinite);
  return values.length >= 2 ? [values[0], values[1]] : fallback;
}

/**
 * Algumas versões GameParts usam comentários decorativos com vários hífens.
 * Embora comuns nos temas, esses comentários não são XML válido para DOMParser.
 * Removemos apenas esses blocos antes da validação, sem tocar nos nós do tema.
 */
function sanitizeThemeXml(source: string): string {
  return source.replace(/<!-{2,}[\s\S]*?-->/g, "");
}

function parseCarousel(
  document: Document,
  selector: string,
  fallback: CarouselConfig
): CarouselConfig {
  const node = document.querySelector(selector);
  if (!node) return { ...fallback };
  const [logoWidth, logoHeight] = numbersOf(
    textOf(node, ":scope > logoSize", ""),
    [fallback.logoWidth, fallback.logoHeight]
  );
  const [rotationOriginX, rotationOriginY] = numbersOf(
    textOf(node, ":scope > logoRotationOrigin", ""),
    [fallback.rotationOriginX, fallback.rotationOriginY]
  );
  const [positionX, positionY] = numbersOf(
    textOf(node, ":scope > pos", ""),
    [fallback.positionX, fallback.positionY]
  );
  const [width, height] = numbersOf(
    textOf(node, ":scope > size", ""),
    [fallback.width, fallback.height]
  );
  const alignment = textOf(node, ":scope > logoAlignment", fallback.logoAlignment);
  const imageSource = textOf(node, ":scope > imageSource", fallback.imageSource);
  const maxLogoCount = Number(textOf(node, ":scope > maxLogoCount", String(fallback.maxLogoCount)));
  const logoRotation = Number(textOf(node, ":scope > logoRotation", String(fallback.logoRotation)));
  const logoScale = Number(textOf(node, ":scope > logoScale", String(fallback.logoScale)));

  return {
    type: "vertical_wheel",
    maxLogoCount: Number.isFinite(maxLogoCount) ? Math.max(1, Math.min(60, maxLogoCount)) : fallback.maxLogoCount,
    logoWidth,
    logoHeight,
    logoRotation: Number.isFinite(logoRotation) ? logoRotation : fallback.logoRotation,
    rotationOriginX,
    rotationOriginY,
    logoScale: Number.isFinite(logoScale) ? logoScale : fallback.logoScale,
    logoAlignment: alignment === "left" || alignment === "right" ? alignment : "center",
    imageSource: imageSource === "image" || imageSource === "thumbnail" || imageSource === "marquee"
      || imageSource === "cover" || imageSource === "text" || imageSource === "system"
      ? imageSource
      : fallback.imageSource,
    positionX,
    positionY,
    width: Math.max(0.1, width),
    height: Math.max(0.1, height)
  };
}

function parseImagePlacement(
  document: Document,
  selector: string,
  fallback: ThemeImagePlacement
): ThemeImagePlacement {
  const image = document.querySelector(selector);
  if (!image) return { ...fallback };
  const [positionX, positionY] = numbersOf(textOf(image, ":scope > pos", ""), [fallback.left, fallback.top]);
  const rawSize = textOf(image, ":scope > size", "") || textOf(image, ":scope > maxSize", "");
  const [width, height] = numbersOf(rawSize, [fallback.width, fallback.height]);
  const [originX, originY] = numbersOf(textOf(image, ":scope > origin", ""), [0, 0]);
  const rotation = Number(textOf(image, ":scope > rotation", String(fallback.rotation)));
  const zIndex = Number(textOf(image, ":scope > zIndex", String(fallback.zIndex)));
  return {
    left: positionX - width * originX,
    top: positionY - height * originY,
    width,
    height,
    rotation: Number.isFinite(rotation) ? rotation : fallback.rotation,
    zIndex: Number.isFinite(zIndex) ? zIndex : fallback.zIndex
  };
}

function parseVideoViewport(document: Document, selector: string, fallback: VideoViewport): VideoViewport {
  const video = document.querySelector(selector);
  if (!video) return { ...fallback };
  const [centerX, centerY] = numbersOf(textOf(video, ":scope > pos", ""), [0.65, 0.485]);
  const [width, height] = numbersOf(textOf(video, ":scope > size", ""), [0.6, 0.8]);
  const [originX, originY] = numbersOf(textOf(video, ":scope > origin", ""), [0.5, 0.5]);
  return {
    left: centerX - width * originX,
    top: centerY - height * originY,
    width,
    height,
    rotation: Number(textOf(video, ":scope > rotation", "0")) || 0,
    roundCorners: Number(textOf(video, ":scope > roundCorners", "0.025")) || 0.025
  };
}

async function fetchXml(file: string): Promise<Document> {
  const url = new URL(`config/${file}`, ASSET_BASE);
  const response = await fetch(url);
  if (!response.ok) throw new Error(`Não foi possível carregar ${file}: HTTP ${response.status}`);
  const source = sanitizeThemeXml(await response.text());
  const document = new DOMParser().parseFromString(source, "application/xml");
  if (document.querySelector("parsererror")) throw new Error(`XML inválido: ${file}`);
  return document;
}

export async function loadGamePartsTheme(): Promise<ThemeProfile> {
  // Menu-01 é a composição GPBOX-RIGHT do vídeo de referência:
  // personagem à esquerda, vídeo central e roda de sistemas à direita.
  const [theme, systemMenu, gameCarousel] = await Promise.all([
    fetchXml("theme.xml"),
    fetchXml("Menu-01.xml"),
    fetchXml("gamecarousel.xml")
  ]);
  const systemInclude = theme.querySelector('include[subset="menu"][name="GPBOX-RIGHT"]');
  if (!systemInclude) throw new Error("O tema não referencia o menu GPBOX-RIGHT.");

  // Assets e ordem de fallback vêm do próprio XML GameParts. O tema pode
  // trocar a arte sem exigir alterações no código do desktop.
  const systemWallpaperPaths = themeSpecificFirst(pathsOf(systemMenu, 'image[name="wallpaper1"]'));
  const systemCharacterPaths = themeSpecificFirst(pathsOf(systemMenu, 'image[name="char"]'));
  const systemLogoPaths = themeSpecificFirst(pathsOf(systemMenu, 'image[name="logotype1"]'));
  const gameFramePaths = themeSpecificFirst(pathsOf(gameCarousel, 'image[name="system-background"]'));
  const gameLogoPaths = themeSpecificFirst(pathsOf(gameCarousel, 'image[name="logo03"]'));
  const systemPointerPaths = themeSpecificFirst(pathsOf(systemMenu, 'image[name="pointer"]'));
  const gamePointerPaths = themeSpecificFirst(pathsOf(gameCarousel, 'image[name="pointer"]'));
  const systemClientPaths = pathsOf(systemMenu, 'image[name="cliente"]');
  const gameClientPaths = pathsOf(gameCarousel, 'image[name="cliente"]');

  const system = parseCarousel(systemMenu, 'carousel[name="systemcarousel"]', DEFAULT_SYSTEM_CAROUSEL);
  const games = parseCarousel(gameCarousel, 'gamecarousel[name="gamecarousel"]', DEFAULT_GAME_CAROUSEL);
  const systemVideoViewport = parseVideoViewport(
    systemMenu,
    'video[name="backgroundvideo"]',
    { left: 0.35, top: 0.085, width: 0.6, height: 0.8, rotation: 0, roundCorners: 0.025 }
  );
  const videoViewport = parseVideoViewport(
    gameCarousel,
    'video[name="md_video"]',
    { left: 0.35, top: 0.085, width: 0.6, height: 0.8, rotation: 0, roundCorners: 0.025 }
  );
  const systemLogoPlacement = parseImagePlacement(
    systemMenu,
    'image[name="logotype1"]',
    { left: 0.25, top: 0.01, width: 0.28, height: 0.28, rotation: -4, zIndex: 998 }
  );
  const gameLogoPlacement = parseImagePlacement(
    gameCarousel,
    'image[name="logo03"]',
    { left: 0.837, top: 0.1, width: 0.1, height: 0.1, rotation: 0, zIndex: 400 }
  );
  // md_marquee é a arte ampliada do jogo selecionado, separada da roda de
  // marquees. O GameParts a posiciona sobre a janela de vídeo, no topo.
  const gameMarqueePlacement = parseImagePlacement(
    gameCarousel,
    'image[name="md_marquee"]',
    { left: 0.4935, top: 0.0345, width: 0.253, height: 0.199, rotation: 0, zIndex: 900 }
  );
  const systemPointerPlacement = parseImagePlacement(
    systemMenu,
    'image[name="pointer"]',
    { left: 0.9285, top: 0.4125, width: 0.075, height: 0.175, rotation: 0, zIndex: 60 }
  );
  const gamePointerPlacement = parseImagePlacement(
    gameCarousel,
    'image[name="pointer"]',
    { left: -0.0005, top: 0.4275, width: 0.045, height: 0.145, rotation: 0, zIndex: 999 }
  );
  const systemClientPlacement = parseImagePlacement(
    systemMenu,
    'image[name="cliente"]',
    { left: 0.02, top: 0.92, width: 0.08, height: 0.08, rotation: 0, zIndex: 999 }
  );
  const gameClientPlacement = parseImagePlacement(
    gameCarousel,
    'image[name="cliente"]',
    { left: 0.9, top: 0.92, width: 0.08, height: 0.08, rotation: 0, zIndex: 999 }
  );

  return {
    systemCarousel: system,
    gameCarousel: games,
    systemVideoViewport,
    videoViewport,
    fanartEnabled: Boolean(gameCarousel.querySelector('image[name="md_fanart"]')),
    systemAssetBase: ASSET_BASE.toString(),
    systemWallpaperPaths,
    systemCharacterPaths,
    systemLogoPaths,
    gameFramePaths,
    gameLogoPaths,
    systemPointerPaths,
    gamePointerPaths,
    systemClientPaths,
    gameClientPaths,
    systemLogoPlacement,
    gameLogoPlacement,
    gameMarqueePlacement,
    systemPointerPlacement,
    gamePointerPlacement,
    systemClientPlacement,
    gameClientPlacement
  };
}

export function resolveSystemThemeId(platform: { id: string; name: string; themeId?: string | null }): string {
  const normalize = (value: string) => value.normalize("NFD").replace(/[\u0300-\u036f]/g, "").toLowerCase().replace(/[^a-z0-9]/g, "");
  const explicit = normalize(platform.themeId ?? "");
  const key = explicit || normalize(platform.id) || normalize(platform.name);
  const aliases: Record<string, string> = {
    sonyplaystation1: "psx",
    sonyvplaystation1: "psx",
    playstation1: "psx",
    supernintendoentertainmentsystem: "snes",
    supernintendo: "snes",
    nintendosupernes: "snes",
    supernintendoentertainmentsystemfamicom: "snes",
    segagenesis: "megadrive",
    genesis: "megadrive",
    gameboyadvance: "gba",
    gameboycolor: "gbc",
    gameboy: "gb",
    nintendo64: "n64",
    playstationportable: "psp"
  };
  return aliases[key] ?? key;
}

export function systemThemeAsset(themeId: string, file: string): string {
  return new URL(`${themeId}/_inc/${file}`, ASSET_BASE).toString();
}

export function systemStandaloneAsset(themeId: string, file: string): string {
  return new URL(`${themeId}/${file}`, ASSET_BASE).toString();
}


/** Resolve caminhos relativos do XML GameParts para a pasta themes/gameparts. */
export function gamePartsAsset(file: string, themeId: string): string {
  const resolved = file.replaceAll("${system.theme}", themeId).replace(/^\.\//, "");
  return new URL(resolved, ASSET_BASE).toString();
}
