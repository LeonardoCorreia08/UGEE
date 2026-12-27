"""Orquestra os quatro perfis visuais dos Blocos 5 e 6.

O renderer wgpu aplica efeitos determinísticos (Original/CRT/HD). Este módulo
coordena o estágio de super-resolução neural quando existe um checkpoint
explicitamente treinado e registrado para pixel art. Evolução exige assets por jogo.
"""
from __future__ import annotations

from pathlib import Path
from typing import Any

from PIL import Image

from .image_ops import enhance_image, upscale_image
from .models import ModelRegistry

VISUAL_PROFILES: tuple[dict[str, Any], ...] = (
    {
        "id": "original",
        "label": "Original",
        "renderer": True,
        "ai": False,
        "preserve_pixel_art": True,
    },
    {
        "id": "aprimorado_hd",
        "label": "Aprimorado HD",
        "renderer": True,
        "ai": True,
        "preserve_pixel_art": True,
        "scales": [2, 4],
    },
    {
        "id": "crt_classic",
        "label": "CRT Clássico",
        "renderer": True,
        "ai": False,
        "preserve_pixel_art": True,
    },
    {
        "id": "evolution",
        "label": "Evolução",
        "renderer": True,
        "ai": False,
        "preserve_pixel_art": False,
        "requires_game_assets": True,
    },
)

_PROFILE_ALIASES = {
    "original": "original",
    "aprimorado_hd": "aprimorado_hd",
    "enhanced_hd": "aprimorado_hd",
    "crt": "crt_classic",
    "crt_classic": "crt_classic",
    "evolucao": "evolution",
    "evolution": "evolution",
}


def visual_profile_catalog() -> list[dict[str, Any]]:
    """Devolve cópias do catálogo para evitar mutação do estado global."""
    return [dict(item) for item in VISUAL_PROFILES]


def find_pixel_art_model(registry: ModelRegistry, scale: int) -> dict[str, Any] | None:
    """Seleciona somente modelo disponível, pixel_art e treinado na escala pedida."""
    if scale not in (2, 4):
        raise ValueError("escala do Aprimorado HD deve ser 2x ou 4x")
    return next(
        (
            entry
            for entry in registry.list_models()
            if entry.get("available") is True
            and entry.get("content_type") == "pixel_art"
            and int(entry.get("scale", 0)) == scale
        ),
        None,
    )


def apply_visual_profile(
    image: Image.Image,
    profile_id: str,
    *,
    scale: int = 2,
    device: str = "auto",
    package_root: str | Path | None = None,
    tile_size: int = 128,
) -> tuple[Image.Image, dict[str, Any]]:
    """Aplica a etapa Python adequada ao perfil e devolve metadados auditáveis.

    Original e CRT são responsabilidade do compositor WGSL. Evolução não usa
    upscaling genérico: sinaliza que precisa de um pacote de arte por jogo.
    Aprimorado HD usa modelo neural pixel_art se houver; caso contrário, usa
    nearest-neighbor sem inventar detalhes e informa o fallback.
    """
    normalized = _PROFILE_ALIASES.get((profile_id or "").strip().lower())
    if normalized is None:
        raise ValueError(f"perfil visual desconhecido: {profile_id}")

    source = image.convert("RGBA")
    if normalized in {"original", "crt_classic"}:
        return source.copy(), {
            "profile": normalized,
            "engine": "wgpu_renderer",
            "ai_applied": False,
            "requires_game_assets": False,
            "status": "renderer_stage_only",
        }

    if normalized == "evolution":
        return source.copy(), {
            "profile": normalized,
            "engine": "game_specific_asset_composition",
            "ai_applied": False,
            "requires_game_assets": True,
            "status": "awaiting_game_asset_pack",
        }

    if scale not in (2, 4):
        raise ValueError("Aprimorado HD aceita super-resolução 2x ou 4x")
    registry = ModelRegistry(Path(package_root)) if package_root is not None else ModelRegistry()
    model_entry = find_pixel_art_model(registry, scale)
    if model_entry is not None:
        upscaled, upscale_metadata = upscale_image(
            source,
            scale,
            model_id=str(model_entry["id"]),
            preserve_pixel_art=False,
            tile_size=tile_size,
            device=device,
        )
        ai_applied = True
        fallback_reason = None
        model_id = str(model_entry["id"])
    else:
        upscaled, upscale_metadata = upscale_image(
            source,
            scale,
            model_id="baseline:nearest",
            preserve_pixel_art=True,
            tile_size=tile_size,
            device=device,
        )
        ai_applied = False
        fallback_reason = (
            "nenhum modelo neural pixel_art compatível está registrado; "
            "foi usado nearest-neighbor para preservar a grade de pixels"
        )
        model_id = None

    enhanced, enhancement_metadata = enhance_image(
        upscaled,
        contrast=1.04,
        color=1.05,
        sharpness=1.08,
        denoise_radius=0.0,
    )
    return enhanced, {
        "profile": normalized,
        "engine": "pytorch_pixel_art_sr" if ai_applied else "pixel_art_safe_fallback",
        "ai_applied": ai_applied,
        "model_id": model_id,
        "scale": scale,
        "device": upscale_metadata.get("device", "cpu"),
        "preserve_pixel_art": True,
        "fallback_reason": fallback_reason,
        "upscale": upscale_metadata,
        "enhancement": enhancement_metadata,
        "requires_game_assets": False,
        "status": "processed",
    }


def train_pixel_art_upscaler(
    dataset_dir: str | Path,
    model_id: str,
    *,
    scale: int = 2,
    epochs: int = 10,
    patch_size: int = 32,
    batch_size: int = 4,
    learning_rate: float = 1e-3,
    seed: int = 2026,
    device: str = "auto",
    package_root: str | Path | None = None,
    game_scope: str = "atari2600",
) -> dict[str, Any]:
    """Treina ESPCN e marca o checkpoint para seleção segura em pixel art."""
    from .training import train_espcn

    root = Path(package_root).resolve() if package_root is not None else Path(__file__).resolve().parent.parent
    result = train_espcn(
        dataset_dir=dataset_dir,
        model_id=model_id,
        scale=scale,
        epochs=epochs,
        patch_size=patch_size,
        batch_size=batch_size,
        learning_rate=learning_rate,
        seed=seed,
        device_preference=device,
        package_root=root,
    )
    registry = ModelRegistry(root)
    entry = next((item for item in registry.entries() if item.get("id") == model_id), None)
    if entry is None:
        raise RuntimeError("o treinamento terminou, mas o modelo não apareceu no registry")
    registry.register({
        **entry,
        "content_type": "pixel_art",
        "game_scope": game_scope,
    })
    return {**result, "content_type": "pixel_art", "game_scope": game_scope}
