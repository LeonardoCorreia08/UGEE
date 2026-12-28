import json
import tempfile
import unittest
from pathlib import Path

from PIL import Image

from ugee_ai.enduro_compositor import compose_enduro_evolution_frame, detect_enduro_cars

ROOT = Path(__file__).resolve().parents[2]
FIXTURE = Path(__file__).resolve().parent / "fixtures" / "enduro-capture-real.png"
ASSETS = ROOT / "emuladores" / "atari2600" / "evolution" / "enduro"


class EnduroFrameCompositorTests(unittest.TestCase):
    def test_detects_real_enduro_vehicle_silhouettes(self):
        frame = Image.open(FIXTURE)
        cars = detect_enduro_cars(frame)
        roles = {car.role for car in cars}
        self.assertGreaterEqual(len(cars), 4)
        self.assertIn("player", roles)
        self.assertIn("rival-yellow", roles)
        self.assertIn("rival-green", roles)

    def test_composes_real_capture_into_f1_remaster_frame(self):
        with tempfile.TemporaryDirectory() as temp:
            output_path = Path(temp) / "enduro-evolution-frame.png"
            output, report = compose_enduro_evolution_frame(FIXTURE, ASSETS, output_path)
            with Image.open(FIXTURE) as original:
                self.assertEqual(output.size, original.size)
            self.assertTrue(output_path.is_file())
            self.assertGreaterEqual(report["renderedCars"], 4)
            self.assertFalse(report["realtime"])
            self.assertEqual(report["profile"], "evolution")

    def test_does_not_confuse_the_two_road_edge_markers_with_cars(self):
        cars = detect_enduro_cars(Image.open(FIXTURE))
        for car in cars:
            x0, y0, x1, y1 = car.bbox
            self.assertFalse((x1 - x0 >= 100 and y1 - y0 <= 30), car.to_dict())

    def test_accepts_native_libretro_frame_and_upscales_to_hd_output(self):
        with Image.open(FIXTURE) as full_size:
            native = full_size.resize((160, 228), Image.Resampling.NEAREST)
        output, report = compose_enduro_evolution_frame(native, ASSETS)
        self.assertEqual(output.size, (640, 912))
        self.assertEqual(report["analysisFrameSize"], [160, 228])
        self.assertGreaterEqual(report["renderedCars"], 4)

    def test_missing_environment_layer_fails_clearly(self):
        with tempfile.TemporaryDirectory() as temp:
            with self.assertRaisesRegex(FileNotFoundError, "Camada de pista"):
                compose_enduro_evolution_frame(FIXTURE, Path(temp) / "missing")


if __name__ == "__main__":
    unittest.main()
