"""CLI local do Bloco 6: diagnóstico, treinamento e ferramentas de sprites."""
from __future__ import annotations

import argparse
import json
from pathlib import Path

from .device import inspect_devices
from .models import ModelRegistry
from .training import train_espcn
from .profiles import train_pixel_art_upscaler
from . import sprite_pipeline


def _emit(value) -> None:
    print(json.dumps(value, ensure_ascii=False, indent=2, allow_nan=False))


def _sprite_parser(subparsers) -> None:
    sprite = subparsers.add_parser("sprite", help="prepara, remasteriza e valida sprites")
    operations = sprite.add_subparsers(dest="sprite_command", required=True)

    prompt = operations.add_parser("prompt", help="monta as instruções oficiais para a IA gerar sprites")
    prompt.add_argument("--game", required=True)
    prompt.add_argument("--platform", required=True)
    prompt.add_argument("--asset", required=True)
    prompt.add_argument("--asset-kind", default="sprite")
    prompt.add_argument("--profile", default="evolution", choices=("evolution", "evolucao", "evolucao_ia"))
    prompt.add_argument("--view", default="match_reference", choices=("match_reference", "rear", "rear_3_4", "front", "side", "top", "isometric"))
    prompt.add_argument("--count", type=int, default=1)
    prompt.add_argument("--width", type=int, default=None)
    prompt.add_argument("--height", type=int, default=None)
    prompt.add_argument("--reference-description", default=None)
    prompt.add_argument("--requirement", action="append", default=[], help="requisito adicional; pode ser repetido")
    prompt.add_argument("--output", default=None, help="opcional: grava o prompt em UTF-8 num arquivo .txt/.md")

    inspect = operations.add_parser("inspect", help="inspeciona resolução, paleta, alpha e hash")
    inspect.add_argument("image")
    inspect.add_argument("--palette-limit", type=int, default=16)

    remove = operations.add_parser("remove-bg", help="remove fundo conectado às bordas por cor-chave")
    remove.add_argument("image")
    remove.add_argument("output")
    remove.add_argument("--color", required=True, help="cor-chave hexadecimal #RRGGBB")
    remove.add_argument("--tolerance", type=int, default=0)

    extract = operations.add_parser("extract", help="recorta componentes separados por transparência")
    extract.add_argument("image")
    extract.add_argument("output_dir")
    extract.add_argument("--background-color", default=None, help="opcional: remover cor de fundo conectada às bordas")
    extract.add_argument("--tolerance", type=int, default=0)
    extract.add_argument("--alpha-threshold", type=int, default=1)
    extract.add_argument("--min-area", type=int, default=4)
    extract.add_argument("--padding", type=int, default=0)

    slice_parser = operations.add_parser("slice", help="divide uma spritesheet por grade")
    slice_parser.add_argument("image")
    slice_parser.add_argument("output_dir")
    slice_parser.add_argument("--frame-width", type=int, default=None)
    slice_parser.add_argument("--frame-height", type=int, default=None)
    slice_parser.add_argument("--columns", type=int, default=None)
    slice_parser.add_argument("--rows", type=int, default=None)
    slice_parser.add_argument("--animation-name", default="frame", help="prefixo estável do grupo de animação")

    remaster = operations.add_parser("remaster", help="faz upscale de arquivos de imagem extraídos; não gera assets nem cria remaster de jogo")
    remaster.add_argument("input_dir")
    remaster.add_argument("output_dir")
    remaster.add_argument("--scale", type=int, choices=(2, 4), default=2)
    remaster.add_argument("--device", choices=("auto", "cpu", "cuda:0"), default="auto")
    remaster.add_argument("--package-root", default=None, help="raiz python/ que contém models/registry.json")

    atlas = operations.add_parser("atlas", help="monta atlas PNG e manifesto para o Bloco 5")
    atlas.add_argument("input_dir")
    atlas.add_argument("package_root")
    atlas.add_argument("--max-width", type=int, default=2048)
    atlas.add_argument("--max-height", type=int, default=8192)
    atlas.add_argument("--padding", type=int, default=2)
    atlas.add_argument("--pivot-x", type=float, default=0.5)
    atlas.add_argument("--pivot-y", type=float, default=1.0)

    compose = operations.add_parser("compose", help="cria sprites com formas e camadas de imagem a partir de uma receita JSON")
    compose.add_argument("recipe")
    compose.add_argument("output")

    validate = operations.add_parser("validate", help="valida manifesto, textura e retângulos da atlas")
    validate.add_argument("manifest")
    validate.add_argument("--package-root", default=None)

    compare = operations.add_parser("compare", help="calcula métricas de triagem entre duas imagens")
    compare.add_argument("reference")
    compare.add_argument("candidate")


def _run_sprite(args) -> dict:
    operation = args.sprite_command
    if operation == "prompt":
        prompt_text = sprite_pipeline.build_sprite_generation_prompt(
            game_title=args.game,
            platform=args.platform,
            asset_name=args.asset,
            asset_kind=args.asset_kind,
            profile=args.profile,
            view=args.view,
            sprite_count=args.count,
            width=args.width,
            height=args.height,
            reference_description=args.reference_description,
            requirements=args.requirement,
        )
        if args.output:
            destination = Path(args.output).resolve()
            destination.parent.mkdir(parents=True, exist_ok=True)
            if destination.is_symlink():
                raise ValueError("o destino do prompt não pode ser link simbólico")
            destination.write_text(prompt_text + "\n", encoding="utf-8")
            return {
                "prompt_version": sprite_pipeline.SPRITE_GENERATION_PROMPT_VERSION,
                "output": str(destination),
                "characters": len(prompt_text),
                "game": args.game,
                "asset": args.asset,
            }
        return {
            "prompt_version": sprite_pipeline.SPRITE_GENERATION_PROMPT_VERSION,
            "game": args.game,
            "asset": args.asset,
            "prompt": prompt_text,
        }
    if operation == "inspect":
        return sprite_pipeline.inspect_sprite_image(args.image, args.palette_limit)
    if operation == "remove-bg":
        image, source_path = sprite_pipeline._load_image(args.image)
        output, report = sprite_pipeline.remove_background_color(image, args.color, args.tolerance)
        destination = Path(args.output)
        if destination.resolve() == source_path:
            raise ValueError("o arquivo de saída não pode substituir a imagem original")
        destination.parent.mkdir(parents=True, exist_ok=True)
        if destination.is_symlink():
            raise ValueError("o arquivo de saída não pode ser link simbólico")
        output.save(destination, format="PNG", optimize=True)
        return {**report, "output": str(destination), "sha256": sprite_pipeline._sha256(destination)}
    if operation == "extract":
        return sprite_pipeline.extract_sprites(
            args.image,
            args.output_dir,
            background_color=args.background_color,
            tolerance=args.tolerance,
            alpha_threshold=args.alpha_threshold,
            min_area=args.min_area,
            padding=args.padding,
        )
    if operation == "slice":
        return sprite_pipeline.slice_sprite_sheet(
            args.image,
            args.output_dir,
            frame_width=args.frame_width,
            frame_height=args.frame_height,
            columns=args.columns,
            rows=args.rows,
            animation_name=args.animation_name,
        )
    if operation == "remaster":
        return sprite_pipeline.remaster_sprite_directory(
            args.input_dir,
            args.output_dir,
            scale=args.scale,
            device=args.device,
            package_root=args.package_root,
        )
    if operation == "atlas":
        return sprite_pipeline.build_sprite_atlas(
            args.input_dir,
            args.package_root,
            max_width=args.max_width,
            max_height=args.max_height,
            padding=args.padding,
            pivot_x=args.pivot_x,
            pivot_y=args.pivot_y,
        )
    if operation == "compose":
        return sprite_pipeline.compose_sprite(args.recipe, args.output)
    if operation == "validate":
        return sprite_pipeline.validate_sprite_atlas(args.manifest, args.package_root)
    if operation == "compare":
        return sprite_pipeline.compare_sprite_images(args.reference, args.candidate)
    raise ValueError(f"operação de sprite desconhecida: {operation}")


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

    pixel_train = subparsers.add_parser("train-pixel-sr", help="treina ESPCN usando dataset de pixel art e registra content_type=pixel_art")
    pixel_train.add_argument("--dataset", required=True)
    pixel_train.add_argument("--model-id", required=True)
    pixel_train.add_argument("--scale", type=int, choices=(2, 4), default=2)
    pixel_train.add_argument("--epochs", type=int, default=10)
    pixel_train.add_argument("--patch-size", type=int, default=32)
    pixel_train.add_argument("--batch-size", type=int, default=4)
    pixel_train.add_argument("--learning-rate", type=float, default=1e-3)
    pixel_train.add_argument("--seed", type=int, default=2026)
    pixel_train.add_argument("--device", default="auto", choices=("auto", "cpu", "cuda:0"))
    pixel_train.add_argument("--package-root", default=None)
    pixel_train.add_argument("--game-scope", default="atari2600")

    _sprite_parser(subparsers)

    args = parser.parse_args()
    if args.command == "diagnostics":
        result = inspect_devices().to_dict()
    elif args.command == "models":
        result = {"models": ModelRegistry().list_models()}
    elif args.command == "train-pixel-sr":
        result = train_pixel_art_upscaler(
            dataset_dir=args.dataset,
            model_id=args.model_id,
            scale=args.scale,
            epochs=args.epochs,
            patch_size=args.patch_size,
            batch_size=args.batch_size,
            learning_rate=args.learning_rate,
            seed=args.seed,
            device=args.device,
            package_root=args.package_root,
            game_scope=args.game_scope,
        )
    elif args.command == "train-sr":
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
    else:
        result = _run_sprite(args)
    _emit(result)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
