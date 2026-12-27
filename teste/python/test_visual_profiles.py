import tempfile
import unittest
from unittest.mock import patch
from pathlib import Path

from PIL import Image

from ugee_ai.profiles import (
    apply_visual_profile,
    find_pixel_art_model,
    visual_profile_catalog,
    train_pixel_art_upscaler,
)
from ugee_ai.models import ModelRegistry


class VisualProfileTests(unittest.TestCase):
    def test_catalog_has_exactly_four_profiles(self):
        profiles = visual_profile_catalog()
        self.assertEqual(
            [item["id"] for item in profiles],
            ["original", "aprimorado_hd", "crt_classic", "evolution"],
        )

    def test_original_and_crt_are_left_for_wgpu(self):
        source = Image.new("RGBA", (8, 6), (20, 80, 140, 255))
        for profile_id in ("original", "crt_classic"):
            output, metadata = apply_visual_profile(source, profile_id)
            self.assertEqual(output.size, source.size)
            self.assertEqual(output.tobytes(), source.tobytes())
            self.assertEqual(metadata["engine"], "wgpu_renderer")
            self.assertFalse(metadata["ai_applied"])

    def test_enhanced_hd_fallback_scales_without_smearing_pixel_grid(self):
        source = Image.new("RGBA", (4, 4), (0, 0, 0, 255))
        for y in range(4):
            for x in range(4):
                if (x + y) % 2 == 0:
                    source.putpixel((x, y), (255, 255, 255, 255))
        with tempfile.TemporaryDirectory() as directory:
            package_root = Path(directory) / "python"
            (package_root / "models").mkdir(parents=True)
            output, metadata = apply_visual_profile(
                source, "aprimorado_hd", scale=2, package_root=package_root
            )
        self.assertEqual(output.size, (8, 8))
        self.assertFalse(metadata["ai_applied"])
        self.assertTrue(metadata["preserve_pixel_art"])
        self.assertEqual(metadata["engine"], "pixel_art_safe_fallback")
        self.assertIn("nearest-neighbor", metadata["fallback_reason"])

    def test_evolution_does_not_claim_generic_upscale_is_remaster(self):
        source = Image.new("RGBA", (8, 6), (20, 80, 140, 255))
        output, metadata = apply_visual_profile(source, "evolution")
        self.assertEqual(output.size, source.size)
        self.assertTrue(metadata["requires_game_assets"])
        self.assertEqual(metadata["status"], "awaiting_game_asset_pack")

    def test_unknown_profile_and_invalid_scale_are_rejected(self):
        source = Image.new("RGBA", (8, 6), (20, 80, 140, 255))
        with self.assertRaises(ValueError):
            apply_visual_profile(source, "turbo")
        with self.assertRaises(ValueError):
            apply_visual_profile(source, "aprimorado_hd", scale=3)

    def test_pixel_art_model_requires_checkpoint_content_type_and_scale(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory) / "python"
            registry = ModelRegistry(root)
            models_root = root / "models" / "checkpoints"
            models_root.mkdir(parents=True)
            (models_root / "general.pth").write_bytes(b"test")
            (models_root / "pixel-x2.pth").write_bytes(b"test")
            registry.register({
                "id": "general-x2", "scale": 2, "content_type": "photographic",
                "checkpoint": "checkpoints/general.pth",
            })
            registry.register({
                "id": "pixel-art-x2", "scale": 2, "content_type": "pixel_art",
                "checkpoint": "checkpoints/pixel-x2.pth",
            })
            self.assertEqual(find_pixel_art_model(registry, 2)["id"], "pixel-art-x2")
            self.assertIsNone(find_pixel_art_model(registry, 4))

    def test_uses_neural_model_only_when_registered_for_pixel_art(self):
        source = Image.new("RGBA", (4, 4), (50, 100, 150, 255))
        with tempfile.TemporaryDirectory() as directory:
            package_root = Path(directory) / "python"
            models_root = package_root / "models" / "checkpoints"
            models_root.mkdir(parents=True)
            (models_root / "pixel-x2.pth").write_bytes(b"checkpoint")
            registry = ModelRegistry(package_root)
            registry.register({
                "id": "pixel-art-x2",
                "scale": 2,
                "content_type": "pixel_art",
                "checkpoint": "checkpoints/pixel-x2.pth",
            })
            with patch("ugee_ai.profiles.upscale_image") as upscale:
                upscale.return_value = (
                    Image.new("RGBA", (8, 8), (60, 110, 160, 255)),
                    {"engine": "pytorch_espcn", "device": "cpu"},
                )
                output, metadata = apply_visual_profile(
                    source, "aprimorado_hd", scale=2, package_root=package_root
                )
            self.assertEqual(output.size, (8, 8))
            self.assertTrue(metadata["ai_applied"])
            self.assertEqual(metadata["model_id"], "pixel-art-x2")
            self.assertEqual(upscale.call_args.kwargs["preserve_pixel_art"], False)

    def test_training_helper_marks_model_as_pixel_art(self):
        with tempfile.TemporaryDirectory() as directory:
            package_root = Path(directory) / "python"
            checkpoints = package_root / "models" / "checkpoints"
            checkpoints.mkdir(parents=True)
            def fake_train(**kwargs):
                checkpoint = checkpoints / "trained-x2.pth"
                checkpoint.write_bytes(b"weights")
                registry = ModelRegistry(package_root)
                registry.register({
                    "id": kwargs["model_id"],
                    "scale": kwargs["scale"],
                    "checkpoint": "checkpoints/trained-x2.pth",
                })
                return {"model_id": kwargs["model_id"], "checkpoint": str(checkpoint)}
            with patch("ugee_ai.training.train_espcn", side_effect=fake_train):
                result = train_pixel_art_upscaler(
                    dataset_dir=Path(directory) / "dataset",
                    model_id="ugee-test-pixel-x2",
                    scale=2,
                    package_root=package_root,
                )
            self.assertEqual(result["content_type"], "pixel_art")
            self.assertEqual(result["game_scope"], "atari2600")
            entries = ModelRegistry(package_root).entries()
            self.assertEqual(entries[0]["content_type"], "pixel_art")


if __name__ == "__main__":
    unittest.main()

