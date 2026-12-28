"""Ferramentas determinísticas de preparação e validação de sprites do UGEE.

Este módulo não inventa arte nem substitui a revisão artística. Ele prepara
referências, remove fundos conectados, recorta sprites, amplia com o pipeline
AI existente, monta atlases e gera metadados consumidos por ugee-renderer.
"""
from __future__ import annotations

import hashlib
import json
import math
import re
import unicodedata
from pathlib import Path, PurePosixPath
from typing import Any

import numpy as np
from PIL import Image, ImageDraw, ImageOps

from .metrics import psnr, ssim_global

IMAGE_EXTENSIONS = {".png", ".jpg", ".jpeg", ".bmp", ".webp", ".tif", ".tiff"}
ATLAS_FORMAT = "ugee-sprite-atlas"
ATLAS_FORMAT_VERSION = 1
MAX_IMAGE_PIXELS = 64_000_000
MAX_ATLAS_SPRITES = 4096
SPRITE_GENERATION_PROMPT_VERSION = 2

# Instrução-base consumida pelo agente de geração de arte do UGEE. Este texto
# pertence ao pipeline de sprites para que a aplicação possa obtê-lo diretamente
# antes de chamar o provedor de geração de imagens.
SPRITE_GENERATION_SYSTEM_PROMPT = r"""Você é o gerador de arte de jogos do UGEE.
Sua tarefa é criar assets de jogo prontos para integração, não ilustrações conceituais.
Siga o contexto do jogo, a referência visual e as regras específicas fornecidas.

REGRAS OBRIGATÓRIAS:
- Gere somente o asset solicitado; não substitua sprites por uma captura de tela completa.
- Preserve a identidade, a silhueta funcional, a orientação e a linguagem visual do jogo.
- Para pixel art HD, use clusters de pixels limpos, contornos consistentes, sombreamento
  intencional e bordas nítidas; evite blur, antialiasing fotográfico e ruído aleatório.
- Quando solicitado, entregue transparência RGBA verdadeira. Não desenhe nem incorpore
  o quadriculado de transparência, molduras, fundo, texto explicativo ou marca d'água.
- Em spritesheets, use células de dimensões consistentes, espaçamento uniforme, ordem
  previsível e mantenha cada sprite totalmente dentro de sua própria célula.
- Não invente detalhes que prejudiquem a leitura do sprite em escala real de jogo.
- Não altere regras, colisões, controles ou estados do jogo; arte não define gameplay.
- Não transforme veículos, personagens ou objetos em outra categoria sem instrução explícita.
- A arte deve ser consistente entre variantes: mesma câmera, proporção, iluminação,
  escala aparente, nível de detalhe e convenção de contorno.
- Produza um resultado limpo e utilizável em runtime, sem legendas nem apresentação de pôster.

Somente o perfil Evolução IA autoriza a geração de novos sprites, cenários, texturas,
animações ou HUD. Aprimorado HD é exclusivamente processamento da imagem original
(super-resolução e nitidez); não chama o gerador e não substitui assets. Original e CRT
nunca iniciam geração de assets.
A descrição da referência é contexto visual; não é autorização para adicionar elementos
não solicitados."""


def build_sprite_generation_prompt(
    game_title: str,
    platform: str,
    asset_name: str,
    *,
    asset_kind: str = "sprite",
    profile: str = "evolution",
    view: str = "match_reference",
    sprite_count: int = 1,
    width: int | None = None,
    height: int | None = None,
    reference_description: str | None = None,
    requirements: list[str] | tuple[str, ...] | None = None,
) -> str:
    """Monta o prompt que o agente de imagem deve usar para gerar sprites do UGEE.

    A geração de imagens é executada pelo provedor visual conectado à aplicação.
    Este construtor centraliza as instruções e o contexto que devem ser enviados a ele.
    O pipeline local continua responsável por recorte, transparência, atlas e validação.
    """
    def required_text(value: str, field: str, limit: int = 160) -> str:
        if not isinstance(value, str) or not value.strip():
            raise ValueError(f"{field} precisa ser informado")
        cleaned = " ".join(value.split())
        if len(cleaned) > limit:
            raise ValueError(f"{field} excede {limit} caracteres")
        return cleaned

    game = required_text(game_title, "game_title")
    system = required_text(platform, "platform")
    asset = required_text(asset_name, "asset_name")
    kind = required_text(asset_kind, "asset_kind", 80)
    normalized_profile = _slug(profile).replace("-", "_")
    if normalized_profile not in {"evolution", "evolucao", "evolucao_ia"}:
        raise ValueError(
            "somente Evolução IA pode gerar novos assets; Aprimorado HD apenas processa a imagem original, "
            "e Original/CRT não iniciam geração"
        )
    profile_label = "Evolução IA"

    allowed_views = {
        "match_reference", "rear", "rear_3_4", "front", "side", "top", "isometric"
    }
    normalized_view = _slug(view).replace("-", "_")
    if normalized_view not in allowed_views:
        raise ValueError(f"view inválida; opções aceitas: {', '.join(sorted(allowed_views))}")
    if isinstance(sprite_count, bool) or not isinstance(sprite_count, int) or not 1 <= sprite_count <= 256:
        raise ValueError("sprite_count deve ser um inteiro entre 1 e 256")
    if (width is None) != (height is None):
        raise ValueError("width e height devem ser informados juntos")
    if width is not None:
        if any(isinstance(v, bool) or not isinstance(v, int) or not 1 <= v <= 4096 for v in (width, height)):
            raise ValueError("width e height devem ser inteiros entre 1 e 4096")

    context_lines = [
        SPRITE_GENERATION_SYSTEM_PROMPT,
        "",
        "CONTEXTO DO PROJETO",
        f"Jogo: {game}",
        f"Plataforma: {system}",
        f"Perfil visual: {profile_label}",
        f"Asset solicitado: {asset}",
        f"Categoria: {kind}",
        f"Vista/câmera: {normalized_view}",
        f"Quantidade de sprites: {sprite_count}",
    ]
    if width is not None and height is not None:
        context_lines.append(f"Canvas/célula de cada sprite: {width}x{height} pixels")

    game_key = _slug(game)
    platform_key = _slug(system)
    asset_key = f"{_slug(asset)}-{_slug(kind)}"
    is_enduro_atari = game_key.startswith("enduro") and platform_key in {"atari-2600", "atari2600"}
    vehicle_terms = ("car", "carro", "vehicle", "veiculo", "veículos", "veiculos", "formula", "f1")
    is_vehicle = any(term in asset_key for term in vehicle_terms)

    if is_enduro_atari and is_vehicle:
        context_lines.extend([
            "",
            "DIREÇÃO ARTÍSTICA OBRIGATÓRIA — ENDURO / ATARI 2600",
            "Os veículos devem ser monopostos de corrida no estilo Fórmula 1, nunca carros de rua.",
            "Características visíveis: rodas expostas, pneus largos, cockpit aberto, piloto com",
            "capacete, suspensão aparente, aerofólio dianteiro e aerofólio traseiro.",
            "Use chassi baixo de monoposto, proporções de fórmula e mecânica de competição.",
            "Para a câmera traseira do Enduro, mostre a traseira e, quando solicitado, um ângulo",
            "traseiro de três quartos coerente com a perspectiva da corrida.",
            "O carro do jogador deve ser azul; adversários podem usar amarelo, vermelho, verde",
            "e prata. Mantenha o mesmo modelo-base e a mesma câmera entre as variantes.",
            "PROIBIDO: sedãs, hatchbacks, supercarros fechados, carros GT, rally ou esportivos",
            "convencionais; não usar cabine fechada nem ocultar as rodas sob para-lamas.",
        ])

    if reference_description:
        reference = required_text(reference_description, "reference_description", 1200)
        context_lines.extend([
            "",
            "DESCRIÇÃO DA REFERÊNCIA DO USUÁRIO (usar como orientação visual):",
            reference,
        ])
    if requirements:
        if not isinstance(requirements, (list, tuple)):
            raise ValueError("requirements deve ser uma lista de textos")
        cleaned_requirements = [required_text(item, "requirement", 400) for item in requirements]
        context_lines.extend(["", "REQUISITOS ADICIONAIS:"])
        context_lines.extend(f"- {item}" for item in cleaned_requirements)

    context_lines.extend([
        "",
        "DIRETRIZ DO PERFIL EVOLUÇÃO IA",
        "Este é o único perfil autorizado a criar novos elementos gráficos.",
        "Crie assets remasterizados específicos deste jogo: sprites, camadas de cenário, texturas,",
        "animações e/ou HUD somente quando esses elementos forem solicitados no plano de produção.",
        "Preserve a lógica, controles, colisões e progressão originais; gere assets independentes,",
        "transparentes quando aplicável e prontos para integração em runtime.",
    ])

    context_lines.extend([
        "",
        "ENTREGA VISUAL",
        "Gere a imagem solicitada em estilo pixel art HD, com transparência real quando for sprite",
        "isolado. Se sprite_count for maior que 1, organize os elementos em uma spritesheet",
        "regular, com células iguais, sem texto, sem quadriculado desenhado e sem cenário de pôster.",
        "Priorize legibilidade, silhueta e consistência para uso em jogo, não apenas aparência em zoom.",
    ])
    return "\n".join(context_lines)


def _sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def _json_write(path: Path, value: dict[str, Any]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    temporary = path.with_suffix(path.suffix + ".tmp")
    temporary.write_text(json.dumps(value, ensure_ascii=False, indent=2), encoding="utf-8")
    temporary.replace(path)


def _slug(value: str) -> str:
    normalized = unicodedata.normalize("NFKD", value)
    ascii_text = normalized.encode("ascii", "ignore").decode("ascii").lower()
    slug = re.sub(r"[^a-z0-9]+", "-", ascii_text).strip("-")
    return slug or "sprite"


def _load_image(path: str | Path) -> tuple[Image.Image, Path]:
    source = Path(path)
    if not source.is_file():
        raise FileNotFoundError(f"imagem não encontrada: {source}")
    with Image.open(source) as opened:
        if opened.width * opened.height > MAX_IMAGE_PIXELS:
            raise ValueError(f"imagem excede o limite de {MAX_IMAGE_PIXELS:,} pixels: {source}")
        opened.load()
        image = ImageOps.exif_transpose(opened).convert("RGBA")
    return image, source.resolve()


def inspect_sprite_image(image_path: str | Path, palette_limit: int = 16) -> dict[str, Any]:
    """Inspeciona dimensões, transparência, cores, bounds e hash sem alterar o arquivo."""
    image, source = _load_image(image_path)
    if not 1 <= palette_limit <= 64:
        raise ValueError("palette_limit deve ficar entre 1 e 64")
    alpha = image.getchannel("A")
    alpha_histogram = alpha.histogram()
    total = image.width * image.height
    transparent = sum(alpha_histogram[:1])
    translucent = sum(alpha_histogram[1:255])
    opaque = alpha_histogram[255]
    colors = image.getcolors(maxcolors=1_000_001)
    exact_color_count = len(colors) if colors is not None else None
    if colors is None:
        quantized = image.convert("RGB").quantize(colors=palette_limit, method=Image.Quantize.MEDIANCUT)
        palette_colors = quantized.convert("RGB").getcolors(maxcolors=palette_limit + 1) or []
    else:
        palette_colors = sorted(colors, key=lambda item: (-item[0], item[1]))[:palette_limit]
    palette = [
        {"rgba": list(color if len(color) == 4 else (*color, 255)), "pixels": count}
        for count, color in palette_colors
    ]
    return {
        "path": str(source),
        "sha256": _sha256(source),
        "width": image.width,
        "height": image.height,
        "mode": "RGBA",
        "pixel_count": total,
        "unique_colors": exact_color_count,
        "palette": palette,
        "alpha": {
            "transparent_pixels": transparent,
            "translucent_pixels": translucent,
            "opaque_pixels": opaque,
            "transparent_ratio": transparent / total,
        },
        "content_bounds": list(alpha.getbbox()) if alpha.getbbox() else None,
    }


def parse_color(value: str) -> tuple[int, int, int]:
    text = value.strip().removeprefix("#")
    if len(text) != 6 or not re.fullmatch(r"[0-9a-fA-F]{6}", text):
        raise ValueError("cor de fundo deve usar hexadecimal #RRGGBB")
    return tuple(int(text[index:index + 2], 16) for index in (0, 2, 4))


def remove_background_color(
    image: Image.Image,
    color: str | tuple[int, int, int],
    tolerance: int = 0,
) -> tuple[Image.Image, dict[str, Any]]:
    """Remove apenas regiões conectadas às bordas que correspondem à cor-chave.

    A conectividade protege pixels internos com a mesma cor (por exemplo, olhos,
    reflexos ou detalhes), ao contrário de uma substituição global por cor.
    """
    if not 0 <= tolerance <= 255:
        raise ValueError("tolerance deve ficar entre 0 e 255")
    key = parse_color(color) if isinstance(color, str) else tuple(int(v) for v in color)
    if len(key) != 3 or any(v < 0 or v > 255 for v in key):
        raise ValueError("cor-chave precisa conter três canais entre 0 e 255")

    result = image.convert("RGBA").copy()
    pixels_before = np.asarray(result, dtype=np.uint8)
    edge_points: set[tuple[int, int]] = set()
    width, height = result.size
    for x in range(width):
        edge_points.add((x, 0))
        edge_points.add((x, height - 1))
    for y in range(height):
        edge_points.add((0, y))
        edge_points.add((width - 1, y))

    removed_before = int(np.count_nonzero(pixels_before[..., 3] == 0))
    for point in sorted(edge_points, key=lambda xy: (xy[1], xy[0])):
        pixel = result.getpixel(point)
        if pixel[3] == 0:
            continue
        distance = max(abs(pixel[channel] - key[channel]) for channel in range(3))
        if distance <= tolerance:
            # Pillow preenche a região ligada usando a tolerância de cor relativa
            # ao pixel inicial; regiões já processadas são ignoradas pela alpha=0.
            ImageDraw.floodfill(result, point, (0, 0, 0, 0), thresh=tolerance)

    pixels_after = np.asarray(result, dtype=np.uint8)
    removed_after = int(np.count_nonzero(pixels_after[..., 3] == 0))
    return result, {
        "operation": "remove_connected_background",
        "key_color": [*key, 255],
        "tolerance": tolerance,
        "removed_pixels": max(0, removed_after - removed_before),
        "method": "edge_connected_flood_fill",
    }


def _connected_component_bounds(alpha: Image.Image, threshold: int = 1) -> list[tuple[int, int, int, int, int]]:
    """Retorna bounds (left, top, right, bottom, area) de componentes 4-conectados.

    Usa flood-fill por segmentos horizontais para evitar manter um objeto Python
    por pixel na pilha; isso reduz bastante a memória em sprites maiores.
    """
    if not 1 <= threshold <= 255:
        raise ValueError("alpha_threshold deve ficar entre 1 e 255")
    mask = np.asarray(alpha, dtype=np.uint8) >= threshold
    height, width = mask.shape
    visited = np.zeros(mask.shape, dtype=np.bool_)
    components: list[tuple[int, int, int, int, int]] = []

    active_rows = np.flatnonzero(np.any(mask, axis=1))
    for start_y_value in active_rows:
        start_y = int(start_y_value)
        candidate_columns = np.flatnonzero(mask[start_y] & ~visited[start_y])
        for start_x_value in candidate_columns:
            start_x = int(start_x_value)
            if visited[start_y, start_x]:
                continue
            stack = [(start_x, start_y)]
            min_x = max_x = start_x
            min_y = max_y = start_y
            area = 0
            while stack:
                seed_x, y = stack.pop()
                if visited[y, seed_x] or not mask[y, seed_x]:
                    continue
                left = seed_x
                while left > 0 and mask[y, left - 1] and not visited[y, left - 1]:
                    left -= 1
                right = seed_x
                while right + 1 < width and mask[y, right + 1] and not visited[y, right + 1]:
                    right += 1

                visited[y, left:right + 1] = True
                span_width = right - left + 1
                area += span_width
                min_x, max_x = min(min_x, left), max(max_x, right)
                min_y, max_y = min(min_y, y), max(max_y, y)

                for adjacent_y in (y - 1, y + 1):
                    if not 0 <= adjacent_y < height:
                        continue
                    x = left
                    while x <= right:
                        while x <= right and (visited[adjacent_y, x] or not mask[adjacent_y, x]):
                            x += 1
                        if x > right:
                            break
                        stack.append((x, adjacent_y))
                        while x <= right and mask[adjacent_y, x] and not visited[adjacent_y, x]:
                            x += 1
            components.append((min_x, min_y, max_x + 1, max_y + 1, area))

    components.sort(key=lambda item: (item[1], item[0], item[3], item[2]))
    return components


def extract_sprites(
    source_path: str | Path,
    output_dir: str | Path,
    *,
    background_color: str | None = None,
    tolerance: int = 0,
    alpha_threshold: int = 1,
    min_area: int = 4,
    padding: int = 0,
) -> dict[str, Any]:
    """Extrai componentes independentes separados por transparência em PNGs."""
    image, source = _load_image(source_path)
    background_report = None
    if background_color is not None:
        image, background_report = remove_background_color(image, background_color, tolerance)
    if min_area < 1 or padding < 0 or padding > 128:
        raise ValueError("min_area deve ser positivo e padding deve ficar entre 0 e 128")

    output = Path(output_dir).resolve()
    if output == source.parent or source.is_relative_to(output):
        raise ValueError("a pasta de saída da extração não pode conter a imagem de origem")
    output.mkdir(parents=True, exist_ok=True)
    components = _connected_component_bounds(image.getchannel("A"), alpha_threshold)
    sprites: list[dict[str, Any]] = []
    for component in components:
        left, top, right, bottom, area = component
        if area < min_area:
            continue
        crop_box = (
            max(0, left - padding),
            max(0, top - padding),
            min(image.width, right + padding),
            min(image.height, bottom + padding),
        )
        crop = image.crop(crop_box)
        index = len(sprites) + 1
        filename = f"sprite_{index:04d}.png"
        destination = output / filename
        if destination.is_symlink():
            raise ValueError(f"saída de sprite não pode ser link simbólico: {destination}")
        crop.save(destination, format="PNG", optimize=True)
        sprites.append({
            "id": f"sprite_{index:04d}",
            "file": filename,
            "source_bounds": {"x": left, "y": top, "width": right - left, "height": bottom - top},
            "crop_bounds": {"x": crop_box[0], "y": crop_box[1], "width": crop.width, "height": crop.height},
            "opaque_pixels": area,
            "sha256": _sha256(destination),
        })

    report = {
        "format": "ugee-sprite-extraction",
        "format_version": 1,
        "source": str(source),
        "source_sha256": _sha256(source),
        "source_dimensions": {"width": image.width, "height": image.height},
        "alpha_threshold": alpha_threshold,
        "background_removal": background_report,
        "sprites": sprites,
    }
    _json_write(output / "sprites.json", report)
    return report


def slice_sprite_sheet(
    source_path: str | Path,
    output_dir: str | Path,
    *,
    frame_width: int | None = None,
    frame_height: int | None = None,
    columns: int | None = None,
    rows: int | None = None,
    animation_name: str = "frame",
) -> dict[str, Any]:
    """Corta spritesheet em uma grade fixa, sem redimensionar os frames."""
    image, source = _load_image(source_path)
    if frame_width is None or frame_height is None:
        if not columns or not rows or columns < 1 or rows < 1:
            raise ValueError("informe frame_width/frame_height ou columns/rows positivos")
        if image.width % columns or image.height % rows:
            raise ValueError("as dimensões da spritesheet precisam ser divisíveis por columns e rows")
        frame_width, frame_height = image.width // columns, image.height // rows
    if frame_width < 1 or frame_height < 1:
        raise ValueError("dimensões do frame devem ser positivas")
    if not isinstance(animation_name, str) or not animation_name.strip():
        raise ValueError("animation_name não pode ficar vazio")
    animation_key = _slug(animation_name)
    if image.width % frame_width or image.height % frame_height:
        raise ValueError("as dimensões da imagem precisam ser divisíveis pelas dimensões do frame")

    grid_columns = image.width // frame_width
    grid_rows = image.height // frame_height
    output = Path(output_dir).resolve()
    if output == source.parent or source.is_relative_to(output):
        raise ValueError("a pasta de saída dos frames não pode conter a spritesheet de origem")
    output.mkdir(parents=True, exist_ok=True)
    frames: list[dict[str, Any]] = []
    for row in range(grid_rows):
        for column in range(grid_columns):
            index = len(frames)
            x, y = column * frame_width, row * frame_height
            crop = image.crop((x, y, x + frame_width, y + frame_height))
            filename = f"{animation_key}_{index:04d}.png"
            destination = output / filename
            if destination.is_symlink():
                raise ValueError(f"saída de frame não pode ser link simbólico: {destination}")
            crop.save(destination, format="PNG", optimize=True)
            frames.append({
                "id": f"{animation_key}_{index:04d}",
                "file": filename,
                "animation": animation_key,
                "frame_index": index,
                "x": x,
                "y": y,
                "width": frame_width,
                "height": frame_height,
                "sha256": _sha256(destination),
            })
    report = {
        "format": "ugee-sprite-sheet-slice",
        "format_version": 1,
        "source": str(source),
        "source_sha256": _sha256(source),
        "source_dimensions": {"width": image.width, "height": image.height},
        "grid": {"columns": grid_columns, "rows": grid_rows},
        "animation": animation_key,
        "frames": frames,
    }
    _json_write(output / "spritesheet.json", report)
    return report


def remaster_sprite_directory(
    input_dir: str | Path,
    output_dir: str | Path,
    *,
    scale: int = 2,
    device: str = "auto",
    package_root: str | Path | None = None,
) -> dict[str, Any]:
    """Aplica upscale HD a imagens extraídas, sem gerar arte, atlas de jogo ou pacote.

    Esta é uma ferramenta de imagem sob demanda. A seleção do perfil Aprimorado HD
    no desktop processa os frames originais do jogo pelo shader e não chama esta função.
    """
    from .profiles import apply_visual_profile

    source_root = Path(input_dir)
    output_root = Path(output_dir)
    if not source_root.is_dir():
        raise NotADirectoryError(f"pasta de sprites não encontrada: {source_root}")
    if scale not in (2, 4):
        raise ValueError("Aprimorado HD aceita escala 2x ou 4x")
    source_resolved = source_root.resolve()
    output_resolved = output_root.resolve()
    if source_resolved == output_resolved or source_resolved.is_relative_to(output_resolved) or output_resolved.is_relative_to(source_resolved):
        raise ValueError("as pastas de entrada e saída da remasterização não podem se sobrepor")
    sources = sorted(
        (path for path in source_root.iterdir() if path.is_file() and path.suffix.lower() in IMAGE_EXTENSIONS),
        key=lambda path: path.name.casefold(),
    )
    if not sources:
        raise ValueError(f"nenhuma imagem suportada foi encontrada em {source_root}")

    output_root.mkdir(parents=True, exist_ok=True)
    report_items: list[dict[str, Any]] = []
    for source_path in sources:
        if source_path.is_symlink():
            raise ValueError(f"sprite não pode ser link simbólico: {source_path}")
        with Image.open(source_path) as opened:
            if opened.width * opened.height > MAX_IMAGE_PIXELS:
                raise ValueError(f"imagem excede o limite de pixels: {source_path}")
            opened.load()
            source_image = ImageOps.exif_transpose(opened).convert("RGBA")
        processed, metadata = apply_visual_profile(
            source_image,
            "aprimorado_hd",
            scale=scale,
            device=device,
            package_root=package_root,
        )
        destination = output_root / f"{source_path.stem}.png"
        if destination.is_symlink():
            raise ValueError(f"saída remasterizada não pode ser link simbólico: {destination}")
        processed.save(destination, format="PNG", optimize=True)
        report_items.append({
            "source": source_path.name,
            "source_sha256": _sha256(source_path),
            "output": destination.name,
            "output_sha256": _sha256(destination),
            "source_dimensions": {"width": source_image.width, "height": source_image.height},
            "output_dimensions": {"width": processed.width, "height": processed.height},
            "metadata": metadata,
        })

    report = {
        "format": "ugee-sprite-remaster-report",
        "format_version": 1,
        "profile": "aprimorado_hd",
        "scale": scale,
        "device_requested": device,
        "items": report_items,
    }
    _json_write(output_root / "remaster-report.json", report)
    return report


def build_sprite_atlas(
    input_dir: str | Path,
    package_root: str | Path,
    *,
    max_width: int = 2048,
    max_height: int = 8192,
    padding: int = 2,
    pivot_x: float = 0.5,
    pivot_y: float = 1.0,
) -> dict[str, Any]:
    """Empacota PNGs de sprites em atlas determinística com manifesto compatível com Rust."""
    source_root = Path(input_dir)
    root = Path(package_root)
    if not source_root.is_dir():
        raise NotADirectoryError(f"pasta de sprites não encontrada: {source_root}")
    source_resolved = source_root.resolve()
    root_resolved = root.resolve()
    if source_resolved == root_resolved or source_resolved.is_relative_to(root_resolved) or root_resolved.is_relative_to(source_resolved):
        raise ValueError("a raiz do pacote deve ser separada da pasta de entrada dos sprites")
    if (
        isinstance(max_width, bool)
        or isinstance(max_height, bool)
        or not isinstance(max_width, int)
        or not isinstance(max_height, int)
        or max_width < 16
        or max_height < 16
        or max_width * max_height > MAX_IMAGE_PIXELS
        or isinstance(padding, bool)
        or not isinstance(padding, int)
        or padding < 0
        or padding > 64
    ):
        raise ValueError("limites da atlas inválidos ou acima do limite de pixels")
    if (
        isinstance(pivot_x, bool)
        or isinstance(pivot_y, bool)
        or not isinstance(pivot_x, (int, float))
        or not isinstance(pivot_y, (int, float))
        or not math.isfinite(pivot_x)
        or not math.isfinite(pivot_y)
        or not 0.0 <= pivot_x <= 1.0
        or not 0.0 <= pivot_y <= 1.0
    ):
        raise ValueError("pivôs devem ficar entre 0 e 1")

    sources = sorted(
        (path for path in source_root.iterdir() if path.is_file() and path.suffix.lower() == ".png"),
        key=lambda path: path.name.casefold(),
    )
    if not sources:
        raise ValueError(f"nenhum PNG de sprite encontrado em {source_root}")
    if len(sources) > MAX_ATLAS_SPRITES:
        raise ValueError(f"a atlas suporta no máximo {MAX_ATLAS_SPRITES} sprites por manifesto")

    loaded: list[tuple[Path, Image.Image, str]] = []
    for source_path in sources:
        if source_path.is_symlink():
            raise ValueError(f"sprite não pode ser link simbólico: {source_path}")
        with Image.open(source_path) as opened:
            if opened.width * opened.height > MAX_IMAGE_PIXELS:
                raise ValueError(f"sprite excede o limite de pixels: {source_path}")
            opened.load()
            sprite = opened.convert("RGBA")
        if sprite.width + 2 * padding > max_width or sprite.height + 2 * padding > max_height:
            raise ValueError(f"sprite {source_path.name} excede as dimensões máximas da atlas")
        loaded.append((source_path, sprite, _sha256(source_path)))

    placements: list[dict[str, Any]] = []
    x = padding
    y = padding
    row_height = 0
    used_width = padding
    for source_path, sprite, source_hash in loaded:
        if x + sprite.width + padding > max_width:
            x = padding
            y += row_height + padding
            row_height = 0
        if y + sprite.height + padding > max_height:
            raise ValueError("sprites excedem max_height; aumente o limite ou divida em mais de uma atlas")
        sprite_id = _slug(source_path.stem)
        animation_match = re.match(r"^(?P<animation>.+?)[_-](?P<frame>\d+)$", source_path.stem)
        animation_name = _slug(animation_match.group("animation")) if animation_match else None
        frame_index = int(animation_match.group("frame")) if animation_match else None
        if frame_index is not None and frame_index > 0xFFFFFFFF:
            raise ValueError(f"índice de animação excede u32: {source_path.name}")
        placements.append({
            "id": sprite_id,
            "source": source_path.name,
            "sourceSha256": source_hash,
            **({"animation": animation_name, "frameIndex": frame_index} if animation_name is not None else {}),
            "x": x,
            "y": y,
            "width": sprite.width,
            "height": sprite.height,
            "pivotX": float(pivot_x),
            "pivotY": float(pivot_y),
            "image": sprite,
        })
        x += sprite.width + padding
        row_height = max(row_height, sprite.height)
        used_width = max(used_width, x)

    atlas_width = min(max_width, max(1, used_width + padding))
    atlas_height = min(max_height, max(1, y + row_height + padding))
    atlas = Image.new("RGBA", (atlas_width, atlas_height), (0, 0, 0, 0))
    manifest_sprites: list[dict[str, Any]] = []
    ids: set[str] = set()
    for item in placements:
        sprite_id = item["id"]
        if sprite_id in ids:
            raise ValueError(f"nomes produzem id duplicado na atlas: {sprite_id}")
        ids.add(sprite_id)
        sprite_image: Image.Image = item.pop("image")
        atlas.alpha_composite(sprite_image, (item["x"], item["y"]))
        manifest_sprites.append(item)

    assets_dir = root / "assets"
    metadata_dir = root / "metadata"
    if assets_dir.is_symlink() or metadata_dir.is_symlink():
        raise ValueError("as pastas assets/ e metadata/ não podem ser links simbólicos")
    assets_dir.mkdir(parents=True, exist_ok=True)
    metadata_dir.mkdir(parents=True, exist_ok=True)
    texture_path = assets_dir / "atlas.png"
    manifest_path = metadata_dir / "sprite-atlas.json"
    if texture_path.is_symlink() or manifest_path.is_symlink():
        raise ValueError("os arquivos atlas.png e sprite-atlas.json não podem ser links simbólicos")
    atlas.save(texture_path, format="PNG", optimize=True)
    manifest = {
        "format": ATLAS_FORMAT,
        "formatVersion": ATLAS_FORMAT_VERSION,
        "texture": "assets/atlas.png",
        "textureSha256": _sha256(texture_path),
        "width": atlas_width,
        "height": atlas_height,
        "sprites": manifest_sprites,
    }
    _json_write(manifest_path, manifest)
    validation = validate_sprite_atlas(manifest_path, root)
    return {
        "manifest": str(manifest_path),
        "texture": str(texture_path),
        "sprite_count": len(manifest_sprites),
        "dimensions": {"width": atlas_width, "height": atlas_height},
        "validation": validation,
    }


def validate_sprite_atlas(manifest_path: str | Path, package_root: str | Path | None = None) -> dict[str, Any]:
    """Valida manifesto, arquivos, dimensões, hash, limites e colisões de retângulos."""
    manifest_file = Path(manifest_path)
    if not manifest_file.is_file():
        raise FileNotFoundError(f"manifesto não encontrado: {manifest_file}")
    if manifest_file.stat().st_size > 4 * 1024 * 1024:
        raise ValueError("manifesto excede o limite de 4 MiB")
    data = json.loads(manifest_file.read_text(encoding="utf-8"))
    if not isinstance(data, dict) or data.get("format") != ATLAS_FORMAT:
        raise ValueError(f"format deve ser '{ATLAS_FORMAT}'")
    version = data.get("formatVersion")
    if not isinstance(version, int) or isinstance(version, bool) or version != ATLAS_FORMAT_VERSION:
        raise ValueError(f"formatVersion não suportada: {version}")
    width, height = data.get("width"), data.get("height")
    if not isinstance(width, int) or isinstance(width, bool) or width <= 0:
        raise ValueError("width inválido no manifesto")
    if not isinstance(height, int) or isinstance(height, bool) or height <= 0:
        raise ValueError("height inválido no manifesto")

    texture_rel = data.get("texture")
    if not isinstance(texture_rel, str) or not texture_rel:
        raise ValueError("texture ausente no manifesto")
    texture_path_obj = PurePosixPath(texture_rel)
    if (
        texture_path_obj.is_absolute()
        or not texture_path_obj.parts
        or any(part in {"", ".", ".."} for part in texture_path_obj.parts)
        or "\\" in texture_rel
        or ":" in texture_rel
    ):
        raise ValueError(f"caminho de textura inseguro: {texture_rel}")
    root = Path(package_root) if package_root is not None else (manifest_file.parent.parent if manifest_file.parent.name == "metadata" else manifest_file.parent)
    root_resolved = root.resolve()
    texture_candidate = root_resolved / Path(*texture_path_obj.parts)
    cursor = root_resolved
    for segment in texture_path_obj.parts:
        cursor = cursor / segment
        if cursor.is_symlink():
            raise ValueError("a textura da atlas não pode atravessar links simbólicos")
    texture_path = texture_candidate.resolve()
    if root_resolved not in texture_path.parents:
        raise ValueError("textura escapou da raiz do pacote")
    if not texture_path.is_file():
        raise FileNotFoundError(f"textura da atlas não encontrada ou inválida: {texture_path}")

    with Image.open(texture_path) as opened:
        if opened.width * opened.height > MAX_IMAGE_PIXELS:
            raise ValueError("textura da atlas excede o limite de pixels")
        opened.load()
        texture = opened.convert("RGBA")
    if texture.size != (width, height):
        raise ValueError(f"textura real {texture.width}x{texture.height} diverge do manifesto {width}x{height}")
    expected_texture_hash = data.get("textureSha256")
    actual_texture_hash = _sha256(texture_path)
    if expected_texture_hash is not None:
        if not isinstance(expected_texture_hash, str) or not re.fullmatch(r"[0-9a-fA-F]{64}", expected_texture_hash):
            raise ValueError("textureSha256 inválido no manifesto")
        if expected_texture_hash.lower() != actual_texture_hash:
            raise ValueError("SHA-256 da textura não confere com o manifesto")

    sprites = data.get("sprites")
    if not isinstance(sprites, list) or not sprites:
        raise ValueError("sprites precisa ser uma lista não vazia")
    if len(sprites) > MAX_ATLAS_SPRITES:
        raise ValueError(f"a atlas suporta no máximo {MAX_ATLAS_SPRITES} sprites por manifesto")
    ids: set[str] = set()
    rects: list[tuple[str, int, int, int, int]] = []
    for item in sprites:
        if not isinstance(item, dict):
            raise ValueError("cada sprite precisa ser um objeto")
        sprite_id = item.get("id")
        if not isinstance(sprite_id, str) or not sprite_id.strip() or sprite_id.lower() in ids:
            raise ValueError(f"id vazio ou duplicado na atlas: {sprite_id}")
        ids.add(sprite_id.lower())
        values = [item.get(key) for key in ("x", "y", "width", "height")]
        if any(not isinstance(value, int) or isinstance(value, bool) or value < 0 or value > 0xFFFFFFFF for value in values):
            raise ValueError(f"retângulo inválido no sprite {sprite_id}")
        x, y, sprite_width, sprite_height = values
        if x < 0 or y < 0 or sprite_width <= 0 or sprite_height <= 0:
            raise ValueError(f"retângulo inválido no sprite {sprite_id}")
        if x + sprite_width > width or y + sprite_height > height:
            raise ValueError(f"sprite {sprite_id} ultrapassa os limites da atlas")
        pivot_x, pivot_y = item.get("pivotX"), item.get("pivotY")
        if isinstance(pivot_x, bool) or not isinstance(pivot_x, (int, float)) or not math.isfinite(pivot_x) or not 0.0 <= pivot_x <= 1.0:
            raise ValueError(f"pivotX inválido no sprite {sprite_id}")
        if isinstance(pivot_y, bool) or not isinstance(pivot_y, (int, float)) or not math.isfinite(pivot_y) or not 0.0 <= pivot_y <= 1.0:
            raise ValueError(f"pivotY inválido no sprite {sprite_id}")
        source_hash = item.get("sourceSha256")
        if source_hash is not None and (not isinstance(source_hash, str) or not re.fullmatch(r"[0-9a-fA-F]{64}", source_hash)):
            raise ValueError(f"sourceSha256 inválido no sprite {sprite_id}")
        animation = item.get("animation")
        frame_index = item.get("frameIndex")
        if (animation is None) != (frame_index is None):
            raise ValueError(f"animation e frameIndex precisam ser informados juntos no sprite {sprite_id}")
        if animation is not None:
            if not isinstance(animation, str) or not animation.strip():
                raise ValueError(f"animation inválido no sprite {sprite_id}")
            if not isinstance(frame_index, int) or isinstance(frame_index, bool) or not 0 <= frame_index <= 0xFFFFFFFF:
                raise ValueError(f"frameIndex inválido no sprite {sprite_id}")
        rects.append((sprite_id, x, y, x + sprite_width, y + sprite_height))

    animation_frames: set[tuple[str, int]] = set()
    for item in sprites:
        if item.get("animation") is not None:
            key = (item["animation"].lower(), item["frameIndex"])
            if key in animation_frames:
                raise ValueError(f"frameIndex duplicado na animação {item['animation']}: {item['frameIndex']}")
            animation_frames.add(key)

    for index, left in enumerate(rects):
        for right in rects[index + 1:]:
            overlap = left[1] < right[3] and right[1] < left[3] and left[2] < right[4] and right[2] < left[4]
            if overlap:
                raise ValueError(f"sprites {left[0]} e {right[0]} se sobrepõem")

    return {
        "valid": True,
        "format": ATLAS_FORMAT,
        "format_version": ATLAS_FORMAT_VERSION,
        "texture": str(texture_path),
        "texture_sha256": actual_texture_hash,
        "width": width,
        "height": height,
        "sprites_checked": len(sprites),
        "checks": ["manifesto", "caminho seguro", "dimensões", "SHA-256", "bounds", "pivôs", "sem sobreposição"],
    }



def _rgba_color(value: Any, field: str) -> tuple[int, int, int, int]:
    if isinstance(value, str):
        text = value.strip().removeprefix("#")
        if len(text) not in (6, 8) or not re.fullmatch(r"[0-9a-fA-F]+", text):
            raise ValueError(f"{field} precisa usar #RRGGBB ou #RRGGBBAA")
        channels = [int(text[index:index + 2], 16) for index in range(0, len(text), 2)]
        return tuple(channels + ([255] if len(channels) == 3 else []))  # type: ignore[return-value]
    if isinstance(value, (list, tuple)) and len(value) in (3, 4):
        if any(not isinstance(channel, int) or isinstance(channel, bool) or not 0 <= channel <= 255 for channel in value):
            raise ValueError(f"{field} precisa conter canais inteiros entre 0 e 255")
        channels = list(value)
        if len(channels) == 3:
            channels.append(255)
        return tuple(channels)  # type: ignore[return-value]
    raise ValueError(f"{field} inválida; use #RRGGBB, #RRGGBBAA ou uma lista RGBA")


def _shape_integer(value: Any, field: str) -> int:
    if not isinstance(value, int) or isinstance(value, bool):
        raise ValueError(f"{field} precisa ser inteiro")
    if abs(value) > 2_147_483_647:
        raise ValueError(f"{field} excede o intervalo suportado")
    return value


def _draw_shape_layer(canvas: Image.Image, layer: dict[str, Any], index: int) -> dict[str, Any]:
    shape = str(layer.get("shape", "")).strip().lower()
    if shape not in {"rectangle", "ellipse", "polygon", "line"}:
        raise ValueError(f"forma desconhecida na camada {index}: {shape}")
    draw = ImageDraw.Draw(canvas, "RGBA")
    fill = _rgba_color(layer.get("fill", layer.get("color", "#ffffff")), f"fill da camada {index}")
    outline_value = layer.get("outline")
    outline = _rgba_color(outline_value, f"outline da camada {index}") if outline_value is not None else None
    outline_width = _shape_integer(layer.get("outlineWidth", 1), f"outlineWidth da camada {index}")
    if outline_width < 1 or outline_width > 128:
        raise ValueError(f"outlineWidth fora do intervalo na camada {index}")

    if shape in {"rectangle", "ellipse"}:
        x = _shape_integer(layer.get("x", 0), f"x da camada {index}")
        y = _shape_integer(layer.get("y", 0), f"y da camada {index}")
        width = _shape_integer(layer.get("width"), f"width da camada {index}")
        height = _shape_integer(layer.get("height"), f"height da camada {index}")
        if width < 1 or height < 1:
            raise ValueError(f"dimensões da forma inválidas na camada {index}")
        bounds = (x, y, x + width - 1, y + height - 1)
        if shape == "rectangle":
            draw.rectangle(bounds, fill=fill, outline=outline, width=outline_width)
        else:
            draw.ellipse(bounds, fill=fill, outline=outline, width=outline_width)
        return {"type": shape, "bounds": list(bounds), "fill": list(fill), "outline": list(outline) if outline else None}

    points_value = layer.get("points")
    if not isinstance(points_value, list) or len(points_value) < (3 if shape == "polygon" else 2):
        raise ValueError(f"a forma {shape} precisa de pontos suficientes na camada {index}")
    points: list[tuple[int, int]] = []
    for point_index, point in enumerate(points_value):
        if not isinstance(point, (list, tuple)) or len(point) != 2:
            raise ValueError(f"ponto {point_index} inválido na camada {index}")
        points.append((
            _shape_integer(point[0], f"ponto X da camada {index}"),
            _shape_integer(point[1], f"ponto Y da camada {index}"),
        ))
    if shape == "polygon":
        draw.polygon(points, fill=fill)
        if outline is not None:
            draw.line(points + [points[0]], fill=outline, width=outline_width, joint="curve")
    else:
        draw.line(points, fill=fill, width=outline_width, joint="curve")
    return {"type": shape, "points": [list(point) for point in points], "fill": list(fill), "outline": list(outline) if outline else None}


def compose_sprite(recipe_path: str | Path, output_path: str | Path) -> dict[str, Any]:
    """Cria sprite por camadas de imagem e primitivas vetoriais rasterizadas.

    Camadas de imagem aceitam image, x/y, scale, scaleX/scaleY, rotation,
    flipX/flipY e opacity. Formas aceitam rectangle, ellipse, polygon ou line.
    O redimensionamento usa nearest para preservar pixel art.
    """
    recipe_file = Path(recipe_path)
    if recipe_file.is_symlink():
        raise ValueError("a receita de composição não pode ser link simbólico")
    if not recipe_file.is_file():
        raise FileNotFoundError(f"receita de composição não encontrada: {recipe_file}")
    recipe = json.loads(recipe_file.read_text(encoding="utf-8"))
    if not isinstance(recipe, dict) or recipe.get("format") != "ugee-sprite-composition":
        raise ValueError("receita precisa usar format='ugee-sprite-composition'")
    width, height = recipe.get("width"), recipe.get("height")
    if not isinstance(width, int) or isinstance(width, bool) or width < 1:
        raise ValueError("width inválido na receita")
    if not isinstance(height, int) or isinstance(height, bool) or height < 1:
        raise ValueError("height inválido na receita")
    if width * height > MAX_IMAGE_PIXELS:
        raise ValueError("canvas excede o limite de pixels")
    layers = recipe.get("layers")
    if not isinstance(layers, list) or not layers or len(layers) > 2048:
        raise ValueError("layers precisa ser uma lista não vazia com no máximo 2048 camadas")
    background = _rgba_color(recipe.get("background", [0, 0, 0, 0]), "background")

    recipe_root = recipe_file.parent.resolve()
    canvas = Image.new("RGBA", (width, height), background)
    layer_reports: list[dict[str, Any]] = []
    source_paths: set[Path] = set()
    for index, layer in enumerate(layers):
        if not isinstance(layer, dict):
            raise ValueError(f"camada {index} precisa ser um objeto")
        if "shape" in layer:
            report = _draw_shape_layer(canvas, layer, index)
            layer_reports.append(report)
            continue
        if not isinstance(layer.get("image"), str):
            raise ValueError(f"camada {index} precisa indicar image ou shape")
        unresolved_path = recipe_root / layer["image"]
        if unresolved_path.is_symlink():
            raise ValueError(f"imagem da camada não pode ser link simbólico: {layer['image']}")
        source_path = unresolved_path.resolve()
        if recipe_root not in source_path.parents or not source_path.is_file():
            raise ValueError(f"imagem da camada inválida ou fora da pasta da receita: {layer['image']}")
        source_paths.add(source_path)
        with Image.open(source_path) as opened:
            if opened.width * opened.height > MAX_IMAGE_PIXELS:
                raise ValueError(f"imagem da camada excede o limite de pixels: {layer['image']}")
            opened.load()
            layer_image = ImageOps.exif_transpose(opened).convert("RGBA")
        scale_x = float(layer.get("scaleX", layer.get("scale", 1.0)))
        scale_y = float(layer.get("scaleY", layer.get("scale", 1.0)))
        rotation = float(layer.get("rotation", 0.0))
        opacity = _shape_integer(layer.get("opacity", 255), f"opacity da camada {index}")
        if not (math.isfinite(scale_x) and math.isfinite(scale_y) and 0.05 <= scale_x <= 16.0 and 0.05 <= scale_y <= 16.0):
            raise ValueError(f"escala inválida na camada {index}")
        if not math.isfinite(rotation) or not -3600.0 <= rotation <= 3600.0:
            raise ValueError(f"rotação inválida na camada {index}")
        if not 0 <= opacity <= 255:
            raise ValueError(f"opacidade inválida na camada {index}")
        target_size = (max(1, round(layer_image.width * scale_x)), max(1, round(layer_image.height * scale_y)))
        if target_size[0] * target_size[1] > MAX_IMAGE_PIXELS:
            raise ValueError(f"camada {index} excede o limite de pixels após escala")
        if target_size != layer_image.size:
            layer_image = layer_image.resize(target_size, Image.Resampling.NEAREST)
        if layer.get("flipX", False):
            layer_image = ImageOps.mirror(layer_image)
        if layer.get("flipY", False):
            layer_image = ImageOps.flip(layer_image)
        if rotation % 360.0:
            layer_image = layer_image.rotate(-rotation, resample=Image.Resampling.NEAREST, expand=True)
        if layer_image.width * layer_image.height > MAX_IMAGE_PIXELS:
            raise ValueError(f"camada {index} excede o limite de pixels após rotação")
        if opacity < 255:
            alpha = layer_image.getchannel("A").point(lambda value: value * opacity // 255)
            layer_image.putalpha(alpha)
        x = _shape_integer(layer.get("x", 0), f"x da camada {index}")
        y = _shape_integer(layer.get("y", 0), f"y da camada {index}")
        canvas.alpha_composite(layer_image, (x, y))
        layer_reports.append({
            "type": "image",
            "image": layer["image"],
            "sha256": _sha256(source_path),
            "x": x,
            "y": y,
            "width": layer_image.width,
            "height": layer_image.height,
            "scale_x": scale_x,
            "scale_y": scale_y,
            "rotation": rotation,
            "opacity": opacity,
        })

    destination = Path(output_path)
    destination.parent.mkdir(parents=True, exist_ok=True)
    if destination.is_symlink():
        raise ValueError("o arquivo de saída não pode ser link simbólico")
    if destination.resolve() == recipe_file.resolve() or destination.resolve() in source_paths:
        raise ValueError("o arquivo de saída não pode substituir a receita nem uma imagem de origem")
    canvas.save(destination, format="PNG", optimize=True)
    return {
        "format": "ugee-sprite-composition-report",
        "output": str(destination),
        "sha256": _sha256(destination),
        "dimensions": {"width": width, "height": height},
        "layers_composed": len(layer_reports),
        "layers": layer_reports,
    }


def compare_sprite_images(reference_path: str | Path, candidate_path: str | Path) -> dict[str, Any]:
    """Compara uma saída com a referência; redimensiona a cópia para avaliação na mesma escala."""
    reference, reference_source = _load_image(reference_path)
    candidate, candidate_source = _load_image(candidate_path)
    original_size_match = reference.size == candidate.size
    aligned = candidate if original_size_match else candidate.resize(reference.size, Image.Resampling.LANCZOS)
    psnr_value = psnr(reference, aligned)
    identical_after_alignment = math.isinf(psnr_value)
    return {
        "reference": str(reference_source),
        "candidate": str(candidate_source),
        "reference_dimensions": {"width": reference.width, "height": reference.height},
        "candidate_dimensions": {"width": candidate.width, "height": candidate.height},
        "same_dimensions": original_size_match,
        "comparison_dimensions": {"width": reference.width, "height": reference.height},
        "psnr_db": None if identical_after_alignment else psnr_value,
        "identical_after_alignment": identical_after_alignment,
        "ssim_global": ssim_global(reference, aligned),
        "interpretation": "métricas de triagem; a aprovação artística exige inspeção visual humana",
    }
