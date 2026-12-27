import unittest
from types import SimpleNamespace
from unittest.mock import patch

from ugee_ai.device import inspect_devices, resolve_torch_device


class _FakeCuda:
    def __init__(self, available=False, fail_probe=False):
        self.available = available
        self.fail_probe = fail_probe

    def is_available(self):
        return self.available

    def device_count(self):
        return 1 if self.available else 0

    def get_device_properties(self, index):
        return SimpleNamespace(name="GPU de teste", total_memory=1024, major=7, minor=5)


class _FakeXpu:
    def is_available(self):
        return True

    def device_count(self):
        return 1

    def get_device_properties(self, index):
        return SimpleNamespace(name="Intel XPU de teste", total_memory=2048)


class _FakeTorch:
    __version__ = "test"

    def __init__(self, cuda_available=False, fail_probe=False, xpu_available=False):
        self.cuda = _FakeCuda(cuda_available, fail_probe)
        self.backends = SimpleNamespace(mps=SimpleNamespace(is_available=lambda: False))
        self.xpu = _FakeXpu() if xpu_available else None

    def zeros(self, shape, device):
        if device.startswith("cuda") and self.cuda.fail_probe:
            raise RuntimeError("driver indisponível")
        return object()

    @staticmethod
    def device(name):
        return name


class DeviceSelectionTests(unittest.TestCase):
    def test_missing_torch_reports_cpu_baseline_for_non_neural_operations(self):
        with patch("ugee_ai.device._torch_module", return_value=None):
            report = inspect_devices("auto")
        self.assertFalse(report.torch_installed)
        self.assertEqual(report.selected_device, "cpu:baseline")
        self.assertFalse(report.accelerator_available)

    def test_cpu_is_selected_when_no_gpu_is_found(self):
        fake = _FakeTorch(cuda_available=False)
        with patch("ugee_ai.device._torch_module", return_value=fake):
            report = inspect_devices("auto")
            device, resolved = resolve_torch_device("auto")
        self.assertEqual(report.selected_device, "cpu")
        self.assertFalse(report.accelerator_available)
        self.assertEqual(device, "cpu")
        self.assertEqual(resolved["selected_device"], "cpu")
        self.assertIn("CPU", report.fallback_reason)

    def test_gpu_is_preferred_when_cuda_probe_succeeds(self):
        fake = _FakeTorch(cuda_available=True)
        with patch("ugee_ai.device._torch_module", return_value=fake):
            report = inspect_devices("auto")
            device, _ = resolve_torch_device("auto")
        self.assertEqual(report.selected_device, "cuda:0")
        self.assertTrue(report.cuda_available)
        self.assertTrue(report.accelerator_available)
        self.assertEqual(device, "cuda:0")

    def test_cpu_fallback_when_gpu_is_detected_but_cannot_initialize(self):
        fake = _FakeTorch(cuda_available=True, fail_probe=True)
        with patch("ugee_ai.device._torch_module", return_value=fake):
            report = inspect_devices("auto")
        self.assertEqual(report.selected_device, "cpu")
        self.assertFalse(report.cuda_available)
        self.assertFalse(report.accelerator_available)
        self.assertIn("driver indisponível", report.fallback_reason)

    def test_xpu_is_selected_when_cuda_is_not_available(self):
        fake = _FakeTorch(cuda_available=False, xpu_available=True)
        with patch("ugee_ai.device._torch_module", return_value=fake):
            report = inspect_devices("auto")
        self.assertEqual(report.selected_device, "xpu:0")
        self.assertTrue(report.accelerator_available)
        self.assertFalse(report.cuda_available)

    def test_explicit_cpu_preference_is_respected(self):
        fake = _FakeTorch(cuda_available=True)
        with patch("ugee_ai.device._torch_module", return_value=fake):
            report = inspect_devices("cpu")
        self.assertEqual(report.selected_device, "cpu")
        self.assertTrue(report.cuda_available)

    def test_unavailable_requested_gpu_falls_back_to_cpu(self):
        fake = _FakeTorch(cuda_available=False)
        with patch("ugee_ai.device._torch_module", return_value=fake):
            report = inspect_devices("cuda:0")
        self.assertEqual(report.selected_device, "cpu")
        self.assertIn("indisponível", report.fallback_reason)


if __name__ == "__main__":
    unittest.main()
