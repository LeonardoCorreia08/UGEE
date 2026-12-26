import unittest

try:
    import torch
except Exception:
    torch = None

from ugee_ai.models import build_espcn
from ugee_ai.inference import tiled_forward


@unittest.skipIf(torch is None, "PyTorch não instalado no ambiente de teste")
class ModelTests(unittest.TestCase):
    def test_espcn_output_dimensions_2x(self):
        model = build_espcn(2).eval()
        source = torch.rand((1, 3, 16, 20))
        with torch.inference_mode():
            result = model(source)
        self.assertEqual(tuple(result.shape), (1, 3, 32, 40))

    def test_tiled_inference_dimensions(self):
        model = build_espcn(2).eval()
        source = torch.rand((1, 3, 40, 48))
        result = tiled_forward(model, source, 2, tile_size=16, halo=4)
        self.assertEqual(tuple(result.shape), (1, 3, 80, 96))

    def test_invalid_scale_rejected(self):
        with self.assertRaises(ValueError):
            build_espcn(3)


if __name__ == "__main__":
    unittest.main()
