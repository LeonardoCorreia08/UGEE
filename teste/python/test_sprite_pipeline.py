import json
import sys
import tempfile
import types
import unittest
from pathlib import Path
from unittest.mock import patch

from PIL import Image, ImageDraw

from ugee_ai.sprite_pipeline import (
    build_sprite_atlas,
    build_sprite_generation_prompt,
    compare_sprite_images,
    compose_sprite,
    extract_sprites,
    inspect_sprite_image,
    remove_background_color,
    remaster_sprite_directory,
    slice_sprite_sheet,
    validate_sprite_atlas,
)


class SpritePipelineTests(unittest.TestCase):
    def test_enduro_vehicle_prompt_requires_formula_one_monoposto_design(self):
        prompt = build_sprite_generation_prompt(
            "Enduro", "Atari 2600", "car-player-blue", asset_kind="vehicle",
            view="rear_3_4", sprite_count=5,
            reference_description="Monopostos amarelo e branco com rodas expostas e cockpit aberto.",
        )
        self.assertIn("monopostos de corrida no estilo Fórmula 1", prompt)
        self.assertIn("PROIBIDO: sedãs", prompt)
        self.assertIn("rodas expostas", prompt)
        self.assertIn("carro do jogador deve ser azul", prompt)
        self.assertIn("transparência RGBA verdadeira", prompt)
        self.assertIn("não substitua sprites por uma captura de tela completa", prompt)

    def test_generic_game_prompt_does_not_force_formula_one_cars(self):
        prompt = build_sprite_generation_prompt(
            "Sonic the Hedgehog", "Mega Drive", "player-character", asset_kind="character"
        )
        self.assertIn("Sonic the Hedgehog", prompt)
        self.assertNotIn("monopostos de corrida no estilo Fórmula 1", prompt)
        self.assertIn("Preserve a identidade", prompt)

    def test_only_evolution_ai_can_create_sprite_generation_prompts(self):
        prompt = build_sprite_generation_prompt(
            "Enduro", "Atari 2600", "car-player-blue", profile="evolution"
        )
        self.assertIn("Perfil visual: Evolução IA", prompt)
        for profile in ("original", "aprimorado_hd", "crt_classic"):
            with self.subTest(profile=profile):
                with self.assertRaisesRegex(ValueError, "somente Evolução IA"):
                    build_sprite_generation_prompt(
                        "Enduro", "Atari 2600", "car-player-blue", profile=profile
                    )

    def test_sprite_generation_prompt_validates_sheet_dimensions_and_count(self):
        with self.assertRaisesRegex(ValueError, "informados juntos"):
            build_sprite_generation_prompt(
                "Enduro", "Atari 2600", "car-player-blue", width=128
            )
        with self.assertRaisesRegex(ValueError, "sprite_count"):
            build_sprite_generation_prompt(
                "Enduro", "Atari 2600", "car-player-blue", sprite_count=0
            )

    def test_inspect_reports_dimensions_alpha_palette_and_hash(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "source.png"
            image = Image.new("RGBA", (5, 4), (10, 20, 30, 255))
            image.putpixel((0, 0), (0, 0, 0, 0))
            image.save(path)
            report = inspect_sprite_image(path)
            self.assertEqual((report["width"], report["height"]), (5, 4))
            self.assertEqual(report["alpha"]["transparent_pixels"], 1)
            self.assertEqual(len(report["sha256"]), 64)
            self.assertEqual(report["content_bounds"], [0, 0, 5, 4])

    def test_background_removal_is_edge_connected_only(self):
        image = Image.new("RGBA", (7, 7), (0, 255, 0, 255))
        draw = ImageDraw.Draw(image)
        draw.rectangle((1, 1, 5, 5), fill=(255, 0, 0, 255))
        image.putpixel((3, 3), (0, 255, 0, 255))
        output, report = remove_background_color(image, "#00ff00", tolerance=0)
        self.assertEqual(output.getpixel((0, 0))[3], 0)
        self.assertEqual(output.getpixel((3, 3)), (0, 255, 0, 255))
        self.assertGreater(report["removed_pixels"], 0)

    def test_extract_finds_separate_alpha_components_and_writes_manifest(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            source = root / "sheet.png"
            image = Image.new("RGBA", (12, 8), (0, 0, 0, 0))
            draw = ImageDraw.Draw(image)
            draw.rectangle((1, 1, 3, 3), fill=(255, 0, 0, 255))
            draw.rectangle((8, 2, 10, 5), fill=(0, 0, 255, 255))
            image.save(source)
            output = root / "extracted"
            report = extract_sprites(source, output, min_area=2)
            self.assertEqual(len(report["sprites"]), 2)
            self.assertTrue((output / "sprite_0001.png").is_file())
            self.assertTrue((output / "sprites.json").is_file())

    def test_slice_sprite_sheet_creates_named_ordered_animation_frames(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            source = root / "animation.png"
            image = Image.new("RGBA", (8, 4), (0, 0, 0, 0))
            draw = ImageDraw.Draw(image)
            draw.rectangle((0, 0, 3, 3), fill=(255, 0, 0, 255))
            draw.rectangle((4, 0, 7, 3), fill=(0, 0, 255, 255))
            image.save(source)
            output = root / "frames"
            report = slice_sprite_sheet(
                source, output, frame_width=4, frame_height=4, animation_name="run"
            )
            self.assertEqual(len(report["frames"]), 2)
            self.assertEqual(report["frames"][0]["animation"], "run")
            self.assertEqual(report["frames"][1]["frame_index"], 1)
            self.assertEqual(Image.open(output / "run_0001.png").getpixel((0, 0)), (0, 0, 255, 255))

    def test_atlas_manifest_matches_renderer_schema_and_keeps_animation_indices(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            sprites = root / "sprites"
            sprites.mkdir()
            Image.new("RGBA", (8, 6), (255, 0, 0, 255)).save(sprites / "car.png")
            Image.new("RGBA", (5, 9), (0, 255, 0, 180)).save(sprites / "run_0000.png")
            Image.new("RGBA", (5, 9), (0, 0, 255, 180)).save(sprites / "run_0001.png")
            package = root / "package"
            result = build_sprite_atlas(sprites, package, max_width=64, padding=2)
            self.assertEqual(result["sprite_count"], 3)
            manifest_path = Path(result["manifest"])
            manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
            self.assertEqual(manifest["format"], "ugee-sprite-atlas")
            self.assertEqual(manifest["texture"], "assets/atlas.png")
            frames = [item for item in manifest["sprites"] if item.get("animation") == "run"]
            self.assertEqual([item["frameIndex"] for item in frames], [0, 1])
            validation = validate_sprite_atlas(manifest_path, package)
            self.assertTrue(validation["valid"])
            self.assertEqual(validation["sprites_checked"], 3)

    def test_atlas_builder_rejects_boolean_pivots_and_oversized_animation_index(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            sprites = root / "sprites"
            sprites.mkdir()
            Image.new("RGBA", (2, 2), (255, 0, 0, 255)).save(sprites / "idle.png")
            with self.assertRaisesRegex(ValueError, "pivôs"):
                build_sprite_atlas(sprites, root / "package-a", pivot_x=True)

            Image.new("RGBA", (2, 2), (0, 255, 0, 255)).save(sprites / "run_4294967296.png")
            with self.assertRaisesRegex(ValueError, "u32"):
                build_sprite_atlas(sprites, root / "package-b")

    def test_atlas_validator_rejects_boolean_format_version_and_missing_pivots(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            texture = root / "atlas.png"
            Image.new("RGBA", (16, 16), (0, 0, 0, 0)).save(texture)
            base = {
                "format": "ugee-sprite-atlas", "formatVersion": 1,
                "texture": "atlas.png", "width": 16, "height": 16,
                "sprites": [{"id": "hero", "x": 1, "y": 1, "width": 4, "height": 4, "pivotX": 0.5, "pivotY": 1.0}],
            }
            manifest = root / "atlas.json"
            manifest.write_text(json.dumps({**base, "formatVersion": True}), encoding="utf-8")
            with self.assertRaisesRegex(ValueError, "formatVersion"):
                validate_sprite_atlas(manifest, root)
            base["sprites"][0].pop("pivotY")
            manifest.write_text(json.dumps(base), encoding="utf-8")
            with self.assertRaisesRegex(ValueError, "pivotY"):
                validate_sprite_atlas(manifest, root)

    def test_atlas_validator_rejects_modified_texture_hash(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            sprites = root / "sprites"
            sprites.mkdir()
            Image.new("RGBA", (4, 4), (255, 0, 0, 255)).save(sprites / "hero.png")
            result = build_sprite_atlas(sprites, root / "package")
            manifest_path = Path(result["manifest"])
            texture_path = Path(result["texture"])
            texture = Image.open(texture_path).convert("RGBA")
            texture.putpixel((0, 0), (0, 0, 0, 255))
            texture.save(texture_path)
            with self.assertRaisesRegex(ValueError, "SHA-256"):
                validate_sprite_atlas(manifest_path, root / "package")

    def test_atlas_validator_rejects_overlapping_or_out_of_bounds_rectangles(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            Image.new("RGBA", (32, 16), (0, 0, 0, 0)).save(root / "atlas.png")
            manifest = {
                "format": "ugee-sprite-atlas", "formatVersion": 1,
                "texture": "atlas.png", "width": 32, "height": 16,
                "sprites": [
                    {"id": "one", "x": 1, "y": 1, "width": 10, "height": 10, "pivotX": 0.5, "pivotY": 1.0},
                    {"id": "two", "x": 5, "y": 5, "width": 10, "height": 10, "pivotX": 0.5, "pivotY": 1.0},
                ],
            }
            path = root / "atlas.json"
            path.write_text(json.dumps(manifest), encoding="utf-8")
            with self.assertRaisesRegex(ValueError, "se sobrepõem"):
                validate_sprite_atlas(path, root)
            manifest["sprites"][1]["x"] = 25
            path.write_text(json.dumps(manifest), encoding="utf-8")
            with self.assertRaisesRegex(ValueError, "ultrapassa"):
                validate_sprite_atlas(path, root)

    def test_remaster_applies_hd_and_preserves_alpha(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            source_dir = root / "source"
            source_dir.mkdir()
            source_image = Image.new("RGBA", (4, 3), (255, 0, 0, 120))
            source_image.save(source_dir / "hero.png")
            package_root = root / "python"
            (package_root / "models").mkdir(parents=True)
            output_dir = root / "hd"

            # A ferramenta chama o contrato já existente do Bloco 6. Isolamos
            # esse contrato aqui para validar caminhos, metadados e preservação alfa.
            fake_profiles = types.ModuleType("ugee_ai.profiles")
            def fake_apply(image, profile_id, **kwargs):
                scaled = image.resize((image.width * kwargs["scale"], image.height * kwargs["scale"]), Image.Resampling.NEAREST)
                return scaled, {"profile": profile_id, "ai_applied": False, "engine": "test_nearest"}
            fake_profiles.apply_visual_profile = fake_apply
            with patch.dict(sys.modules, {"ugee_ai.profiles": fake_profiles}):
                report = remaster_sprite_directory(
                    source_dir, output_dir, scale=2, package_root=package_root
                )
            result = Image.open(output_dir / "hero.png").convert("RGBA")
            self.assertEqual(result.size, (8, 6))
            self.assertEqual(result.getpixel((0, 0))[3], 120)
            self.assertEqual(report["profile"], "aprimorado_hd")
            self.assertFalse(report["items"][0]["metadata"]["ai_applied"])

    def test_remove_bg_command_refuses_to_overwrite_original_image(self):
        from argparse import Namespace
        from ugee_ai.cli import _run_sprite

        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            source = root / "source.png"
            original = Image.new("RGBA", (3, 3), (0, 255, 0, 255))
            original.putpixel((1, 1), (255, 0, 0, 255))
            original.save(source)
            original_bytes = source.read_bytes()
            args = Namespace(
                sprite_command="remove-bg", image=str(source), output=str(source),
                color="#00ff00", tolerance=0,
            )
            with self.assertRaisesRegex(ValueError, "substituir a imagem original"):
                _run_sprite(args)
            self.assertEqual(source.read_bytes(), original_bytes)

    def test_compose_creates_sprite_from_image_layers_and_vector_shapes(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            base = Image.new("RGBA", (2, 2), (255, 0, 0, 255))
            overlay = Image.new("RGBA", (1, 1), (0, 0, 255, 128))
            base.save(root / "base.png")
            overlay.save(root / "overlay.png")
            recipe = {
                "format": "ugee-sprite-composition", "width": 12, "height": 12,
                "layers": [
                    {"image": "base.png", "x": 1, "y": 1, "scale": 2},
                    {"image": "overlay.png", "x": 3, "y": 3, "scale": 2, "opacity": 200},
                    {"shape": "ellipse", "x": 7, "y": 1, "width": 4, "height": 4, "fill": "#00ff00"},
                    {"shape": "polygon", "points": [[1, 8], [4, 8], [2, 11]], "fill": [255, 255, 0, 255]},
                ],
            }
            recipe_path = root / "recipe.json"
            recipe_path.write_text(json.dumps(recipe), encoding="utf-8")
            output_path = root / "created.png"
            report = compose_sprite(recipe_path, output_path)
            result = Image.open(output_path).convert("RGBA")
            self.assertEqual(result.size, (12, 12))
            self.assertEqual(report["layers_composed"], 4)
            self.assertEqual(result.getpixel((1, 1)), (255, 0, 0, 255))
            self.assertEqual(result.getpixel((8, 2)), (0, 255, 0, 255))
            self.assertGreater(result.getpixel((2, 9))[3], 0)

    def test_compare_aligns_different_resolutions_and_labels_metrics_as_triage(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            reference = Image.new("RGBA", (8, 8), (30, 50, 70, 255))
            candidate = reference.resize((16, 16), Image.Resampling.NEAREST)
            reference_path, candidate_path = root / "ref.png", root / "candidate.png"
            reference.save(reference_path)
            candidate.save(candidate_path)
            report = compare_sprite_images(reference_path, candidate_path)
            self.assertFalse(report["same_dimensions"])
            self.assertEqual(report["comparison_dimensions"], {"width": 8, "height": 8})
            self.assertIn("triagem", report["interpretation"])


if __name__ == "__main__":
    unittest.main()
