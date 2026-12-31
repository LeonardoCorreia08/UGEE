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
from .age import AgeEngine, DiskMemory, capture_frame, select_model, MAX_PIXELS

_CACHE = ResultCache(max_bytes=96 * 1024 * 1024)
_PACKAGE_ROOT = Path(__file__).resolve().parent.parent
_AGE: AgeEngine | None = None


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


def _age_request(request: dict) -> dict:
    global _AGE
    op = request["op"]
    if op == "age_open":
        if _AGE is not None:
            raise ValueError("close the active AGE session first")
        if request.get("authorized_assets") is not True:
            raise ValueError("authorization required for supplied frames")
        scale = int(request.get("scale",2))
        model = select_model(scale,"pixel_art") if request.get("neural") is True else None
        disk = DiskMemory(Path(request["cache_path"]),int(request.get("disk_bytes",64*1024*1024))) if request.get("cache_path") else None
        _AGE = AgeEngine(rom_sha256=request["rom_sha256"],core=request["core"],scale=scale,
                         budget_ms=float(request.get("budget_ms",4)),disk=disk,model=model,
                         memory_bytes=int(request.get("memory_bytes",32*1024*1024)))
        return _AGE.stats()
    if _AGE is None:
        raise ValueError("no active AGE session")
    if op == "age_status":
        return _AGE.stats()
    if op == "age_close":
        _AGE.close()
        _AGE = None
        return {"closed": True}
    if op != "age_frame":
        raise ValueError("unknown AGE operation")
    image = None
    if not request.get("duplicate",False):
        width,height = int(request["width"]),int(request["height"])
        fmt = request.get("pixel_format","rgba8")
        pitch = int(request.get("pitch",width*(2 if fmt in {"rgb565","0rgb1555"} else 4)))
        if width<=0 or height<=0 or width*height>MAX_PIXELS or not 0<pitch*height<=64*1024*1024:
            raise ValueError("invalid frame dimensions")
        with Path(request["input_path"]).open("rb") as stream:
            raw=stream.read(pitch*height+1)
        image=capture_frame(raw,width,height,pitch,fmt)
    result,metadata=_AGE.process(image,request["profile"])
    Path(request["output_path"]).write_bytes(result.tobytes())
    return {"width":result.width,"height":result.height,"metadata":metadata}


def handle_request(request: dict) -> dict:
    operation = request.get("op")
    if operation in {"age_open","age_frame","age_status","age_close"}:
        return _age_request(request)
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
    if _AGE is not None:
        _AGE.close()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
