import tempfile
import unittest
from pathlib import Path

from ugee_ai.worker import handle_request


class WorkerTests(unittest.TestCase):
    def test_diagnostics_reports_protocol(self):
        result = handle_request({"op": "diagnostics"})
        self.assertEqual(result["protocol_version"], 1)
        self.assertIn("selected_device", result)
        self.assertIn("python_version", result)

    def test_frame_upscale_runs_through_worker_and_cache(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            input_path = root / "input.rgba"
            output_path = root / "output.rgba"
            second_output_path = root / "output-cached.rgba"
            width, height = 8, 6
            input_path.write_bytes(bytes([40, 80, 120, 255]) * width * height)
            request = {
                "op": "upscale",
                "input_path": str(input_path),
                "output_path": str(output_path),
                "width": width,
                "height": height,
                "scale": 2,
                "model_id": "baseline:bicubic",
                "preserve_pixel_art": False,
                "tile_size": 64,
                "device": "auto",
            }
            first = handle_request(request)
            self.assertEqual((first["width"], first["height"]), (16, 12))
            self.assertEqual(len(output_path.read_bytes()), 16 * 12 * 4)

            cached_request = {**request, "output_path": str(second_output_path)}
            second = handle_request(cached_request)
            self.assertTrue(second["cache_hit"])
            self.assertEqual(output_path.read_bytes(), second_output_path.read_bytes())

    def test_empty_model_registry_is_valid(self):
        result = handle_request({"op": "list_models"})
        self.assertIn("models", result)
        self.assertIsInstance(result["models"], list)


if __name__ == "__main__":
    unittest.main()
