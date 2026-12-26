"""Comandos locais para diagnóstico e treino de modelos."""
from __future__ import annotations

import argparse
import json

from .device import inspect_devices
from .models import ModelRegistry
from .training import train_espcn


def main() -> int:
    parser = argparse.ArgumentParser(prog="ugee-ai")
    subparsers = parser.add_subparsers(dest="command", required=True)

    subparsers.add_parser("diagnostics", help="detecta Python, PyTorch e dispositivos")
    subparsers.add_parser("models", help="lista modelos registrados")

    train = subparsers.add_parser("train-sr", help="treina um ESPCN 2x/4x")
    train.add_argument("--dataset", required=True)
    train.add_argument("--model-id", required=True)
    train.add_argument("--initial-model-id", default=None, help="modelo registrado para fine-tuning")
    train.add_argument("--scale", type=int, choices=(2, 4), default=2)
    train.add_argument("--epochs", type=int, default=10)
    train.add_argument("--patch-size", type=int, default=32)
    train.add_argument("--batch-size", type=int, default=4)
    train.add_argument("--learning-rate", type=float, default=1e-3)
    train.add_argument("--seed", type=int, default=2026)
    train.add_argument("--device", default="auto", choices=("auto", "cpu", "cuda:0"))

    args = parser.parse_args()
    if args.command == "diagnostics":
        result = inspect_devices().to_dict()
    elif args.command == "models":
        result = {"models": ModelRegistry().list_models()}
    else:
        result = train_espcn(
            dataset_dir=args.dataset,
            model_id=args.model_id,
            scale=args.scale,
            epochs=args.epochs,
            patch_size=args.patch_size,
            batch_size=args.batch_size,
            learning_rate=args.learning_rate,
            seed=args.seed,
            device_preference=args.device,
            initial_model_id=args.initial_model_id,
        )
    print(json.dumps(result, ensure_ascii=False, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
