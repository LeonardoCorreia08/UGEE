"""Treinamento reproduzível de um ESPCN leve para super-resolução 2x/4x."""
from __future__ import annotations

import random
from pathlib import Path
from typing import Any

import numpy as np
from PIL import Image

from .device import resolve_torch_device
from .models import ModelRegistry, build_espcn

IMAGE_EXTENSIONS = {".png", ".jpg", ".jpeg", ".bmp", ".webp", ".tif", ".tiff"}


def _image_paths(root: Path) -> list[Path]:
    if not root.is_dir():
        raise NotADirectoryError(f"dataset não encontrado: {root}")
    return sorted(path for path in root.rglob("*") if path.is_file() and path.suffix.lower() in IMAGE_EXTENSIONS)


def _to_tensor(image: Image.Image):
    import torch
    array = np.asarray(image.convert("RGB"), dtype=np.float32).copy() / 255.0
    return torch.from_numpy(array).permute(2, 0, 1)


class _ImagePatches:
    def __init__(self, paths: list[Path], scale: int, patch_size: int, seed: int, training: bool):
        self.paths = paths
        self.scale = scale
        self.patch_size = patch_size
        self.seed = seed
        self.training = training

    def __len__(self):
        return max(1, len(self.paths) * 8) if self.training else len(self.paths)

    def __getitem__(self, index):
        import torch
        path = self.paths[index % len(self.paths)]
        with Image.open(path) as source:
            image = source.convert("RGB")
        lr_w, lr_h = image.width // self.scale, image.height // self.scale
        if lr_w < self.patch_size or lr_h < self.patch_size:
            raise ValueError(
                f"imagem {path.name} é pequena para patch {self.patch_size} e escala {self.scale}x"
            )
        lr = image.resize((lr_w, lr_h), Image.Resampling.BICUBIC)
        rng = random.Random(self.seed + index)
        if self.training:
            x = rng.randint(0, lr_w - self.patch_size)
            y = rng.randint(0, lr_h - self.patch_size)
        else:
            x = (lr_w - self.patch_size) // 2
            y = (lr_h - self.patch_size) // 2
        size = self.patch_size * self.scale
        lr_crop = lr.crop((x, y, x + self.patch_size, y + self.patch_size))
        hr_crop = image.crop((x * self.scale, y * self.scale, x * self.scale + size, y * self.scale + size))
        if self.training and rng.random() < 0.5:
            lr_crop, hr_crop = lr_crop.transpose(Image.Transpose.FLIP_LEFT_RIGHT), hr_crop.transpose(Image.Transpose.FLIP_LEFT_RIGHT)
        return _to_tensor(lr_crop), _to_tensor(hr_crop)


def train_espcn(
    dataset_dir: str | Path,
    model_id: str,
    scale: int = 2,
    epochs: int = 10,
    patch_size: int = 32,
    batch_size: int = 4,
    learning_rate: float = 1e-3,
    seed: int = 2026,
    device_preference: str = "auto",
    package_root: str | Path | None = None,
    initial_model_id: str | None = None,
) -> dict[str, Any]:
    import torch
    from torch.utils.data import DataLoader

    if scale not in (2, 4):
        raise ValueError("scale deve ser 2 ou 4.")
    if epochs < 1 or epochs > 10000:
        raise ValueError("epochs deve ficar entre 1 e 10000.")
    if patch_size < 8 or patch_size > 512:
        raise ValueError("patch_size deve ficar entre 8 e 512.")
    if batch_size < 1 or batch_size > 128:
        raise ValueError("batch_size deve ficar entre 1 e 128.")
    if not 1e-6 <= learning_rate <= 1e-1:
        raise ValueError("learning_rate fora do intervalo seguro.")

    model_id = model_id.strip()
    if not model_id or any(char in model_id for char in "\\/:*?\"<>|"):
        raise ValueError("model_id deve ser um identificador simples, sem separadores de caminho.")

    paths = _image_paths(Path(dataset_dir))
    if len(paths) < 2:
        raise ValueError("o dataset precisa conter pelo menos duas imagens para treino/validação.")

    # Escolhe o dispositivo antes da preparação do treino. A detecção testa uma
    # alocação real; se nenhum acelerador funcionar, o treino segue em CPU.
    device, device_report = resolve_torch_device(device_preference)
    random.seed(seed)
    np.random.seed(seed)
    torch.manual_seed(seed)
    if str(device).startswith("cuda"):
        try:
            torch.cuda.manual_seed_all(seed)
        except Exception as error:
            # Falha tardia do runtime CUDA: não bloqueia o treino em máquinas CPU-only
            # nem em máquinas com driver/acelerador incompatível.
            device = torch.device("cpu")
            device_report = {
                **device_report,
                "selected_device": "cpu",
                "accelerator_available": False,
                "fallback_reason": f"CUDA falhou ao preparar o treinamento; usando CPU: {error}",
            }

    shuffled = list(paths)
    random.Random(seed).shuffle(shuffled)
    val_count = max(1, int(round(len(shuffled) * 0.2)))
    val_paths = shuffled[:val_count]
    train_paths = shuffled[val_count:] or shuffled

    train_data = _ImagePatches(train_paths, scale, patch_size, seed, True)
    val_data = _ImagePatches(val_paths, scale, patch_size, seed + 1, False)
    train_loader = DataLoader(train_data, batch_size=batch_size, shuffle=True, num_workers=0)
    val_loader = DataLoader(val_data, batch_size=1, shuffle=False, num_workers=0)

    package_root = Path(package_root).resolve() if package_root is not None else Path(__file__).resolve().parent.parent
    registry = ModelRegistry(package_root)
    model = build_espcn(scale).to(device)
    if initial_model_id:
        source_entry = registry.resolve(initial_model_id)
        if int(source_entry.get("scale", 0)) != scale:
            raise ValueError("o modelo inicial e o novo treinamento precisam usar a mesma escala.")
        source_checkpoint = torch.load(source_entry["checkpoint_path"], map_location=device, weights_only=True)
        source_state = source_checkpoint.get("model_state_dict", source_checkpoint.get("state_dict", source_checkpoint))
        model.load_state_dict(source_state, strict=True)
    optimizer = torch.optim.Adam(model.parameters(), lr=learning_rate)
    criterion = torch.nn.L1Loss()
    history: list[dict[str, float]] = []

    for epoch in range(1, epochs + 1):
        model.train()
        running_loss = 0.0
        sample_count = 0
        for low_resolution, high_resolution in train_loader:
            low_resolution = low_resolution.to(device)
            high_resolution = high_resolution.to(device)
            optimizer.zero_grad(set_to_none=True)
            prediction = model(low_resolution)
            loss = criterion(prediction, high_resolution)
            loss.backward()
            optimizer.step()
            running_loss += float(loss.detach().item()) * low_resolution.shape[0]
            sample_count += low_resolution.shape[0]

        model.eval()
        validation_loss = 0.0
        with torch.inference_mode():
            for low_resolution, high_resolution in val_loader:
                prediction = model(low_resolution.to(device))
                validation_loss += float(criterion(prediction, high_resolution.to(device)).item())
        validation_loss /= max(1, len(val_loader))
        history.append({
            "epoch": float(epoch),
            "training_l1": running_loss / max(1, sample_count),
            "validation_l1": validation_loss,
        })

    models_root = package_root / "models"
    checkpoint_dir = models_root / "checkpoints"
    checkpoint_dir.mkdir(parents=True, exist_ok=True)
    checkpoint_path = checkpoint_dir / f"{model_id}.pth"
    temporary_path = checkpoint_path.with_suffix(".pth.tmp")
    torch.save({
        "model_state_dict": model.cpu().state_dict(),
        "optimizer_state_dict": optimizer.state_dict(),
        "scale": scale,
        "architecture": "ugee_espcn_v1",
        "seed": seed,
        "epochs": epochs,
        "training_history": history,
        "torch_version": str(torch.__version__),
    }, temporary_path)
    temporary_path.replace(checkpoint_path)

    registry.register({
        "id": model_id,
        "architecture": "ugee_espcn_v1",
        "scale": scale,
        "checkpoint": f"checkpoints/{model_id}.pth",
        "trained": True,
        "epochs": epochs,
        "dataset_images": len(paths),
        "seed": seed,
    })

    return {
        "model_id": model_id,
        "checkpoint": str(checkpoint_path),
        "scale": scale,
        "epochs": epochs,
        "dataset_images": len(paths),
        "training_history": history,
        "device": str(device),
        "device_report": device_report,
        "fine_tuned_from": initial_model_id,
    }
