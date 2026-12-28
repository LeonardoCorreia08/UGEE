"""Compositor de prova de conceito para frames do Enduro (Atari 2600).

Este módulo recebe um frame real capturado do emulador e substitui o cenário
por uma camada remasterizada, reaplicando os monopostos F1 nas posições
estimadas a partir das cores/silhuetas do frame original. É a etapa de
composição por frame que poderá ser ligada ao callback de vídeo do host
Libretro; isoladamente, ainda não captura frames em tempo real do RetroArch.

Dependências: Pillow e NumPy (já usadas pelo pacote de IA do UGEE).
"""
from __future__ import annotations

from dataclasses import dataclass, asdict
from pathlib import Path
from typing import Any

import numpy as np
from PIL import Image, ImageDraw, ImageFont, ImageFilter


@dataclass(frozen=True)
class DetectedCar:
    role: str
    sprite: str
    color_rgb: tuple[int, int, int]
    bbox: tuple[int, int, int, int]
    area: int
    center: tuple[float, float]
    distance: str

    def to_dict(self) -> dict[str, Any]:
        return asdict(self)


# Paleta observada na captura real 4x-nearest do Enduro PAL-M. As máscaras
# usam as cores centrais dos sprites do Atari, não os pixels da pista/HUD.
_CAR_MASKS: tuple[dict[str, Any], ...] = (
    {
        "role": "player",
        "sprite": "car-player-blue.png",
        "color": (186, 186, 185),
        "min_area": 80,
        "width": (12, 24),
        "height": (7, 16),
        "distance": "near",
    },
    {
        "role": "rival-yellow",
        "sprite": "car-rival-yellow.png",
        "color": (153, 153, 32),
        "min_area": 80,
        "width": (12, 24),
        "height": (7, 16),
        "distance": "near",
    },
    {
        "role": "rival-green",
        "sprite": "car-rival-green.png",
        "color": (126, 136, 51),
        "min_area": 12,
        "width": (4, 13),
        "height": (2, 9),
        "distance": "mid",
    },
    {
        "role": "rival-silver",
        "sprite": "car-rival-silver.png",
        "color": (153, 123, 45),
        "min_area": 3,
        "width": (2, 8),
        "height": (2, 7),
        "distance": "far",
    },
    {
        "role": "rival-red",
        "sprite": "car-rival-red.png",
        "color": (177, 59, 152),
        "min_area": 3,
        "width": (2, 8),
        "height": (1, 6),
        "distance": "far",
    },
)


def _components(mask: np.ndarray) -> list[tuple[int, int, int, int, int]]:
    """Retorna componentes 8-conexos como (x0,y0,x1,y1,area), sem OpenCV."""
    ys, xs = np.nonzero(mask)
    remaining = set((int(y) * mask.shape[1] + int(x)) for y, x in zip(ys, xs))
    height, width = mask.shape
    result: list[tuple[int, int, int, int, int]] = []
    while remaining:
        seed = remaining.pop()
        stack = [seed]
        min_x = max_x = seed % width
        min_y = max_y = seed // width
        area = 0
        while stack:
            value = stack.pop()
            x, y = value % width, value // width
            area += 1
            min_x = min(min_x, x)
            max_x = max(max_x, x)
            min_y = min(min_y, y)
            max_y = max(max_y, y)
            for dy in (-1, 0, 1):
                ny = y + dy
                if ny < 0 or ny >= height:
                    continue
                for dx in (-1, 0, 1):
                    if dx == 0 and dy == 0:
                        continue
                    nx = x + dx
                    if nx < 0 or nx >= width:
                        continue
                    neighbor = ny * width + nx
                    if neighbor in remaining:
                        remaining.remove(neighbor)
                        stack.append(neighbor)
        result.append((min_x, min_y, max_x + 1, max_y + 1, area))
    return result


def _analysis_frame(frame: Image.Image) -> Image.Image:
    """Normaliza a imagem para a resolução nativa observada do Atari (160 px)."""
    rgb = frame.convert("RGB")
    if rgb.width > 320:
        target_height = max(1, round(rgb.height * 160 / rgb.width))
        return rgb.resize((160, target_height), Image.Resampling.NEAREST)
    return rgb


def detect_enduro_cars(frame: Image.Image) -> list[DetectedCar]:
    """Detecta veículos usando as cores nativas do frame original do Enduro.

    A região do HUD é excluída. A detecção não adivinha posições fora das
    silhuetas reconhecidas; componentes de pista e postes são rejeitados por
    área e proporção.
    """
    analysis = _analysis_frame(frame)
    rgb = np.asarray(analysis, dtype=np.uint8)
    h, w, _ = rgb.shape
    gameplay_end = int(h * 0.87)
    pixels = rgb[:gameplay_end]
    detected: list[DetectedCar] = []

    for spec in _CAR_MASKS:
        color = np.asarray(spec["color"], dtype=np.uint8)
        mask = np.all(pixels == color, axis=2)
        for x0, y0, x1, y1, area in _components(mask):
            box_w, box_h = x1 - x0, y1 - y0
            min_w, max_w = spec["width"]
            min_h, max_h = spec["height"]
            if area < spec["min_area"] or not (min_w <= box_w <= max_w):
                continue
            if not (min_h <= box_h <= max_h):
                continue
            detected.append(
                DetectedCar(
                    role=spec["role"],
                    sprite=spec["sprite"],
                    color_rgb=tuple(spec["color"]),
                    bbox=(x0, y0, x1, y1),
                    area=area,
                    center=((x0 + x1) / 2, (y0 + y1) / 2),
                    distance=spec["distance"],
                )
            )

    # Se duas máscaras capturarem a mesma região, conserva a maior componente.
    detected.sort(key=lambda car: (car.bbox[1], -car.area))
    unique: list[DetectedCar] = []
    for car in detected:
        x0, y0, x1, y1 = car.bbox
        overlaps = False
        for prior in unique:
            a0, b0, a1, b1 = prior.bbox
            intersection = max(0, min(x1, a1) - max(x0, a0)) * max(0, min(y1, b1) - max(y0, b0))
            if intersection > 0.65 * min((x1 - x0) * (y1 - y0), (a1 - a0) * (b1 - b0)):
                overlaps = True
                break
        if not overlaps:
            unique.append(car)
    return unique


def _cover(image: Image.Image, size: tuple[int, int]) -> Image.Image:
    width, height = size
    scale = max(width / image.width, height / image.height)
    resized = image.resize(
        (max(width, round(image.width * scale)), max(height, round(image.height * scale))),
        Image.Resampling.LANCZOS,
    )
    left = (resized.width - width) // 2
    top = (resized.height - height) // 2
    return resized.crop((left, top, left + width, top + height)).convert("RGBA")


def _font(size: int, mono: bool = False) -> ImageFont.ImageFont:
    candidates = (
        ["/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf", "C:/Windows/Fonts/consola.ttf"]
        if mono
        else ["/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf", "C:/Windows/Fonts/arial.ttf"]
    )
    for candidate in candidates:
        try:
            return ImageFont.truetype(candidate, size)
        except OSError:
            continue
    return ImageFont.load_default()


def _extract_dark_glyphs(frame: Image.Image, box: tuple[int, int, int, int]) -> Image.Image:
    crop = frame.convert("RGB").crop(box)
    arr = np.asarray(crop, dtype=np.uint8)
    dark = np.max(arr, axis=2) < 42
    alpha = Image.fromarray((dark.astype(np.uint8) * 255), mode="L")
    glyph = Image.new("RGBA", crop.size, (255, 187, 70, 0))
    glyph.putalpha(alpha)
    bbox = alpha.getbbox()
    return glyph.crop(bbox) if bbox else glyph


def _make_hud(frame: Image.Image, width: int, height: int) -> Image.Image:
    hud = Image.new("RGBA", (width, height), (9, 13, 24, 255))
    draw = ImageDraw.Draw(hud)
    accent = (247, 92, 45, 255)
    gold = (255, 188, 72, 255)
    draw.rectangle((0, 0, width - 1, height - 1), outline=accent, width=max(2, width // 220))
    draw.rectangle((0, 0, width - 1, 8), fill=(119, 21, 28, 255))
    draw.line((0, 12, width, 12), fill=accent, width=2)

    panel_gap = max(8, width // 90)
    left = width // 2
    draw.rounded_rectangle((12, 20, left - panel_gap, height - 10), radius=8, fill=(22, 23, 31, 255), outline=(181, 65, 39, 255), width=2)
    draw.rounded_rectangle((left + panel_gap, 20, width - 12, height - 10), radius=8, fill=(22, 23, 31, 255), outline=(181, 65, 39, 255), width=2)

    label_font = _font(max(10, height // 9))
    draw.text((24, 25), "SCORE", font=label_font, fill=(245, 245, 240, 255))
    draw.text((left + panel_gap + 12, 25), "GEAR", font=label_font, fill=(245, 245, 240, 255))

    # Transfere os dígitos e o indicador de marcha do frame verdadeiro. A
    # geometria do HUD é nova, mas os valores permanecem os que o jogo mostrou.
    score_glyphs = _extract_dark_glyphs(frame, (250, 804, min(frame.width, 422), min(frame.height, 846)))
    if score_glyphs.width and score_glyphs.height:
        score_width = min(left - 54, int(width * 0.28))
        score_height = max(12, round(score_glyphs.height * score_width / score_glyphs.width))
        score_glyphs = score_glyphs.resize((score_width, score_height), Image.Resampling.NEAREST)
        hud.alpha_composite(score_glyphs, (24, max(38, height - score_height - 17)))

    gear_glyphs = _extract_dark_glyphs(frame, (286, 858, min(frame.width, 326), min(frame.height, 907)))
    if gear_glyphs.width and gear_glyphs.height:
        gear_width = max(14, min(width // 14, left // 4))
        gear_height = max(20, round(gear_glyphs.height * gear_width / gear_glyphs.width))
        gear_glyphs = gear_glyphs.resize((gear_width, gear_height), Image.Resampling.NEAREST)
        hud.alpha_composite(gear_glyphs, (left + panel_gap + 18, max(38, height - gear_height - 16)))

    return hud


def compose_enduro_evolution_frame(
    source_frame: str | Path | Image.Image,
    assets_root: str | Path,
    output_path: str | Path | None = None,
    output_width: int = 640,
) -> tuple[Image.Image, dict[str, Any]]:
    """Compõe um frame nativo do Enduro em uma imagem remasterizada HD.

    O input pode ser tanto a captura F8 ampliada quanto o frame nativo que um
    host Libretro receberia pelo callback de vídeo. A saída padronizada tem
    640 px de largura, preservando a proporção original do frame.
    """
    if isinstance(source_frame, Image.Image):
        raw_frame = source_frame.convert("RGBA").copy()
    else:
        with Image.open(source_frame) as opened:
            raw_frame = opened.convert("RGBA")
    root = Path(assets_root)
    sprites_dir = root / "sprites"
    environment_path = root / "layers" / "environment" / "enduro-track-background.png"
    if not environment_path.is_file():
        raise FileNotFoundError(f"Camada de pista não encontrada: {environment_path}")

    analysis = _analysis_frame(raw_frame)
    output_height = max(1, round(output_width * raw_frame.height / raw_frame.width))
    scale_x = output_width / analysis.width
    scale_y = output_height / analysis.height
    hud_height = max(92, round(output_height * 0.132))
    scene_height = output_height - hud_height
    scene = _cover(Image.open(environment_path), (output_width, scene_height))
    detected = detect_enduro_cars(raw_frame)

    # Desenha sombras e veículos em ordem de profundidade: os mais distantes
    # primeiro, os mais próximos por último. As coordenadas são calculadas na
    # resolução nativa e escaladas para o target HD.
    for car in sorted(detected, key=lambda item: item.center[1]):
        sprite_path = sprites_dir / car.sprite
        if not sprite_path.is_file():
            raise FileNotFoundError(f"Sprite obrigatório não encontrado: {sprite_path}")
        sprite = Image.open(sprite_path).convert("RGBA")
        x0, y0, x1, y1 = car.bbox
        source_box_width = (x1 - x0) * scale_x
        target_width = max(42, round(source_box_width * 2.25))
        if car.distance == "near":
            target_width = max(142, target_width)
        elif car.distance == "mid":
            target_width = max(82, target_width)
        else:
            target_width = max(48, target_width)
        target_width = min(target_width, round(output_width * 0.38))
        target_height = max(24, round(sprite.height * target_width / sprite.width))
        sprite = sprite.resize((target_width, target_height), Image.Resampling.LANCZOS)

        center_x = round(car.center[0] * scale_x)
        bottom_y = min(scene_height - 6, round(y1 * scale_y + max(6, source_box_width * 0.20)))
        left = max(0, min(output_width - target_width, center_x - target_width // 2))
        top = max(0, bottom_y - target_height)

        shadow = Image.new("RGBA", (target_width, max(10, target_height // 5)), (0, 0, 0, 0))
        shadow_draw = ImageDraw.Draw(shadow)
        shadow_draw.ellipse((target_width * 0.13, 2, target_width * 0.87, shadow.height - 1), fill=(0, 0, 0, 105))
        shadow = shadow.filter(ImageFilter.GaussianBlur(max(2, target_width // 45)))
        scene.alpha_composite(shadow, (left, min(scene_height - shadow.height, bottom_y - shadow.height // 2)))
        scene.alpha_composite(sprite, (left, top))

    # O callback nativo entrega a resolução baixa; o placar é mantido fiel ao
    # frame recebendo a mesma escala Nearest usada para apresentar o original.
    hud_source = raw_frame.resize((output_width, output_height), Image.Resampling.NEAREST)
    hud = _make_hud(hud_source, output_width, hud_height)
    output = Image.new("RGBA", (output_width, output_height), (0, 0, 0, 255))
    output.alpha_composite(scene, (0, 0))
    output.alpha_composite(hud, (0, scene_height))

    report = {
        "profile": "evolution",
        "game": "enduro",
        "platform": "atari2600",
        "sourceFrameSize": list(raw_frame.size),
        "analysisFrameSize": list(analysis.size),
        "outputFrameSize": list(output.size),
        "sceneSource": str(environment_path),
        "detectedCars": [car.to_dict() for car in detected],
        "renderedCars": len(detected),
        "compositionMode": "captured_frame_proof_of_concept",
        "realtime": False,
        "notes": [
            "O frame de origem é uma captura F8 real ou pode ser um frame nativo 160 px do callback Libretro.",
            "A composição substitui o cenário e redesenha as silhuetas reconhecidas com sprites F1.",
            "O módulo ainda não está conectado ao loop contínuo de vídeo do Stella/RetroArch.",
        ],
    }
    if output_path is not None:
        path = Path(output_path)
        path.parent.mkdir(parents=True, exist_ok=True)
        output.convert("RGB").save(path, quality=95)
    return output, report
