"""Operações de imagem e frames RGBA8 usadas pelo worker."""
from __future__ import annotations

from pathlib import Path
from typing import Any

from PIL import Image, ImageEnhance, ImageFilter

from .device import resolve_torch_device
from .inference import tiled_forward
from .models import ModelRegistry, load_model

BASELINE_IDS = {"baseline:bicubic", "baseline:lanczos", "baseline:nearest"}


def read_rgba(path: str | Path, width: int, height: int) -> Image.Image:
    raw = Path(path).read_bytes()
    expected = width * height * 4
    if width <= 0 or height <= 0 or len(raw) != expected:
        raise ValueError(f"buffer RGBA inválido: esperado {expected} bytes, recebido {len(raw)}")
    return Image.frombytes("RGBA", (width, height), raw)


def write_rgba(image: Image.Image, path: str | Path) -> None:
    image.convert("RGBA").save(path, format="PNG") if str(path).lower().endswith(".png") else Path(path).write_bytes(image.convert("RGBA").tobytes())


def _resize_filter(model_id: str, preserve_pixel_art: bool):
    if preserve_pixel_art or model_id == "baseline:nearest":
        return Image.Resampling.NEAREST
    if model_id == "baseline:bicubic":
        return Image.Resampling.BICUBIC
    return Image.Resampling.LANCZOS


def _neural_upscale(image: Image.Image, model_id: str, scale: int, tile_size: int, device_preference: str):
    import numpy as np
    import torch

    device, device_report = resolve_torch_device(device_preference)
    model, entry = load_model(model_id, device, ModelRegistry())
    model_scale = int(entry.get("scale", 2))
    if scale != model_scale:
        raise ValueError(f"modelo {model_id} foi treinado para {model_scale}x, mas a solicitação pediu {scale}x")

    rgb = image.convert("RGB")
    array = np.asarray(rgb, dtype=np.float32) / 255.0
    tensor = torch.from_numpy(array).permute(2, 0, 1).unsqueeze(0).to(device)
    with torch.inference_mode():
        result = tiled_forward(model, tensor, scale, tile_size=tile_size)
    out = result.squeeze(0).permute(1, 2, 0).clamp(0, 1).mul(255).byte().cpu().numpy()
    return Image.fromarray(out), {
        "engine": "pytorch_espcn",
        "model_id": model_id,
        "device": str(device),
        "device_report": device_report,
        "scale": scale,
        "tile_size": tile_size,
    }


def upscale_image(
    image: Image.Image,
    scale: int,
    model_id: str = "baseline:bicubic",
    preserve_pixel_art: bool = False,
    tile_size: int = 128,
    device: str = "auto",
):
    if scale not in (2, 4):
        raise ValueError("upscaling suporta escala 2x ou 4x.")
    if tile_size < 16 or tile_size > 2048:
        raise ValueError("tile_size deve ficar entre 16 e 2048.")

    rgba = image.convert("RGBA")
    alpha = rgba.getchannel("A")
    rgb = rgba.convert("RGB")
    if preserve_pixel_art:
        resized = rgb.resize((image.width * scale, image.height * scale), Image.Resampling.NEAREST)
        metadata = {"engine": "pixel_art_nearest", "model_id": "baseline:nearest", "device": "cpu", "scale": scale}
    elif model_id in BASELINE_IDS:
        resized = rgb.resize((image.width * scale, image.height * scale), _resize_filter(model_id, False))
        metadata = {"engine": "pillow_resampling", "model_id": model_id, "device": "cpu", "scale": scale}
    else:
        resized, metadata = _neural_upscale(rgb, model_id, scale, tile_size, device)

    alpha_scaled = alpha.resize((image.width * scale, image.height * scale), Image.Resampling.NEAREST if preserve_pixel_art else Image.Resampling.BICUBIC)
    resized.putalpha(alpha_scaled)
    return resized, metadata


def reconstruct_texture(
    image: Image.Image,
    scale: int = 2,
    model_id: str = "baseline:lanczos",
    preserve_pixel_art: bool = False,
    tile_size: int = 128,
    strength: float = 0.35,
    device: str = "auto",
):
    if not 0.0 <= strength <= 2.0:
        raise ValueError("strength deve estar entre 0 e 2.")
    result, metadata = upscale_image(image, scale, model_id, preserve_pixel_art, tile_size, device)
    if not preserve_pixel_art and strength > 0:
        rgb = result.convert("RGB")
        enhanced = rgb.filter(ImageFilter.UnsharpMask(radius=1.2, percent=int(100 * strength), threshold=3))
        enhanced.putalpha(result.getchannel("A"))
        result = enhanced
    metadata = {**metadata, "operation": "texture_reconstruction", "strength": strength}
    return result, metadata


def enhance_image(
    image: Image.Image,
    contrast: float = 1.05,
    color: float = 1.0,
    sharpness: float = 1.1,
    denoise_radius: float = 0.0,
):
    values = {"contrast": contrast, "color": color, "sharpness": sharpness, "denoise_radius": denoise_radius}
    for key, value in values.items():
        if not isinstance(value, (int, float)) or value < 0 or value > (4.0 if key != "denoise_radius" else 3.0):
            raise ValueError(f"parâmetro {key} fora do intervalo permitido.")

    rgba = image.convert("RGBA")
    alpha = rgba.getchannel("A")
    rgb = rgba.convert("RGB")
    if denoise_radius > 0:
        rgb = rgb.filter(ImageFilter.GaussianBlur(radius=denoise_radius))
    rgb = ImageEnhance.Contrast(rgb).enhance(contrast)
    rgb = ImageEnhance.Color(rgb).enhance(color)
    rgb = ImageEnhance.Sharpness(rgb).enhance(sharpness)
    rgb.putalpha(alpha)
    return rgb, {"engine": "pillow_image_pipeline", "device": "cpu", "operation": "enhance"}


def process_frame_request(request: dict[str, Any]):
    op = request.get("op")
    width, height = int(request["width"]), int(request["height"])
    image = read_rgba(request["input_path"], width, height)

    if op == "upscale":
        output, metadata = upscale_image(
            image, int(request.get("scale", 2)), request.get("model_id", "baseline:bicubic"),
            bool(request.get("preserve_pixel_art", False)), int(request.get("tile_size", 128)),
            request.get("device", "auto"),
        )
    elif op == "reconstruct_texture":
        output, metadata = reconstruct_texture(
            image, int(request.get("scale", 2)), request.get("model_id", "baseline:lanczos"),
            bool(request.get("preserve_pixel_art", False)), int(request.get("tile_size", 128)),
            float(request.get("strength", 0.35)), request.get("device", "auto"),
        )
    elif op == "enhance":
        output, metadata = enhance_image(
            image, float(request.get("contrast", 1.05)), float(request.get("color", 1.0)),
            float(request.get("sharpness", 1.1)), float(request.get("denoise_radius", 0.0)),
        )
    else:
        raise ValueError(f"operação de imagem desconhecida: {op}")

    Path(request["output_path"]).write_bytes(output.convert("RGBA").tobytes())
    return {"width": output.width, "height": output.height, "metadata": metadata}
