"""Orquestrador backend de remasterização HD do UGEE.

A interface apenas solicita um perfil e um jogo. Este módulo analisa os recursos
existentes, monta automaticamente os prompts, chama o provedor de imagem
configurado quando necessário, valida os assets e gera um pacote .ugeehd.

O formato do pacote é mantido compatível com crates/ugee-packages (UGEEHD01).
"""
from __future__ import annotations

import gzip
import hashlib
import json
import os
import re
import shlex
import shutil
import struct
import subprocess
import time
import base64
import uuid
import zlib
from dataclasses import dataclass
from pathlib import Path, PurePosixPath
from typing import Any, Callable
from urllib.error import HTTPError, URLError
from urllib.request import Request, urlopen

from PIL import Image

from .sprite_pipeline import (
    SPRITE_GENERATION_PROMPT_VERSION,
    build_sprite_atlas,
    build_sprite_generation_prompt,
    remove_background_color,
    validate_sprite_atlas,
)

PACKAGE_MAGIC = b"UGEEHD01"
PACKAGE_FORMAT = "ugee-hd-package"
PACKAGE_FORMAT_VERSION = 1
MAX_ASSETS = 100_000
MAX_ASSET_BYTES = 4 * 1024 * 1024 * 1024
MAX_PACKAGE_BYTES = 32 * 1024 * 1024 * 1024
MAX_MANIFEST_BYTES = 16 * 1024 * 1024
JOB_ID_PATTERN = re.compile(r"^[A-Za-z0-9_-]{8,80}$")


@dataclass(frozen=True)
class RemasterAssetPlan:
    asset_name: str
    asset_kind: str
    view: str
    sprite_count: int
    width: int
    height: int
    reference_description: str
    requirements: tuple[str, ...] = ()


def _slug(value: str) -> str:
    import unicodedata

    normalized = unicodedata.normalize("NFKD", value)
    plain = normalized.encode("ascii", "ignore").decode("ascii").lower()
    return re.sub(r"[^a-z0-9]+", "-", plain).strip("-") or "game"


def _sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def _safe_write_json(path: Path, value: dict[str, Any]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    temporary = path.with_suffix(path.suffix + ".tmp")
    temporary.write_text(json.dumps(value, ensure_ascii=False, indent=2), encoding="utf-8")
    temporary.replace(path)


def _set_status(path: Path, job_id: str, state: str, progress: int, message: str,
                **extra: Any) -> None:
    record = {
        "jobId": job_id,
        "state": state,
        "progress": max(0, min(100, int(progress))),
        "message": message,
        "updatedAt": int(time.time()),
        **extra,
    }
    _safe_write_json(path, record)


def build_remaster_asset_plan(game_title: str, platform: str, profile: str) -> list[dict[str, Any]]:
    """Monta as instruções por categoria; nenhuma pessoa precisa escrever prompts."""
    normalized = _slug(profile).replace("-", "_")
    if normalized not in {"evolution", "evolucao", "evolucao_ia"}:
        raise ValueError("A geração automática de novos sprites está disponível somente em Evolução IA")

    game_key = _slug(game_title)
    platform_key = _slug(platform)
    if game_key.startswith("enduro") and platform_key in {"atari-2600", "atari2600"}:
        plans = [
            RemasterAssetPlan(
                "enduro-formula-cars", "vehicle", "rear_3_4", 5, 2048, 1024,
                "Cinco monopostos clássicos de Fórmula 1 em vista traseira de três quartos, "
                "azul para o jogador e amarelo, vermelho, verde e prata para os adversários.",
                ("Rodas expostas e pneus largos; cockpit aberto com piloto e capacete.",
                 "Aerofólio dianteiro e traseiro, suspensão aparente e chassi baixo.",
                 "Manter câmera, proporções, escala aparente e contorno idênticos entre variantes.",
                 "Não desenhar carros de rua, sedãs, hatchbacks ou carros esportivos fechados."),
            ),
            RemasterAssetPlan(
                "enduro-roadside-scenery", "scenery", "match_reference", 7, 2048, 1024,
                "Sete sprites independentes de elementos laterais de uma pista de corrida: "
                "balizadores, placa vazia, pedras, arbustos, árvores e árvore com neve.",
                ("Transparência RGBA real; cada elemento totalmente separado.",
                 "Não incluir pista completa, HUD, texto ou carros nesta folha."),
            ),
            RemasterAssetPlan(
                "enduro-hud-panel", "interface", "front", 1, 1536, 384,
                "Painel HUD de corrida retrô, sem números variáveis: caixas de pontuação, "
                "velocidade e estágio com espaço para texto dinâmico.",
                ("Separar o fundo visual do conteúdo numérico dinâmico.",
                 "Não inventar marcas registradas ou textos ilegíveis."),
            ),
            RemasterAssetPlan(
                "enduro-landscape-layers", "background", "match_reference", 1, 1920, 1080,
                "Camadas de paisagem de corrida em pixel art HD: céu e nuvens, montanhas "
                "distantes, campos verdes e árvores laterais, sem pista e sem veículos.",
                ("Composição em camadas separáveis para paralaxe.",
                 "Não incorporar o HUD ou os carros à paisagem."),
            ),
        ]
    else:
        plans = [
            RemasterAssetPlan(
                f"{game_key}-hd-sprite-sheet", "sprite", "match_reference", 1, 2048, 2048,
                f"Sprites remasterizados do jogo {game_title} para {platform}, preservando "
                "silhuetas, paleta, orientação, proporções e linguagem visual reconhecíveis.",
                ("Entregar assets utilizáveis em runtime, não uma captura de tela ou pôster.",
                 "Usar transparência real e separar elementos por células consistentes."),
            )
        ]

    output: list[dict[str, Any]] = []
    for item in plans:
        prompt = build_sprite_generation_prompt(
            game_title,
            platform,
            item.asset_name,
            asset_kind=item.asset_kind,
            profile=profile,
            view=item.view,
            sprite_count=item.sprite_count,
            width=item.width,
            height=item.height,
            reference_description=item.reference_description,
            requirements=list(item.requirements),
        )
        output.append({
            "assetName": item.asset_name,
            "assetKind": item.asset_kind,
            "view": item.view,
            "spriteCount": item.sprite_count,
            "width": item.width,
            "height": item.height,
            "prompt": prompt,
        })
    return output


def _generator_command() -> list[str] | None:
    raw = os.environ.get("UGEE_IMAGE_GENERATOR_COMMAND", "").strip()
    if not raw:
        return None
    # Sem shell=True: evita expansão de comandos, pipes e redirecionamentos.
    if os.name != "nt":
        return shlex.split(raw)
    # Windows shlex(posix=False) retains quotes; subprocess escapes them again.
    import ctypes
    from ctypes import wintypes
    shell32 = ctypes.WinDLL("shell32", use_last_error=True)
    kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
    shell32.CommandLineToArgvW.argtypes = [wintypes.LPCWSTR, ctypes.POINTER(ctypes.c_int)]
    shell32.CommandLineToArgvW.restype = ctypes.POINTER(wintypes.LPWSTR)
    kernel32.LocalFree.argtypes = [ctypes.c_void_p]
    kernel32.LocalFree.restype = ctypes.c_void_p
    count = ctypes.c_int()
    argv = shell32.CommandLineToArgvW(raw, ctypes.byref(count))
    if not argv:
        raise ctypes.WinError(ctypes.get_last_error())
    try:
        return [argv[i] for i in range(count.value)]
    finally:
        kernel32.LocalFree(ctypes.cast(argv, ctypes.c_void_p))


def _find_reference_image(workspace_root: Path, game_id: str) -> Path | None:
    screenshot_root = workspace_root / "RetroArch" / "screenshots"
    if not screenshot_root.is_dir():
        return None
    candidates = [
        path for path in screenshot_root.iterdir()
        if path.is_file()
        and path.suffix.lower() in {".png", ".jpg", ".jpeg", ".webp"}
        and game_id.casefold() in path.stem.casefold()
    ]
    return max(candidates, key=lambda path: path.stat().st_mtime_ns) if candidates else None


def _generate_with_gemini(api_key: str, request: dict[str, Any], output_path: Path,
                           reference_image: Path | None = None) -> None:
    """Geração nativa de imagem Gemini (Nano Banana 3) sem SDK adicional."""
    model = os.environ.get("UGEE_GEMINI_IMAGE_MODEL", "gemini-nano-banana-3").strip()
    if not model:
        raise RuntimeError("UGEE_GEMINI_IMAGE_MODEL não pode ficar vazio")
    asset_kind = str(request.get("assetKind", "sprite")).lower()
    is_background = asset_kind == "background"
    response_format = {
        "type": "image",
        "background": "opaque" if is_background else "transparent",
        "mime_type": "image/png",
        "aspect_ratio": "2:3" if is_background else "16:9",
        "image_size": os.environ.get("UGEE_GEMINI_IMAGE_SIZE", "2K"),
    }
    parts: list[dict[str, Any]] = [{"type": "text", "text": str(request["prompt"])}]
    if reference_image is not None and reference_image.is_file():
        mime = "image/png"
        if reference_image.suffix.lower() in {".jpg", ".jpeg"}:
            mime = "image/jpeg"
        elif reference_image.suffix.lower() == ".webp":
            mime = "image/webp"
        parts.append({
            "type": "image",
            "mime_type": mime,
            "data": base64.b64encode(reference_image.read_bytes()).decode("ascii"),
        })
    payload = json.dumps({
        "model": model,
        "input": parts,
        "response_format": response_format,
    }, ensure_ascii=False).encode("utf-8")
    endpoint = "https://generativelanguage.googleapis.com/v1beta/interactions"
    http_request = Request(
        endpoint,
        data=payload,
        headers={
            "x-goog-api-key": api_key,
            "Content-Type": "application/json",
            "Api-Revision": "2026-05-20",
        },
        method="POST",
    )
    try:
        with urlopen(http_request, timeout=1800) as response:
            response_data = json.loads(response.read().decode("utf-8"))
    except HTTPError as error:
        try:
            body = json.loads(error.read().decode("utf-8"))
            message = body.get("error", {}).get("message", "resposta sem detalhes")
        except Exception:
            message = "resposta de erro não pôde ser interpretada"
        raise RuntimeError(f"Gemini Image API HTTP {error.code}: {message}") from error
    except URLError as error:
        raise RuntimeError(f"não foi possível conectar ao Gemini Image API: {error.reason}") from error
    image_block = response_data.get("output_image") or {}
    encoded = image_block.get("data")
    if not isinstance(encoded, str) or not encoded:
        # Algumas respostas podem não expor o convenience field; procurar o último bloco image.
        for step in reversed(response_data.get("steps", [])):
            for content in reversed(step.get("content", [])):
                if content.get("type") == "image" and content.get("data"):
                    encoded = content["data"]
                    break
            if encoded:
                break
    if not isinstance(encoded, str) or not encoded:
        raise RuntimeError("Gemini concluiu a interação sem retornar um bloco de imagem")
    try:
        image_bytes = base64.b64decode(encoded, validate=True)
    except Exception as error:
        raise RuntimeError("Gemini retornou dados de imagem base64 inválidos") from error
    output_path.parent.mkdir(parents=True, exist_ok=True)
    output_path.write_bytes(image_bytes)
    try:
        with Image.open(output_path) as image:
            image.verify()
    except Exception as error:
        output_path.unlink(missing_ok=True)
        raise RuntimeError(f"Gemini retornou uma imagem inválida: {error}") from error


def _generate_with_provider(command: list[str], request: dict[str, Any], output_path: Path) -> None:
    output_path.parent.mkdir(parents=True, exist_ok=True)
    request = {**request, "outputPath": str(output_path.resolve()), "outputFormat": "png"}
    try:
        result = subprocess.run(
            command,
            input=json.dumps(request, ensure_ascii=False),
            text=True,
            capture_output=True,
            timeout=1800,
            check=False,
        )
    except subprocess.TimeoutExpired as error:
        raise RuntimeError(f"provedor de imagens excedeu 30 minutos: {error}") from error
    except OSError as error:
        raise RuntimeError(f"não foi possível iniciar o provedor de imagens: {error}") from error
    if result.returncode != 0:
        detail = (result.stderr or result.stdout or "sem detalhes")[-2400:]
        raise RuntimeError(f"provedor de imagens retornou {result.returncode}: {detail}")
    if not output_path.is_file() or output_path.stat().st_size == 0:
        raise RuntimeError("provedor terminou sem criar o PNG solicitado")
    try:
        with Image.open(output_path) as image:
            image.verify()
    except Exception as error:
        raise RuntimeError(f"provedor gerou um PNG inválido: {error}") from error


def _validate_enduro_asset_source(source: Path, visual_profile: str = "evolution") -> dict[str, Any]:
    manifest_path = source / "metadata" / "sprite-atlas.json"
    atlas_root = source
    report = validate_sprite_atlas(manifest_path, atlas_root)
    if not report.get("valid"):
        raise ValueError("atlas Enduro inválida: " + json.dumps(report, ensure_ascii=False))

    roles_path = source / "metadata" / "sprite-roles.json"
    roles = json.loads(roles_path.read_text(encoding="utf-8"))
    if roles.get("renderingIntent", {}).get("vehicleStyle") != "open-wheel-formula-racing":
        raise ValueError("os veículos do Enduro não estão marcados como monopostos de Fórmula 1")
    if roles.get("visualProfile") != visual_profile:
        raise ValueError(
            f"pacote de assets pertence ao perfil {roles.get('visualProfile')!r}, "
            f"não a {visual_profile!r}"
        )

    expected = {
        "car-player-blue", "car-rival-green", "car-rival-red", "car-rival-silver", "car-rival-yellow",
        "roadside-bollard", "roadside-sign", "roadside-rocks", "scenery-bush",
        "scenery-evergreen", "scenery-oak", "weather-snow-evergreen",
    }
    actual = {item.get("id") for item in json.loads(manifest_path.read_text(encoding="utf-8"))["sprites"]}
    if not expected.issubset(actual):
        raise ValueError(f"atlas Enduro sem sprites obrigatórios: {sorted(expected - actual)}")

    sprite_reports: dict[str, Any] = {}
    for sprite_id in sorted(expected):
        path = source / "sprites" / f"{sprite_id}.png"
        if not path.is_file():
            raise FileNotFoundError(f"sprite não encontrado: {path}")
        with Image.open(path) as opened:
            image = opened.convert("RGBA")
            if image.width < 16 or image.height < 16:
                raise ValueError(f"sprite muito pequeno: {sprite_id}")
            alpha = image.getchannel("A")
            if alpha.getextrema() == (255, 255):
                raise ValueError(f"sprite sem transparência real: {sprite_id}")
            sprite_reports[sprite_id] = {
                "width": image.width,
                "height": image.height,
                "sha256": _sha256(path),
            }

    layer_manifest_path = source / "metadata" / "scene-layers.json"
    layer_manifest = json.loads(layer_manifest_path.read_text(encoding="utf-8"))
    if layer_manifest.get("format") != "ugee-scene-layers":
        raise ValueError("manifesto de camadas do Enduro inválido")
    layer_reports: dict[str, Any] = {}
    for layer in layer_manifest.get("layers", []):
        rel = PurePosixPath(layer.get("path", ""))
        if rel.is_absolute() or ".." in rel.parts or not rel.parts:
            raise ValueError("caminho de camada inseguro")
        path = source.joinpath(*rel.parts)
        if path.is_symlink() or not path.is_file():
            raise FileNotFoundError(f"camada obrigatória ausente: {path}")
        with Image.open(path) as opened:
            opened.verify()
        with Image.open(path) as opened:
            layer_width, layer_height = opened.size
        layer_reports[layer["id"]] = {
            "path": rel.as_posix(),
            "width": layer_width,
            "height": layer_height,
            "sha256": _sha256(path),
        }
    required_layers = {"enduro-track-background", "enduro-hud-panel"}
    if not required_layers.issubset(layer_reports):
        raise ValueError(f"camadas do Enduro ausentes: {sorted(required_layers - set(layer_reports))}")
    return {
        "atlas": report,
        "sprites": sprite_reports,
        "layers": layer_reports,
        "vehicleStyle": "open-wheel-formula-racing",
    }


def _ensure_sheet_transparency(image: Image.Image) -> Image.Image:
    """Remove apenas cores de fundo ligadas às bordas; nunca apaga ilhas internas."""
    current = image.convert("RGBA")
    corner_colors = []
    corner_alpha = []
    for point in ((0, 0), (current.width - 1, 0), (0, current.height - 1),
                  (current.width - 1, current.height - 1)):
        pixel = current.getpixel(point)
        corner_alpha.append(pixel[3])
        rgb = pixel[:3]
        if rgb not in corner_colors:
            corner_colors.append(rgb)
    # Se todos os cantos já são transparentes, a folha tem alpha real e não
    # precisa de remoção de fundo. Caso contrário, limpa as cores ligadas à borda.
    if current.getchannel("A").getextrema() != (255, 255) and all(value == 0 for value in corner_alpha):
        return current
    # Duas cores são suficientes para a grade quadriculada comum; cores adicionais
    # só são removidas quando também aparecem nos cantos da folha.
    for rgb in corner_colors[:4]:
        current, _ = remove_background_color(
            current, "#%02x%02x%02x" % rgb, tolerance=18
        )
    return current


def _slice_generated_sheet(image_path: Path, output_dir: Path, columns: int, rows: int,
                           names: list[str]) -> list[Path]:
    with Image.open(image_path) as opened:
        sheet = _ensure_sheet_transparency(opened)
    if sheet.width % columns or sheet.height % rows:
        raise ValueError(
            f"spritesheet {image_path.name} precisa dividir exatamente em {columns}x{rows} células"
        )
    cell_width = sheet.width // columns
    cell_height = sheet.height // rows
    if len(names) > columns * rows:
        raise ValueError("quantidade de sprites ultrapassa a grade da spritesheet")
    output_dir.mkdir(parents=True, exist_ok=True)
    outputs: list[Path] = []
    for index, name in enumerate(names):
        col = index % columns
        row = index // columns
        cell = sheet.crop((col * cell_width, row * cell_height,
                           (col + 1) * cell_width, (row + 1) * cell_height))
        alpha = cell.getchannel("A")
        bounds = alpha.getbbox()
        if not bounds:
            raise ValueError(f"célula vazia na spritesheet {image_path.name}: {index + 1}")
        sprite = cell.crop(bounds)
        if sprite.width < 8 or sprite.height < 8:
            raise ValueError(f"sprite gerado pequeno demais: {name}")
        pad = max(2, min(12, min(sprite.width, sprite.height) // 24))
        padded = Image.new("RGBA", (sprite.width + pad * 2, sprite.height + pad * 2), (0, 0, 0, 0))
        padded.alpha_composite(sprite, (pad, pad))
        path = output_dir / f"{name}.png"
        padded.save(path, format="PNG", optimize=True)
        outputs.append(path)
    return outputs


def _write_enduro_roles(root: Path, sprite_ids: list[str], visual_profile: str = "evolution") -> None:
    roles = {
        "format": "ugee-enduro-sprite-roles",
        "formatVersion": 1,
        "platform": "atari2600",
        "game": "enduro",
        "visualProfile": visual_profile,
        "atlasManifest": "metadata/sprite-atlas.json",
        "renderingIntent": {
            "textureFilter": "nearest",
            "pixelSnap": True,
            "alphaBlend": True,
            "preserveGameplay": True,
            "avoidStaticScreenOverlay": True,
            "vehicleStyle": "open-wheel-formula-racing",
        },
        "roles": [
            {"role": "player_vehicle", "spriteId": "car-player-blue", "anchor": "bottom_center", "depth": "foreground"},
            {"role": "rival_vehicle", "spriteIds": [
                "car-rival-green", "car-rival-red", "car-rival-silver", "car-rival-yellow"
            ], "anchor": "bottom_center", "depth": "distance_scaled"},
            {"role": "roadside_marker", "spriteId": "roadside-bollard", "anchor": "bottom_center", "depth": "distance_scaled"},
            {"role": "roadside_sign", "spriteId": "roadside-sign", "anchor": "bottom_center", "depth": "distance_scaled"},
            {"role": "roadside_rocks", "spriteId": "roadside-rocks", "anchor": "bottom_center", "depth": "parallax"},
            {"role": "vegetation", "spriteIds": ["scenery-bush", "scenery-evergreen", "scenery-oak"], "anchor": "bottom_center", "depth": "parallax"},
            {"role": "snow_weather_vegetation", "spriteId": "weather-snow-evergreen", "anchor": "bottom_center", "depth": "parallax"},
        ],
        "sceneLayers": "metadata/scene-layers.json",
        "runtimeStatus": "assets_packaged_frame_telemetry_pending",
    }
    (root / "metadata").mkdir(parents=True, exist_ok=True)
    _safe_write_json(root / "metadata" / "sprite-roles.json", roles)


def _generate_enduro_bundle(generator: Callable[[dict[str, Any], Path], None],
                            prompt_plan: list[dict[str, Any]],
                            bundle_root: Path,
                            visual_profile: str) -> dict[str, Any]:
    bundle_root.mkdir(parents=True, exist_ok=True)
    generated = bundle_root / "generated"
    generated.mkdir(parents=True, exist_ok=True)
    by_name = {item["assetName"]: item for item in prompt_plan}

    def generate(name: str) -> Path:
        plan = by_name[name]
        output = generated / f"{name}.png"
        generator(plan, output)
        return output

    car_sheet = generate("enduro-formula-cars")
    scenery_sheet = generate("enduro-roadside-scenery")
    hud_source = generate("enduro-hud-panel")
    background_source = generate("enduro-landscape-layers")

    sprites_dir = bundle_root.parent / f"{bundle_root.name}-sprite-input"
    if sprites_dir.exists():
        shutil.rmtree(sprites_dir)
    car_names = ["car-player-blue", "car-rival-yellow", "car-rival-red", "car-rival-green", "car-rival-silver"]
    scenery_names = ["roadside-bollard", "roadside-sign", "roadside-rocks", "scenery-bush",
                     "scenery-evergreen", "scenery-oak", "weather-snow-evergreen"]
    _slice_generated_sheet(car_sheet, sprites_dir, 3, 2, car_names)
    _slice_generated_sheet(scenery_sheet, sprites_dir, 4, 2, scenery_names)

    atlas_result = build_sprite_atlas(sprites_dir, bundle_root, max_width=2048, max_height=8192,
                                      padding=4, pivot_x=0.5, pivot_y=0.9)
    runtime_sprites = bundle_root / "sprites"
    runtime_sprites.mkdir(parents=True, exist_ok=True)
    for generated_sprite in sprites_dir.glob("*.png"):
        shutil.copy2(generated_sprite, runtime_sprites / generated_sprite.name)
    shutil.rmtree(sprites_dir)
    _write_enduro_roles(bundle_root, car_names + scenery_names, visual_profile)

    environment = bundle_root / "layers" / "environment"
    ui = bundle_root / "layers" / "ui"
    environment.mkdir(parents=True, exist_ok=True)
    ui.mkdir(parents=True, exist_ok=True)
    with Image.open(background_source) as opened:
        opened.convert("RGBA").save(environment / "enduro-track-background.png", format="PNG", optimize=True)
    with Image.open(hud_source) as opened:
        hud = _ensure_sheet_transparency(opened)
        hud.save(ui / "enduro-hud-panel.png", format="PNG", optimize=True)
    layers = {
        "format": "ugee-scene-layers", "formatVersion": 1,
        "game": "enduro", "platform": "atari2600",
        "layers": [
            {"id": "enduro-track-background", "path": "layers/environment/enduro-track-background.png", "role": "environment-background", "blend": "replace-game-view", "parallax": True},
            {"id": "enduro-hud-panel", "path": "layers/ui/enduro-hud-panel.png", "role": "hud-frame", "blend": "alpha", "dynamicFields": ["score", "speed", "gear", "time", "stage"]},
        ],
        "notes": "O painel HUD não contém valores fixos; os números são desenhados pelo runtime.",
    }
    _safe_write_json(bundle_root / "metadata" / "scene-layers.json", layers)
    (bundle_root / "README.md").write_text(
        "# Enduro — Evolução IA\n\nAssets gerados pelo backend UGEE. Os veículos são monopostos F1 open-wheel.\n",
        encoding="utf-8",
    )
    validation = _validate_enduro_asset_source(bundle_root, visual_profile)
    return {"atlas": atlas_result, "validation": validation, "generatedAssets": 16}


def _generate_generic_bundle(generator: Callable[[dict[str, Any], Path], None],
                             prompt_plan: list[dict[str, Any]],
                             bundle_root: Path, game_id: str, platform_id: str) -> dict[str, Any]:
    bundle_root.mkdir(parents=True, exist_ok=True)
    sprites_dir = bundle_root / "sprites"
    sprites_dir.mkdir(parents=True, exist_ok=True)
    generated_records = []
    for plan in prompt_plan:
        output = bundle_root / "generated" / f"{plan['assetName']}.png"
        generator(plan, output)
        with Image.open(output) as opened:
            image = _ensure_sheet_transparency(opened)
            if image.getchannel("A").getbbox() is None:
                raise ValueError(f"asset gerado sem conteúdo: {plan['assetName']}")
            destination = sprites_dir / f"{_slug(plan['assetName'])}.png"
            image.save(destination, format="PNG", optimize=True)
        generated_records.append(destination.name)
    atlas = build_sprite_atlas(sprites_dir, bundle_root, max_width=2048, max_height=8192)
    roles = {
        "format": "ugee-game-sprite-roles", "formatVersion": 1,
        "platform": platform_id, "game": game_id,
        "visualProfile": "evolution", "atlasManifest": "metadata/sprite-atlas.json",
        "roles": [{"role": "generated_game_asset", "spriteIds": [Path(name).stem for name in generated_records]}],
        "runtimeStatus": "assets_packaged_game_binding_pending",
    }
    _safe_write_json(bundle_root / "metadata" / "sprite-roles.json", roles)
    return {"atlas": atlas, "generatedAssets": len(generated_records)}


def _source_assets_match_profile(source: Path, profile_id: str) -> bool:
    roles_path = source / "metadata" / "sprite-roles.json"
    if not roles_path.is_file():
        return False
    try:
        roles = json.loads(roles_path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError):
        return False
    return roles.get("visualProfile") == profile_id


def _runtime_files(source: Path) -> list[tuple[Path, str, str]]:
    files: list[tuple[Path, str, str]] = []
    fixed = [
        (source / "assets" / "atlas.png", "atlas.enduro", "texture"),
        (source / "metadata" / "sprite-atlas.json", "metadata.sprite-atlas", "other"),
        (source / "metadata" / "sprite-roles.json", "metadata.sprite-roles", "other"),
        (source / "metadata" / "scene-layers.json", "metadata.scene-layers", "other"),
        (source / "layers" / "environment" / "enduro-track-background.png", "layer.environment-background", "texture"),
        (source / "layers" / "ui" / "enduro-hud-panel.png", "layer.hud-panel", "texture"),
    ]
    files.extend(fixed)
    for path in sorted((source / "sprites").glob("*.png")):
        files.append((path, f"sprite.{path.stem}", "texture"))
    return files


def _write_ugeehd(output_path: Path, game_id: str, platform_id: str,
                  package_id: str, display_name: str, version: str,
                  files: list[tuple[Path, str, str]], description: str) -> dict[str, Any]:
    if output_path.exists():
        raise FileExistsError(f"o pacote não será sobrescrito: {output_path}")
    if not files or len(files) > MAX_ASSETS:
        raise ValueError("o remaster precisa conter assets e respeitar o limite do pacote")

    records: list[dict[str, Any]] = []
    prepared: list[tuple[str, bytes]] = []
    total = 0
    for index, (source_path, logical_id, kind) in enumerate(sorted(files, key=lambda item: item[1])):
        if source_path.is_symlink() or not source_path.is_file():
            raise ValueError(f"asset de origem não é arquivo regular: {source_path}")
        data = source_path.read_bytes()
        if not data or len(data) > MAX_ASSET_BYTES:
            raise ValueError(f"tamanho de asset inválido: {source_path}")
        total += len(data)
        if total > MAX_PACKAGE_BYTES:
            raise ValueError("pacote excede limite total de 32 GiB")
        extension = source_path.suffix.lower().lstrip(".") or "bin"
        internal_path = f"assets/{index:06d}.{extension}"
        digest = hashlib.sha256(data).hexdigest()
        width = height = None
        if extension == "png":
            with Image.open(source_path) as image:
                width, height = image.size
        records.append({
            "logicalId": logical_id,
            "assetPath": internal_path,
            "originalPath": source_path.name,
            "kind": kind,
            "format": extension,
            "width": width,
            "height": height,
            "sizeBytes": len(data),
            "sha256": digest,
        })
        prepared.append((internal_path, gzip.compress(data, compresslevel=6, mtime=0)))

    manifest = {
        "format": PACKAGE_FORMAT,
        "formatVersion": PACKAGE_FORMAT_VERSION,
        "packageId": package_id,
        "displayName": display_name,
        "packageVersion": version,
        "gameId": game_id,
        "platformId": platform_id,
        "description": description,
        "dependencies": [],
        "assets": records,
    }
    manifest_bytes = json.dumps(manifest, ensure_ascii=False, indent=2).encode("utf-8")
    if len(manifest_bytes) > MAX_MANIFEST_BYTES:
        raise ValueError("manifesto excede 16 MiB")

    output_path.parent.mkdir(parents=True, exist_ok=True)
    temporary = output_path.with_suffix(output_path.suffix + ".tmp")
    try:
        with temporary.open("xb") as stream:
            stream.write(PACKAGE_MAGIC)
            stream.write(struct.pack("<Q", len(manifest_bytes)))
            stream.write(manifest_bytes)
            stream.write(struct.pack("<I", len(records)))
            for (internal_path, compressed), record in zip(prepared, records, strict=True):
                path_bytes = internal_path.encode("utf-8")
                if len(path_bytes) > 65535:
                    raise ValueError("caminho interno excede 65535 bytes")
                stream.write(struct.pack("<H", len(path_bytes)))
                stream.write(path_bytes)
                stream.write(struct.pack("<Q", record["sizeBytes"]))
                stream.write(struct.pack("<Q", len(compressed)))
                stream.write(record["sha256"].encode("ascii"))
                stream.write(compressed)
            stream.flush()
            os.fsync(stream.fileno())
        validate_ugeehd_package(temporary)
        temporary.replace(output_path)
    except Exception:
        temporary.unlink(missing_ok=True)
        raise

    return {
        "packagePath": str(output_path.resolve()),
        "packageId": package_id,
        "packageVersion": version,
        "gameId": game_id,
        "platformId": platform_id,
        "assets": len(records),
        "totalBytes": total,
        "sha256": _sha256(output_path),
        "manifest": manifest,
    }


def validate_ugeehd_package(path: str | Path) -> dict[str, Any]:
    """Valida a assinatura, manifesto, fluxos gzip, tamanhos e SHA-256 do pacote."""
    package = Path(path)
    with package.open("rb") as stream:
        if stream.read(8) != PACKAGE_MAGIC:
            raise ValueError("assinatura UGEEHD inválida")
        header = stream.read(8)
        if len(header) != 8:
            raise ValueError("cabeçalho do manifesto truncado")
        manifest_size = struct.unpack("<Q", header)[0]
        if not 0 < manifest_size <= MAX_MANIFEST_BYTES:
            raise ValueError("tamanho de manifesto fora do limite")
        manifest_bytes = stream.read(manifest_size)
        if len(manifest_bytes) != manifest_size:
            raise ValueError("manifesto truncado")
        manifest = json.loads(manifest_bytes)
        if manifest.get("format") != PACKAGE_FORMAT or manifest.get("formatVersion") != 1:
            raise ValueError("formato do pacote não suportado")
        records = manifest.get("assets")
        if not isinstance(records, list) or not 0 < len(records) <= MAX_ASSETS:
            raise ValueError("lista de assets inválida")
        count_bytes = stream.read(4)
        if len(count_bytes) != 4 or struct.unpack("<I", count_bytes)[0] != len(records):
            raise ValueError("quantidade de assets divergente")
        by_path = {item["assetPath"]: item for item in records}
        if len(by_path) != len(records):
            raise ValueError("assetPath duplicado no manifesto")
        logical_ids = [item["logicalId"].casefold() for item in records]
        if len(set(logical_ids)) != len(records) or any(not item.strip() for item in logical_ids):
            raise ValueError("logicalId vazio ou duplicado")
        total_size = 0
        archive_size = package.stat().st_size
        seen: set[str] = set()
        for _ in range(len(records)):
            raw_len = stream.read(2)
            if len(raw_len) != 2:
                raise ValueError("cabeçalho do asset truncado")
            path_len = struct.unpack("<H", raw_len)[0]
            internal_path = stream.read(path_len).decode("utf-8")
            pure = PurePosixPath(internal_path)
            if (pure.is_absolute() or "\\" in internal_path or ":" in internal_path
                    or not internal_path.startswith("assets/")
                    or any(part in {"", ".", ".."} for part in internal_path.split("/"))):
                raise ValueError(f"caminho interno inseguro: {internal_path}")
            if internal_path in seen or internal_path not in by_path:
                raise ValueError(f"entrada duplicada ou não declarada: {internal_path}")
            seen.add(internal_path)
            lengths = stream.read(16)
            if len(lengths) != 16:
                raise ValueError("tamanhos do asset truncados")
            raw_size, compressed_size = struct.unpack("<QQ", lengths)
            expected_sha = stream.read(64).decode("ascii")
            record = by_path[internal_path]
            total_size += raw_size
            if (not 0 < raw_size <= MAX_ASSET_BYTES or raw_size != record["sizeBytes"]
                    or total_size > MAX_PACKAGE_BYTES
                    or not 0 < compressed_size <= archive_size - stream.tell()):
                raise ValueError(f"tamanhos fora do limite: {internal_path}")
            # Verificar em fluxo: não alocar o asset inteiro nem permitir uma
            # expansão gzip acima do tamanho declarado (zip bomb).
            decoder = zlib.decompressobj(16 + zlib.MAX_WBITS)
            digest = hashlib.sha256()
            remaining = compressed_size
            produced = 0
            try:
                while remaining:
                    block = stream.read(min(remaining, 1024 * 1024))
                    if not block:
                        raise ValueError(f"gzip truncado: {internal_path}")
                    remaining -= len(block)
                    while block:
                        output = decoder.decompress(block, min(1024 * 1024, raw_size - produced + 1))
                        produced += len(output)
                        if produced > raw_size:
                            raise ValueError(f"gzip excede tamanho declarado: {internal_path}")
                        digest.update(output)
                        block = decoder.unconsumed_tail
                        if decoder.unused_data or (decoder.eof and (remaining or block)):
                            raise ValueError(f"dados excedentes no gzip: {internal_path}")
            except zlib.error as error:
                raise ValueError(f"gzip inválido: {internal_path}") from error
            if not decoder.eof or produced != raw_size:
                raise ValueError(f"tamanho divergente ou gzip truncado: {internal_path}")
            actual_sha = digest.hexdigest()
            if actual_sha != expected_sha or actual_sha != record["sha256"]:
                raise ValueError(f"SHA-256 divergente: {internal_path}")
        if len(seen) != len(records) or stream.read(1):
            raise ValueError("assets ausentes ou dados excedentes no pacote")
    return {
        "valid": True,
        "packageId": manifest["packageId"],
        "packageVersion": manifest["packageVersion"],
        "gameId": manifest["gameId"],
        "platformId": manifest["platformId"],
        "assetsChecked": len(records),
        "totalBytes": sum(item["sizeBytes"] for item in records),
        "manifest": manifest,
    }


def _next_patch_version(output_dir: Path) -> str:
    versions = []
    for path in output_dir.glob("*.ugeehd"):
        match = re.search(r"-(\d+)\.(\d+)\.(\d+)\.ugeehd$", path.name)
        if match:
            versions.append(tuple(map(int, match.groups())))
    if not versions:
        return "1.0.0"
    major, minor, patch = max(versions)
    return f"{major}.{minor}.{patch + 1}"


def run_remaster_job(
    *,
    game_title: str,
    platform: str,
    profile: str,
    workspace_root: str | Path,
    job_id: str,
    status_path: str | Path,
    reference_image: str | Path | None = None,
) -> dict[str, Any]:
    """Executa o ciclo backend e publica um .ugeehd validado para o jogo selecionado."""
    if not JOB_ID_PATTERN.fullmatch(job_id):
        raise ValueError("job_id inválido")
    root = Path(workspace_root).resolve()
    status = Path(status_path).resolve()
    platform_id = _slug(platform).replace("-", "")
    game_id = _slug(game_title)
    if game_id.startswith("enduro") and platform_id == "atari2600":
        game_id = "enduro"
    profile_id = _slug(profile).replace("-", "_")
    if profile_id not in {"evolution", "evolucao", "evolucao_ia"}:
        raise ValueError("somente Evolução IA pode gerar novos sprites e cenários")
    profile_id = "evolution"
    profile_token = "evolution"
    profile_label = "Evolução IA"

    # O status_file fica em %LOCALAPPDATA%\UGEE\remaster-jobs\<job-id>\status.json.
    # Intermediários e prompts ficam ao lado dele, fora da instalação do projeto.
    job_root = (status.parent / "work").resolve()
    job_root.mkdir(parents=True, exist_ok=True)
    # Assets permanentes e pacote ficam agrupados na pasta de evolução do próprio jogo.
    source_assets = root / "emuladores" / platform_id / "evolution" / game_id
    output_dir = source_assets / "packages"
    output_dir.mkdir(parents=True, exist_ok=True)

    _set_status(status, job_id, "analyzing", 5, "Analisando jogo, plataforma e recursos existentes.",
                game=game_title, platform=platform, profile=profile_id)
    prompt_plan = build_remaster_asset_plan(game_title, platform, profile_id)
    prompts_path = job_root / "generation-prompts.json"
    _safe_write_json(prompts_path, {
        "promptVersion": SPRITE_GENERATION_PROMPT_VERSION,
        "game": game_title,
        "platform": platform,
        "profile": profile_id,
        "assets": prompt_plan,
    })

    _set_status(status, job_id, "planning", 14, "Prompts específicos do jogo montados automaticamente.",
                promptCount=len(prompt_plan), promptPlan=str(prompts_path))

    package_id = f"{game_id}-{platform_id}-{profile_token}-remaster"
    existing_packages = sorted(
        output_dir.glob(f"{package_id}-*.ugeehd"),
        key=lambda path: path.stat().st_mtime_ns,
        reverse=True,
    )
    force_remaster = os.environ.get("UGEE_FORCE_REMASTER", "").strip().lower() in {"1", "true", "yes"}
    if existing_packages and not force_remaster:
        for existing_package in existing_packages:
            try:
                cached_validation = validate_ugeehd_package(existing_package)
            except Exception:
                continue
            if (cached_validation["packageId"] == package_id
                    and cached_validation["gameId"] == game_id
                    and cached_validation["platformId"] == platform_id):
                cached_report = {
                    "packagePath": str(existing_package.resolve()),
                    "packageId": package_id,
                    "packageVersion": cached_validation["packageVersion"],
                    "gameId": game_id,
                    "platformId": platform_id,
                    "assets": cached_validation["assetsChecked"],
                    "totalBytes": cached_validation["totalBytes"],
                    "sha256": _sha256(existing_package),
                    "manifest": cached_validation["manifest"],
                }
                _set_status(
                    status, job_id, "ready", 100,
                    "Pacote HD anterior validado e reutilizado; nenhuma nova geração foi solicitada.",
                    package=cached_report, packageValidation=cached_validation,
                    generationMode="reused_completed_package", promptPlan=str(prompts_path),
                )
                return {
                    "jobId": job_id,
                    "state": "ready",
                    "package": cached_report,
                    "validation": cached_validation,
                    "promptPlan": str(prompts_path),
                    "generationMode": "reused_completed_package",
                }

    generation_mode = "provider"
    if (game_id == "enduro" and platform_id == "atari2600" and not force_remaster
            and (source_assets / "metadata" / "sprite-atlas.json").is_file()
            and _source_assets_match_profile(source_assets, profile_id)):
        generation_mode = "verified_existing_assets"
        _set_status(status, job_id, "preparing_assets", 38,
                    "Assets F1 de Evolução IA encontrados; verificando atlas, transparência e papéis dos sprites.")
        validation = _validate_enduro_asset_source(source_assets, profile_id)
    else:
        command = _generator_command()
        gemini_key = os.environ.get("GEMINI_API_KEY", "").strip()
        if not command and not gemini_key:
            raise RuntimeError(
                "nenhum provedor de geração de imagens foi encontrado. O backend procura "
                "GEMINI_API_KEY automaticamente; como alternativa, configure "
                "UGEE_IMAGE_GENERATOR_COMMAND uma vez. Os prompts já foram montados automaticamente."
            )
        reference_image = Path(reference_image).resolve() if reference_image else _find_reference_image(root, game_id)
        if command:
            generator = lambda asset, output: _generate_with_provider(command, asset, output)
            provider_name = "external-command"
        else:
            generator = lambda asset, output: _generate_with_gemini(gemini_key, asset, output, reference_image)
            provider_name = os.environ.get("UGEE_GEMINI_IMAGE_MODEL", "gemini-nano-banana-3")
        _set_status(status, job_id, "generating", 25,
                    "Gerando sprites, cenário e painel por IA; os prompts são enviados automaticamente.",
                    provider=provider_name,
                    referenceImage=str(reference_image) if reference_image else None)
        generated_bundle = job_root / "generated-bundle"
        if game_id == "enduro" and platform_id == "atari2600":
            generation_report = _generate_enduro_bundle(generator, prompt_plan, generated_bundle, profile_id)
        else:
            generation_report = _generate_generic_bundle(generator, prompt_plan, generated_bundle,
                                                         game_id, platform_id)
        source_assets = generated_bundle
        generation_mode = "generated_by_configured_provider"
        validation = generation_report
        _set_status(status, job_id, "validating", 70,
                    "Assets gerados, recortados e organizados; validando atlas antes do pacote.",
                    generationReport=generation_report)

    _set_status(status, job_id, "validating", 76, "Atlas e sprites passaram pela validação; preparando pacote UGEE HD.",
                validation=validation, generationMode=generation_mode)
    runtime = job_root / "runtime"
    runtime.mkdir(parents=True, exist_ok=True)
    copied: list[Path] = []
    required_runtime_files = ["assets/atlas.png", "metadata/sprite-atlas.json", "metadata/sprite-roles.json"]
    if game_id == "enduro" and platform_id == "atari2600":
        required_runtime_files.extend([
            "metadata/scene-layers.json",
            "layers/environment/enduro-track-background.png",
            "layers/ui/enduro-hud-panel.png",
        ])
    for relative in required_runtime_files:
        source = source_assets / relative
        if not source.is_file():
            raise FileNotFoundError(f"recurso obrigatório ausente: {source}")
        destination = runtime / relative
        destination.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(source, destination)
        copied.append(destination)
    sprite_files = sorted((source_assets / "sprites").glob("*.png"))
    for source in sprite_files:
        destination = runtime / "sprites" / source.name
        destination.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(source, destination)
        copied.append(destination)
    minimum_assets = 18 if game_id == "enduro" and platform_id == "atari2600" else 4
    if len(copied) < minimum_assets:
        raise ValueError(
            f"pacote de remaster incompleto: {len(copied)} assets; mínimo esperado {minimum_assets}"
        )

    version = _next_patch_version(output_dir)
    package_path = output_dir / f"{package_id}-{version}.ugeehd"
    file_specs: list[tuple[Path, str, str]] = []
    for path in copied:
        relative = path.relative_to(runtime).as_posix()
        if relative.endswith(".png"):
            kind = "texture"
        elif relative.endswith(".json"):
            kind = "other"
        else:
            kind = "other"
        file_specs.append((path, relative.replace("/", "."), kind))

    _set_status(status, job_id, "packaging", 88, "Criando pacote .ugeehd e verificando integridade SHA-256.")
    package_report = _write_ugeehd(
        package_path,
        game_id,
        platform_id,
        package_id,
        f"{game_title} — {profile_label}",
        version,
        file_specs,
        (
            f"{profile_label} automático produzido pelo backend UGEE; contém monopostos F1 open-wheel, "
            "atlas validada, paisagem de pista e painel HUD sem valores fixos."
            if game_id == "enduro" and platform_id == "atari2600"
            else f"{profile_label} automático produzido pelo backend UGEE para {game_title}."
        ),
    )
    package_validation = validate_ugeehd_package(package_path)
    atlas_preview = source_assets / "referencias" / "remaster-preview-assets.png"
    if not atlas_preview.is_file():
        atlas_preview = source_assets / "referencias" / "atlas-preview.png"
    track_background = source_assets / "layers" / "environment" / "enduro-track-background.png"
    hud_panel = source_assets / "layers" / "ui" / "enduro-hud-panel.png"
    preview_assets = {
        "atlasPreview": str(atlas_preview) if atlas_preview.is_file() else None,
        "trackBackground": str(track_background) if track_background.is_file() else None,
        "hudPanel": str(hud_panel) if hud_panel.is_file() else None,
    }
    _set_status(status, job_id, "ready", 100, "Remaster Evolução IA pronto para instalação e ativação.",
                package=package_report, packageValidation=package_validation,
                generationMode=generation_mode, promptPlan=str(prompts_path),
                previewAssets=preview_assets,
                sourceReference=str(reference_image) if reference_image else None)
    return {
        "jobId": job_id,
        "state": "ready",
        "package": package_report,
        "validation": package_validation,
        "promptPlan": str(prompts_path),
        "generationMode": generation_mode,
        "previewAssets": preview_assets,
    }


def main(argv: list[str] | None = None) -> int:
    import argparse
    import sys

    parser = argparse.ArgumentParser(prog="ugee-ai-remaster")
    parser.add_argument("--game", required=True)
    parser.add_argument("--platform", required=True)
    parser.add_argument("--profile", required=True)
    parser.add_argument("--workspace-root", required=True)
    parser.add_argument("--job-id", required=True)
    parser.add_argument("--status-file", required=True)
    parser.add_argument("--reference-image", default=None)
    args = parser.parse_args(argv)
    try:
        result = run_remaster_job(
            game_title=args.game,
            platform=args.platform,
            profile=args.profile,
            workspace_root=args.workspace_root,
            job_id=args.job_id,
            status_path=args.status_file,
            reference_image=args.reference_image,
        )
    except Exception as error:
        try:
            _set_status(Path(args.status_file), args.job_id, "failed", 100,
                        f"Remasterização interrompida: {error}", error=str(error))
        except Exception:
            pass
        print(f"UGEE Remaster: {error}", file=sys.stderr)
        return 1
    print(json.dumps(result, ensure_ascii=False))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
