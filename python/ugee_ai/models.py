"""Arquiteturas e registro seguro de modelos de super-resolução."""
from __future__ import annotations

import json
from pathlib import Path
from typing import Any


class ModelRegistry:
    def __init__(self, package_root: Path | None = None):
        self.package_root = (package_root or Path(__file__).resolve().parent.parent).resolve()
        self.models_root = (self.package_root / "models").resolve()
        self.registry_file = self.models_root / "registry.json"

    def entries(self) -> list[dict[str, Any]]:
        if not self.registry_file.exists():
            return []
        data = json.loads(self.registry_file.read_text(encoding="utf-8"))
        if not isinstance(data, dict) or not isinstance(data.get("models", []), list):
            raise ValueError("models/registry.json deve conter uma lista 'models'.")
        return data.get("models", [])

    def list_models(self) -> list[dict[str, Any]]:
        result = []
        for entry in self.entries():
            checkpoint = self._checkpoint_path(entry["checkpoint"])
            result.append({
                **entry,
                "available": checkpoint.is_file(),
                "checkpoint": str(checkpoint),
            })
        return result

    def resolve(self, model_id: str) -> dict[str, Any]:
        for entry in self.entries():
            if entry.get("id") == model_id:
                checkpoint = self._checkpoint_path(entry["checkpoint"])
                if not checkpoint.is_file():
                    raise FileNotFoundError(f"checkpoint do modelo '{model_id}' não encontrado: {checkpoint}")
                return {**entry, "checkpoint_path": checkpoint}
        raise KeyError(f"modelo '{model_id}' não está registrado em {self.registry_file}")

    def register(self, entry: dict[str, Any]) -> None:
        models = self.entries()
        models = [item for item in models if item.get("id") != entry.get("id")]
        models.append(entry)
        self.models_root.mkdir(parents=True, exist_ok=True)
        temporary = self.registry_file.with_suffix(".json.tmp")
        temporary.write_text(json.dumps({"models": models}, indent=2, ensure_ascii=False), encoding="utf-8")
        temporary.replace(self.registry_file)

    def _checkpoint_path(self, relative: str) -> Path:
        candidate = (self.models_root / relative).resolve()
        if self.models_root not in candidate.parents and candidate != self.models_root:
            raise ValueError("o checkpoint deve permanecer dentro de python/models.")
        return candidate


def build_espcn(scale: int = 2):
    try:
        import torch
        from torch import nn
    except Exception as error:
        raise RuntimeError("PyTorch é necessário para carregar modelos neurais.") from error

    if scale not in (2, 4):
        raise ValueError("ESPCN suporta escala 2x ou 4x.")

    class ESPCN(nn.Module):
        def __init__(self):
            super().__init__()
            self.features = nn.Sequential(
                nn.Conv2d(3, 64, kernel_size=5, padding=2),
                nn.ReLU(inplace=True),
                nn.Conv2d(64, 32, kernel_size=3, padding=1),
                nn.ReLU(inplace=True),
                nn.Conv2d(32, 3 * scale * scale, kernel_size=3, padding=1),
                nn.PixelShuffle(scale),
                nn.Sigmoid(),
            )

        def forward(self, tensor):
            return self.features(tensor)

    return ESPCN()


def load_model(model_id: str, device, registry: ModelRegistry | None = None):
    import torch

    registry = registry or ModelRegistry()
    entry = registry.resolve(model_id)
    scale = int(entry.get("scale", 2))
    model = build_espcn(scale)
    # Carrega somente tensores/dados primitivos. Não desserializa objetos Python arbitrários.
    checkpoint = torch.load(entry["checkpoint_path"], map_location=device, weights_only=True)
    state_dict = checkpoint.get("model_state_dict", checkpoint.get("state_dict", checkpoint))
    model.load_state_dict(state_dict, strict=True)
    model.to(device)
    model.eval()
    return model, entry
