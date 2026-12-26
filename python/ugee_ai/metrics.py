"""Métricas simples para comparar imagens RGBA/RGB de mesma dimensão."""
from __future__ import annotations

import numpy as np
from PIL import Image


def _rgb_array(image: Image.Image) -> np.ndarray:
    return np.asarray(image.convert("RGB"), dtype=np.float64)


def psnr(reference: Image.Image, candidate: Image.Image) -> float:
    if reference.size != candidate.size:
        raise ValueError("PSNR exige imagens com as mesmas dimensões.")
    a, b = _rgb_array(reference), _rgb_array(candidate)
    mse = float(np.mean((a - b) ** 2))
    if mse == 0.0:
        return float("inf")
    return 10.0 * float(np.log10((255.0 ** 2) / mse))


def ssim_global(reference: Image.Image, candidate: Image.Image) -> float:
    """SSIM global por canal; é uma métrica de triagem, não substitui SSIM local por janela."""
    if reference.size != candidate.size:
        raise ValueError("SSIM exige imagens com as mesmas dimensões.")
    a, b = _rgb_array(reference), _rgb_array(candidate)
    c1, c2 = (0.01 * 255) ** 2, (0.03 * 255) ** 2
    scores = []
    for channel in range(3):
        x, y = a[..., channel], b[..., channel]
        mx, my = float(x.mean()), float(y.mean())
        vx, vy = float(x.var()), float(y.var())
        cov = float(((x - mx) * (y - my)).mean())
        numerator = (2 * mx * my + c1) * (2 * cov + c2)
        denominator = (mx * mx + my * my + c1) * (vx + vy + c2)
        scores.append(numerator / denominator if denominator else 1.0)
    return float(np.mean(scores))
