import tempfile
import unittest
from pathlib import Path

from PIL import Image
from unittest.mock import patch

try:
    import torch
except Exception:
    torch = None

from ugee_ai.image_ops import enhance_image, read_rgba, upscale_image, write_rgba
from ugee_ai.models import ModelRegistry, build_espcn


class ImageOperationTests(unittest.TestCase):
    def test_rgba_roundtrip(self):
        with tempfile.TemporaryDirectory() as directory:
            raw_path = Path(directory) / "frame.rgba"
            source = Image.new("RGBA", (4, 3), (10, 20, 30, 200))
            raw_path.write_bytes(source.tobytes())
            result = read_rgba(raw_path, 4, 3)
            self.assertEqual(result.size, (4, 3))
            self.assertEqual(result.getpixel((0, 0)), (10, 20, 30, 200))

    def test_pixel_art_upscale_uses_nearest_and_keeps_alpha(self):
        source = Image.new("RGBA", (3, 2), (255, 0, 0, 90))
        output, metadata = upscale_image(source, 2, preserve_pixel_art=True)
        self.assertEqual(output.size, (6, 4))
        self.assertEqual(output.getpixel((0, 0)), (255, 0, 0, 90))
        self.assertEqual(metadata["engine"], "pixel_art_nearest")

    def test_baseline_upscale_is_explicit(self):
        source = Image.new("RGBA", (8, 8), (30, 40, 50, 255))
        output, metadata = upscale_image(source, 4, model_id="baseline:bicubic")
        self.assertEqual(output.size, (32, 32))
        self.assertEqual(metadata["engine"], "pillow_resampling")

    def test_enhancement_preserves_dimensions_and_alpha(self):
        source = Image.new("RGBA", (12, 10), (20, 40, 80, 123))
        output, metadata = enhance_image(source)
        self.assertEqual(output.size, source.size)
        self.assertEqual(output.getchannel("A").getpixel((0, 0)), 123)
        self.assertEqual(metadata["operation"], "enhance")

    @unittest.skipIf(torch is None, "PyTorch não instalado no ambiente de teste")
    def test_neural_upscale_can_run_on_cpu(self):
        with tempfile.TemporaryDirectory() as directory:
            package_root = Path(directory) / "python"
            checkpoint_dir = package_root / "models" / "checkpoints"
            checkpoint_dir.mkdir(parents=True)
            checkpoint = checkpoint_dir / "test-espcn-x2.pth"
            torch.save({"model_state_dict": build_espcn(2).state_dict()}, checkpoint)
            registry = ModelRegistry(package_root)
            registry.register({
                "id": "test-espcn-x2",
                "architecture": "ugee_espcn_v1",
                "scale": 2,
                "checkpoint": "checkpoints/test-espcn-x2.pth",
            })
            source = Image.new("RGBA", (16, 16), (80, 120, 200, 255))
            with patch("ugee_ai.image_ops.ModelRegistry", return_value=registry):
                output, metadata = upscale_image(
                    source,
                    2,
                    model_id="test-espcn-x2",
                    device="cpu",
                )
            self.assertEqual(output.size, (32, 32))
            self.assertEqual(metadata["device"], "cpu")
            self.assertEqual(metadata["engine"], "pytorch_espcn")

    def test_invalid_scale_is_rejected(self):
        with self.assertRaises(ValueError):
            upscale_image(Image.new("RGBA", (2, 2)), 3)


if __name__ == "__main__":
    unittest.main()
