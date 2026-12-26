"""Detecção de aceleradores PyTorch com fallback automático e seguro para CPU."""
from __future__ import annotations

from dataclasses import asdict, dataclass
from typing import Any


@dataclass(frozen=True)
class DeviceReport:
    torch_installed: bool
    torch_version: str | None
    cuda_available: bool
    selected_device: str
    devices: tuple[dict[str, Any], ...]
    fallback_reason: str | None = None
    accelerator_available: bool = False

    def to_dict(self) -> dict[str, Any]:
        return asdict(self)


def _torch_module():
    try:
        import torch
        return torch
    except Exception:
        return None


def _probe(torch, device_name: str) -> bool:
    """Faz uma alocação real para não confiar apenas no sinalizador is_available()."""
    tensor = torch.zeros((1,), device=device_name)
    del tensor
    return True


def _cuda_devices(torch, errors: list[str]) -> list[dict[str, Any]]:
    cuda = getattr(torch, "cuda", None)
    if cuda is None:
        return []
    try:
        if not cuda.is_available():
            return []
        count = int(cuda.device_count())
        found = []
        for index in range(count):
            device_name = f"cuda:{index}"
            try:
                _probe(torch, device_name)
                props = cuda.get_device_properties(index)
                found.append({
                    "backend": "cuda",
                    "index": index,
                    "name": str(getattr(props, "name", f"CUDA device {index}")),
                    "total_memory": int(getattr(props, "total_memory", 0)),
                    "capability": f"{getattr(props, 'major', '?')}.{getattr(props, 'minor', '?')}",
                })
            except Exception as error:
                errors.append(f"{device_name} não inicializou: {error}")
        return found
    except Exception as error:
        errors.append(f"detecção CUDA falhou: {error}")
        return []


def _xpu_devices(torch, errors: list[str]) -> list[dict[str, Any]]:
    xpu = getattr(torch, "xpu", None)
    if xpu is None:
        return []
    try:
        if not xpu.is_available():
            return []
        count = int(xpu.device_count())
        found = []
        for index in range(count):
            device_name = f"xpu:{index}"
            try:
                _probe(torch, device_name)
                props = xpu.get_device_properties(index)
                name = getattr(props, "name", None)
                if not name and hasattr(xpu, "get_device_name"):
                    name = xpu.get_device_name(index)
                found.append({
                    "backend": "xpu",
                    "index": index,
                    "name": str(name or f"XPU device {index}"),
                    "total_memory": int(getattr(props, "total_memory", 0)),
                    "capability": None,
                })
            except Exception as error:
                errors.append(f"{device_name} não inicializou: {error}")
        return found
    except Exception as error:
        errors.append(f"detecção XPU falhou: {error}")
        return []


def _mps_device(torch, errors: list[str]) -> list[dict[str, Any]]:
    backends = getattr(torch, "backends", None)
    mps = getattr(backends, "mps", None) if backends is not None else None
    if mps is None:
        return []
    try:
        if not mps.is_available():
            return []
        _probe(torch, "mps")
        return [{
            "backend": "mps",
            "index": 0,
            "name": "Apple Metal Performance Shaders",
            "total_memory": 0,
            "capability": None,
        }]
    except Exception as error:
        errors.append(f"MPS não inicializou: {error}")
        return []


def _normalize_preference(preference: str) -> str:
    return (preference or "auto").strip().lower()


def inspect_devices(preference: str = "auto") -> DeviceReport:
    """Seleciona CUDA, XPU ou MPS quando utilizável; caso contrário seleciona CPU."""
    torch = _torch_module()
    if torch is None:
        return DeviceReport(
            torch_installed=False,
            torch_version=None,
            cuda_available=False,
            selected_device="cpu:baseline",
            devices=(),
            fallback_reason=(
                "PyTorch não instalado; operações convencionais de imagem continuam disponíveis. "
                "Instale o runtime CPU para habilitar também modelos neurais em CPU."
            ),
            accelerator_available=False,
        )

    errors: list[str] = []
    devices = _cuda_devices(torch, errors)
    devices.extend(_xpu_devices(torch, errors))
    devices.extend(_mps_device(torch, errors))
    cuda_available = any(item["backend"] == "cuda" for item in devices)
    accelerator_available = bool(devices)

    requested = _normalize_preference(preference)
    available_names = {
        f"{item['backend']}:{item['index']}" for item in devices
    }
    if any(item["backend"] == "mps" for item in devices):
        available_names.add("mps")

    fallback_reason = "; ".join(errors) if errors else None
    if requested == "cpu":
        selected = "cpu"
    elif requested == "auto":
        selected = "cpu"
        # Ordem de preferência: CUDA/NVIDIA, Intel XPU, Apple MPS, CPU.
        for backend in ("cuda", "xpu"):
            match = next((item for item in devices if item["backend"] == backend), None)
            if match is not None:
                selected = f"{backend}:{match['index']}"
                break
        if selected == "cpu" and "mps" in available_names:
            selected = "mps"
        if selected == "cpu" and not accelerator_available:
            fallback_reason = fallback_reason or "Nenhum acelerador compatível foi encontrado; usando CPU."
    elif requested in {"cuda", "xpu"}:
        match = next((item for item in devices if item["backend"] == requested), None)
        if match is not None:
            selected = f"{requested}:{match['index']}"
        else:
            selected = "cpu"
            fallback_reason = fallback_reason or (
                f"Acelerador '{requested}' indisponível; usando CPU."
            )
    elif requested in available_names:
        selected = requested
    else:
        selected = "cpu"
        fallback_reason = fallback_reason or (
            f"Dispositivo solicitado '{requested}' indisponível; usando CPU."
        )

    return DeviceReport(
        torch_installed=True,
        torch_version=str(getattr(torch, "__version__", "desconhecida")),
        cuda_available=cuda_available,
        selected_device=selected,
        devices=tuple(devices),
        fallback_reason=fallback_reason,
        accelerator_available=accelerator_available,
    )


def resolve_torch_device(preference: str = "auto", allow_cpu_fallback: bool = True):
    """Retorna torch.device; o padrão prefere acelerador e sempre aceita CPU fallback."""
    torch = _torch_module()
    if torch is None:
        raise RuntimeError(
            "PyTorch não está instalado. Instale python\\install-ai-cpu.ps1 para habilitar "
            "modelos neurais em CPU ou o instalador de acelerador compatível."
        )

    report = inspect_devices(preference)
    selected = report.selected_device
    if selected == "cpu:baseline":
        raise RuntimeError("PyTorch não está instalado.")
    if selected == "cpu" and not allow_cpu_fallback and _normalize_preference(preference) != "cpu":
        raise RuntimeError(report.fallback_reason or "Nenhum acelerador disponível e fallback CPU desativado.")
    return torch.device(selected), report.to_dict()
