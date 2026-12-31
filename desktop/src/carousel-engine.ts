export interface CarouselItem {
  id: string;
  title: string;
  subtitle?: string;
  imageUrl?: string | null;
  imageFallbackUrls?: string[];
  fallback?: string;
  metadata?: string;
}

export interface CarouselConfig {
  type: "vertical_wheel";
  maxLogoCount: number;
  logoWidth: number;
  logoHeight: number;
  logoRotation: number;
  rotationOriginX: number;
  rotationOriginY: number;
  logoScale: number;
  logoAlignment: "left" | "center" | "right";
  imageSource: "system" | "image" | "thumbnail" | "marquee" | "cover" | "text";
  positionX: number;
  positionY: number;
  width: number;
  height: number;
}

export const DEFAULT_SYSTEM_CAROUSEL: CarouselConfig = {
  type: "vertical_wheel",
  maxLogoCount: 19,
  logoWidth: 0.155,
  logoHeight: 0.155,
  logoRotation: -7,
  rotationOriginX: 2.5,
  rotationOriginY: 0.5,
  logoScale: 1,
  logoAlignment: "center",
  imageSource: "system",
  positionX: 0,
  positionY: 0,
  width: 1,
  height: 1
};

export const DEFAULT_GAME_CAROUSEL: CarouselConfig = {
  type: "vertical_wheel",
  maxLogoCount: 30,
  logoWidth: 0.15,
  logoHeight: 0.26,
  logoRotation: 8,
  rotationOriginX: -2,
  rotationOriginY: 0.2,
  logoScale: 1.2,
  logoAlignment: "center",
  imageSource: "marquee",
  positionX: -0.39,
  positionY: 0,
  width: 1,
  height: 1
};

/**
 * Carrossel circular reutilizável para sistemas e jogos.
 * Mantém somente um nó por item, calcula a janela visível a partir do
 * maxLogoCount do tema e permite percorrer toda a coleção sem duplicar
 * plataformas quando existem poucos itens.
 */
export class CarouselEngine<T extends CarouselItem> {
  private items: T[] = [];
  private selectedId: string | null = null;
  private config: CarouselConfig;
  private readonly nodes = new Map<string, HTMLButtonElement>();
  private resizeObserver: ResizeObserver | null = null;
  private emptyMessage: string | null = null;

  constructor(
    private readonly host: HTMLElement,
    config: CarouselConfig,
    private readonly onActivate: (item: T) => void,
    private readonly className: string,
    private readonly onNavigate?: (item: T, delta: number) => void
  ) {
    this.config = { ...config };
    this.host.classList.add("carousel-engine", this.className);
    this.host.setAttribute("role", "listbox");
    this.host.setAttribute("aria-label", this.className.includes("system")
      ? "Carrossel de plataformas"
      : "Carrossel de jogos");
    this.applyHostGeometry();
    this.host.addEventListener("wheel", (event) => {
      if (this.items.length <= 1) return;
      event.preventDefault();
      const direction = Math.abs(event.deltaY) >= Math.abs(event.deltaX)
        ? Math.sign(event.deltaY)
        : Math.sign(event.deltaX);
      const delta = direction || 1;
      if (this.onNavigate) {
        // A paginated owner commits selection only when the next page exists.
        const current = Math.max(0, this.items.findIndex(item => item.id === this.selectedId));
        const item = this.items[(current + delta + this.items.length) % this.items.length];
        this.onNavigate(item, delta);
      } else {
        const item = this.selectRelative(delta);
        if (item) this.onActivate(item);
      }
    }, { passive: false });
    if (typeof ResizeObserver !== "undefined") {
      this.resizeObserver = new ResizeObserver(() => this.render());
      this.resizeObserver.observe(this.host);
    }
  }

  setEmptyMessage(message: string): void {
    this.emptyMessage = message;
    if (this.items.length === 0) this.render();
  }

  setConfig(config: CarouselConfig): void {
    this.config = { ...config };
    this.applyHostGeometry();
    this.render();
  }

  setItems(items: T[], selectedId?: string | null): void {
    this.items = [...items];
    if (selectedId !== undefined) this.selectedId = selectedId;
    if (!this.items.some((item) => item.id === this.selectedId)) {
      this.selectedId = this.items[0]?.id ?? null;
    }
    this.render();
  }

  setSelected(id: string | null): void {
    this.selectedId = id;
    this.render();
  }

  getSelected(): T | null {
    return this.items.find((item) => item.id === this.selectedId) ?? null;
  }

  getItems(): T[] {
    return [...this.items];
  }

  getVisibleItems(): T[] {
    return this.visibleEntries().map(({ item }) => item);
  }

  selectRelative(delta: number): T | null {
    if (this.items.length === 0 || !this.selectedId) return null;
    if (this.items.length === 1) return this.items[0];
    const current = this.items.findIndex((item) => item.id === this.selectedId);
    const next = (current + delta % this.items.length + this.items.length) % this.items.length;
    const selected = this.items[next];
    this.selectedId = selected.id;
    this.render();
    return selected;
  }

  destroy(): void {
    this.resizeObserver?.disconnect();
    this.nodes.clear();
    this.host.replaceChildren();
  }

  private applyHostGeometry(): void {
    // O alinhamento é relativo à área do carrossel: left/right não invertem
    // a posição da roda. Menu-02 usa left para manter os logos na área vazia
    // à esquerda da arte GameParts; gamecarousel usa center com pos -0.39.
    const edgeInset = Math.min(0.18, Math.max(0.045, this.config.logoWidth * 0.5));
    const anchorX = this.config.logoAlignment === "left"
      ? this.config.positionX + this.config.width * edgeInset
      : this.config.logoAlignment === "right"
        ? this.config.positionX + this.config.width * (1 - edgeInset)
        : this.config.positionX + this.config.width * 0.5;
    this.host.style.setProperty("--carousel-anchor-x", `${anchorX * 100}%`);
    this.host.style.setProperty("--carousel-anchor-y", `${(this.config.positionY + this.config.height * 0.5) * 100}%`);
    this.host.style.setProperty("--carousel-logo-width", `${Math.max(0.06, this.config.logoWidth) * 100}%`);
    this.host.style.setProperty("--carousel-logo-height", `${Math.max(0.06, this.config.logoHeight) * 100}%`);
  }

  private visibleEntries(): Array<{ item: T; offset: number }> {
    const count = this.items.length;
    if (!count) return [];
    const selectedIndex = Math.max(0, this.items.findIndex((item) => item.id === this.selectedId));
    const maximum = Math.max(1, Math.min(count, this.config.maxLogoCount));

    if (count <= maximum) {
      const half = Math.floor(count / 2);
      return this.items.map((item, index) => {
        let offset = index - selectedIndex;
        if (offset >= Math.ceil(count / 2)) offset -= count;
        if (offset < -half) offset += count;
        return { item, offset };
      }).sort((left, right) => left.offset - right.offset);
    }

    const half = Math.floor(maximum / 2);
    const offsets = Array.from({ length: maximum }, (_, index) => index - half);
    return offsets.map((offset) => ({
      item: this.items[(selectedIndex + offset + count) % count],
      offset
    }));
  }

  private createNode(): HTMLButtonElement {
    const button = document.createElement("button");
    button.type = "button";
    button.className = "carousel-card";
    button.setAttribute("role", "option");

    const art = document.createElement("span");
    art.className = "carousel-card-art";
    const image = document.createElement("img");
    image.className = "carousel-card-image";
    image.alt = "";
    image.draggable = false;
    const fallback = document.createElement("span");
    fallback.className = "carousel-card-fallback";
    art.append(image, fallback);

    const copy = document.createElement("span");
    copy.className = "carousel-card-copy";
    const title = document.createElement("strong");
    title.className = "carousel-card-title";
    const subtitle = document.createElement("small");
    subtitle.className = "carousel-card-subtitle";
    copy.append(title, subtitle);

    const index = document.createElement("span");
    index.className = "carousel-card-index";
    button.append(art, copy, index);
    button.addEventListener("click", () => {
      const current = this.items.find((candidate) => candidate.id === button.dataset.itemId);
      if (!current) return;
      // The owner sets the selection after checking that navigation is allowed.
      this.onActivate(current);
    });
    return button;
  }

  private updateNode(node: HTMLButtonElement, item: T, offset: number, index: number, step: number): void {
    const selected = offset === 0;
    const distance = Math.abs(offset);
    const image = node.querySelector<HTMLImageElement>(".carousel-card-image")!;
    const fallback = node.querySelector<HTMLElement>(".carousel-card-fallback")!;
    const title = node.querySelector<HTMLElement>(".carousel-card-title")!;
    const subtitle = node.querySelector<HTMLElement>(".carousel-card-subtitle")!;
    const indexLabel = node.querySelector<HTMLElement>(".carousel-card-index")!;

    node.dataset.itemId = item.id;
    node.dataset.offset = String(offset);
    node.classList.toggle("is-selected", selected);
    node.setAttribute("aria-selected", String(selected));
    node.setAttribute("aria-label", `${item.title}${item.subtitle ? `, ${item.subtitle}` : ""}`);
    node.style.setProperty("--wheel-y", `${offset * step}px`);
    node.style.setProperty("--wheel-x", `${Math.sign(offset) * Math.min(34, distance * 5)}px`);
    node.style.setProperty("--wheel-rotation", `${offset * this.config.logoRotation}deg`);
    node.style.setProperty("--wheel-scale", String(Math.max(0.52, this.config.logoScale - distance * 0.075)));
    node.style.setProperty("--wheel-opacity", String(Math.max(0.16, 1 - distance * 0.145)));
    node.style.setProperty("--wheel-z", String(100 - distance));
    node.style.setProperty("--wheel-index", String(index + 1));
    // logoRotationOrigin do XML define o pivô em coordenadas relativas ao logo.
    // Valores negativos ou maiores que 1 são válidos e formam a curvatura da roda.
    node.style.transformOrigin = `${this.config.rotationOriginX * 100}% ${this.config.rotationOriginY * 100}%`;

    title.textContent = item.title;
    subtitle.textContent = item.subtitle ?? item.metadata ?? "";
    subtitle.hidden = !subtitle.textContent;
    indexLabel.textContent = String(index + 1).padStart(2, "0");
    fallback.textContent = item.fallback ?? item.title.slice(0, 4).toUpperCase();

    const nextImage = item.imageUrl ?? "";
    if (image.dataset.source !== nextImage) {
      image.dataset.source = nextImage;
      image.dataset.fallbackIndex = "0";
      image.hidden = !nextImage;
      fallback.hidden = Boolean(nextImage);
      if (nextImage) image.src = nextImage;
      else image.removeAttribute("src");
    } else if (!nextImage) {
      image.hidden = true;
      fallback.hidden = false;
    }
    image.onerror = () => {
      const fallbackIndex = Number(image.dataset.fallbackIndex ?? "0");
      const fallbackUrl = item.imageFallbackUrls?.[fallbackIndex];
      if (fallbackUrl) {
        image.dataset.fallbackIndex = String(fallbackIndex + 1);
        image.src = fallbackUrl;
        return;
      }
      image.hidden = true;
      fallback.hidden = false;
    };
  }

  private render(): void {
    const entries = this.visibleEntries();
    this.host.classList.toggle("is-empty", entries.length === 0);
    if (entries.length === 0) {
      this.nodes.clear();
      const empty = document.createElement("div");
      empty.className = "carousel-empty";
      empty.textContent = this.emptyMessage ?? (this.className.includes("system")
        ? "Seleção de plataformas · sistemas vinculados às pastas em roms"
        : "Nenhum jogo encontrado na pasta da plataforma");
      this.host.replaceChildren(empty);
      return;
    }

    // Placeholder was previously retained after a page arrived.
    this.host.querySelectorAll(".carousel-empty").forEach(node => node.remove());
    const hostHeight = this.host.clientHeight || 560;
    // O GameParts usa logos altos e sobrepostos, em uma roda compacta.
    // O passo deriva do tamanho real do logo no XML, não do total de arquivos:
    // sistemas ficam mais espaçados; marquees de jogos formam uma faixa mais densa.
    const logoHeight = hostHeight * this.config.logoHeight;
    const step = Math.max(24, Math.min(hostHeight * 0.115, logoHeight * 0.52));
    const activeIds = new Set(entries.map(({ item }) => item.id));
    for (const [id, node] of this.nodes) {
      if (!activeIds.has(id)) {
        node.remove();
        this.nodes.delete(id);
      }
    }

    entries.forEach(({ item, offset }, visibleIndex) => {
      let node = this.nodes.get(item.id);
      if (!node) {
        node = this.createNode();
        this.nodes.set(item.id, node);
      }
      this.updateNode(node, item, offset, visibleIndex, step);
      this.host.append(node);
    });
  }
}
