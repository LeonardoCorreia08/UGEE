import unittest
from PIL import Image

from ugee_ai.metrics import psnr, ssim_global


class MetricsTests(unittest.TestCase):
    def test_identical_images_have_perfect_metrics(self):
        image = Image.new("RGB", (16, 16), (80, 120, 160))
        self.assertEqual(psnr(image, image), float("inf"))
        self.assertAlmostEqual(ssim_global(image, image), 1.0, places=6)

    def test_different_dimensions_are_rejected(self):
        a = Image.new("RGB", (8, 8))
        b = Image.new("RGB", (9, 8))
        with self.assertRaises(ValueError):
            psnr(a, b)
        with self.assertRaises(ValueError):
            ssim_global(a, b)


if __name__ == "__main__":
    unittest.main()
