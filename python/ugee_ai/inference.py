"""Inferência em tiles e cache LRU em memória."""
from __future__ import annotations

from collections import OrderedDict
import hashlib
import json


class ResultCache:
    def __init__(self, max_bytes: int = 64 * 1024 * 1024):
        self.max_bytes = max(0, int(max_bytes))
        self._entries: OrderedDict[str, bytes] = OrderedDict()
        self._size = 0

    @staticmethod
    def make_key(image_bytes: bytes, options: dict) -> str:
        digest = hashlib.sha256(image_bytes + json.dumps(options, sort_keys=True).encode("utf-8"))
        return digest.hexdigest()

    def get(self, key: str) -> bytes | None:
        value = self._entries.get(key)
        if value is not None:
            self._entries.move_to_end(key)
        return value

    def put(self, key: str, value: bytes) -> None:
        if self.max_bytes <= 0 or len(value) > self.max_bytes:
            return
        previous = self._entries.pop(key, None)
        if previous is not None:
            self._size -= len(previous)
        while self._entries and self._size + len(value) > self.max_bytes:
            _, removed = self._entries.popitem(last=False)
            self._size -= len(removed)
        self._entries[key] = value
        self._size += len(value)

    def clear(self) -> None:
        self._entries.clear()
        self._size = 0


def tiled_forward(model, tensor, scale: int, tile_size: int = 128, halo: int = 12):
    """Executa super-resolução por regiões com margem para reduzir uso de VRAM."""
    import torch

    if tensor.ndim != 4 or tensor.shape[0] != 1 or tensor.shape[1] != 3:
        raise ValueError("entrada deve ter formato NCHW com lote 1 e três canais.")
    if tile_size < 16:
        raise ValueError("tile_size mínimo é 16 pixels.")
    _, _, height, width = tensor.shape
    output = torch.empty((1, 3, height * scale, width * scale), device=tensor.device, dtype=tensor.dtype)

    with torch.inference_mode():
        for y0 in range(0, height, tile_size):
            for x0 in range(0, width, tile_size):
                y1, x1 = min(height, y0 + tile_size), min(width, x0 + tile_size)
                ey0, ex0 = max(0, y0 - halo), max(0, x0 - halo)
                ey1, ex1 = min(height, y1 + halo), min(width, x1 + halo)
                patch = tensor[:, :, ey0:ey1, ex0:ex1]
                predicted = model(patch).clamp_(0.0, 1.0)
                cy0, cx0 = (y0 - ey0) * scale, (x0 - ex0) * scale
                cy1, cx1 = cy0 + (y1 - y0) * scale, cx0 + (x1 - x0) * scale
                output[:, :, y0 * scale:y1 * scale, x0 * scale:x1 * scale] = predicted[:, :, cy0:cy1, cx0:cx1]
    return output
