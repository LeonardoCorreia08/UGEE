import tempfile
import unittest
from pathlib import Path

try:
    import torch  # noqa: F401
except Exception:
    torch = None

from PIL import Image
from ugee_ai.models import ModelRegistry, load_model
from ugee_ai.training import train_espcn


@unittest.skipIf(torch is None, "PyTorch não instalado no ambiente de teste")
class TrainingTests(unittest.TestCase):
    def test_one_epoch_creates_loadable_checkpoint(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            dataset = root / "dataset"
            package_root = root / "python"
            dataset.mkdir()
            (package_root / "models").mkdir(parents=True)
            Image.new("RGB", (32, 32), (90, 40, 150)).save(dataset / "a.png")
            Image.new("RGB", (32, 32), (20, 160, 100)).save(dataset / "b.png")
            result = train_espcn(
                dataset_dir=dataset,
                model_id="test-espcn-x2",
                scale=2,
                epochs=1,
                patch_size=8,
                batch_size=1,
                seed=12,
                device_preference="cpu",
                package_root=package_root,
            )
            self.assertTrue(Path(result["checkpoint"]).is_file())
            fine_tuned = train_espcn(
                dataset_dir=dataset,
                model_id="test-espcn-x2-ft",
                initial_model_id="test-espcn-x2",
                scale=2,
                epochs=1,
                patch_size=8,
                batch_size=1,
                seed=13,
                device_preference="cpu",
                package_root=package_root,
            )
            model, entry = load_model("test-espcn-x2-ft", "cpu", ModelRegistry(package_root))
            self.assertEqual(entry["scale"], 2)
            self.assertEqual(fine_tuned["fine_tuned_from"], "test-espcn-x2")
            self.assertIsNotNone(model)


if __name__ == "__main__":
    unittest.main()
