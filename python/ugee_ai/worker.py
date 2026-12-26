"""Worker JSON Lines persistente consumido pelo crate Rust ugee-ai."""
from __future__ import annotations

import json
import platform
import sys
import traceback
from pathlib import Path

import numpy as np
import PIL

from . import PROTOCOL_VERSION, __version__
from .device import inspect_devices
from .image_ops import process_frame_request
from .inference import ResultCache
from .models import ModelRegistry
from .training import train_espcn

_CACHE = ResultCache(max_bytes=96 * 1024 * 1024)
_PACKAGE_ROOT = Path(__file__).resolve().parent.parent


def _diagnostics() -> dict:
    report = inspect_devices("auto").to_dict()
    return {
        "protocol_version": PROTOCOL_VERSION,
        "ugee_ai_version": __version__,
        "python_version": platform.python_version(),
        "platform": platform.platform(),
        "numpy_version": np.__version__,
        "pillow_version": PIL.__version__,
        **report,
        "cache_max_bytes": _CACHE.max_bytes,
    }


def _image_request(request: dict) -> dict:
    input_path = Path(request["input_path"])
    raw_input = input_path.read_bytes()
    options = {key: value for key, value in request.items() if key not in {"id", "input_path", "output_path"}}
    model_id = request.get("model_id")
    model_version = None
    if model_id and not str(model_id).startswith("baseline:"):
        try:
            entry = ModelRegistry(_PACKAGE_ROOT).resolve(str(model_id))
            stat = entry["checkpoint_path"].stat()
            model_version = [stat.st_size, stat.st_mtime_ns]
        except Exception:
            # O erro de registro será reportado pela operação; não mascara a validação.
            model_version = "missing"
    options["model_version"] = model_version
    key = _CACHE.make_key(raw_input, options)
    cached = _CACHE.get(key)
    if cached is not None:
        output_width = int(request["width"])
        output_height = int(request["height"])
        scale = int(request.get("scale", 1))
        output_width *= scale
        output_height *= scale
        Path(request["output_path"]).write_bytes(cached)
        return {
            "width": output_width,
            "height": output_height,
            "cache_hit": True,
            "metadata": {"engine": "cached_result", "model_id": model_id},
        }

    result = process_frame_request(request)
    _CACHE.put(key, Path(request["output_path"]).read_bytes())
    result["cache_hit"] = False
    return result


def handle_request(request: dict) -> dict:
    operation = request.get("op")
    if operation == "diagnostics":
        return _diagnostics()
    if operation == "list_models":
        return {"models": ModelRegistry(_PACKAGE_ROOT).list_models()}
    if operation in {"upscale", "reconstruct_texture", "enhance"}:
        return _image_request(request)
    if operation == "train_super_resolution":
        return train_espcn(
            dataset_dir=request["dataset_dir"],
            model_id=request["output_model_id"],
            scale=int(request.get("scale", 2)),
            epochs=int(request.get("epochs", 10)),
            patch_size=int(request.get("patch_size", 32)),
            batch_size=int(request.get("batch_size", 4)),
            learning_rate=float(request.get("learning_rate", 1e-3)),
            seed=int(request.get("seed", 2026)),
            device_preference=request.get("device", "auto"),
            initial_model_id=request.get("initial_model_id"),
        )
    if operation == "clear_cache":
        _CACHE.clear()
        return {"cleared": True}
    raise ValueError(f"operação desconhecida: {operation}")


def main() -> int:
    # stdout é reservado exclusivamente ao protocolo. Logs e tracebacks vão para stderr.
    print(json.dumps({"type": "ready", "protocol": PROTOCOL_VERSION}), flush=True)
    for line in sys.stdin:
        line = line.strip()
        if not line:
            continue
        request_id = 0
        try:
            request = json.loads(line)
            request_id = int(request.get("id", 0))
            result = handle_request(request)
            response = {"id": request_id, "ok": True, "result": result}
        except Exception as error:
            traceback.print_exc(file=sys.stderr)
            response = {"id": request_id, "ok": False, "error": f"{type(error).__name__}: {error}"}
        print(json.dumps(response, ensure_ascii=False, separators=(",", ":")), flush=True)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
