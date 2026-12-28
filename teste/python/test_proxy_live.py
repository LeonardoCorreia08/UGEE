"""Integração Libretro do compositor Enduro: três faixas, troca gradual e contato com o asfalto."""
from __future__ import annotations

import os
import re
import subprocess
import tempfile
import unittest
from pathlib import Path

import numpy as np
from PIL import Image

ROOT = Path(__file__).resolve().parents[2]
CMAKE_SOURCE = ROOT / "emuladores" / "atari2600" / "live-proxy"
GAME_DIRECTORY = ROOT / "emuladores" / "atari2600" / "evolution" / "enduro"
CAPTURE = GAME_DIRECTORY / "live" / "testdata" / "enduro-capture.png"
ASSETS = GAME_DIRECTORY / "live" / "assets"
OUTPUT_SIZE = (912, 640)
ROAD_HORIZON_Y = 420


def write_frame(image: Image.Image, path: Path, curve: int, rival_dx: int = 0, rival_dy: int = 0) -> None:
    a = np.asarray(image.convert("RGB")).copy()
    height, width, _ = a.shape
    if rival_dx or rival_dy:
        rival_color = np.array([153, 153, 32], dtype=np.uint8)
        ys, xs = np.where(np.all(a == rival_color, axis=2))
        original = list(zip(xs.tolist(), ys.tolist()))
        a[ys, xs] = np.array([63, 63, 62], dtype=np.uint8)
        for x, y in original:
            nx, ny = x + rival_dx, y + rival_dy
            if 0 <= nx < width and 0 <= ny < height:
                a[ny, nx] = rival_color
    # Simula somente a curvatura das bordas da pista para testar a detecção do traçado.
    for y in range(88, min(188, height)):
        progress = (y - 88) / (188 - 88)
        dx = round(curve * 26 * progress**1.5)
        if dx == 0:
            continue
        row = a[y].copy()
        row16 = row.astype(np.int16)
        mask = (np.ptp(row16, axis=1) < 5) & (row[:, 0] >= 48) & (row[:, 0] <= 145)
        xs = np.where(mask)[0]
        originals = row[mask].copy()
        a[y, mask] = np.array([0, 57, 0], dtype=np.uint8)
        for index, x in enumerate(xs):
            nx = max(0, min(width - 1, int(x + dx)))
            a[y, nx] = originals[index]
    pixels = (
        (a[:, :, 0].astype(np.uint32) << 16)
        | (a[:, :, 1].astype(np.uint32) << 8)
        | a[:, :, 2].astype(np.uint32)
        | 0xFF000000
    )
    pixels.astype("<u4").tofile(path)


class LiveProxyCallbackTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        if not CAPTURE.is_file():
            raise FileNotFoundError(f"Fixture Enduro ausente: {CAPTURE}")
        cls.temp = tempfile.TemporaryDirectory(prefix="ugee-proxy-build-")
        cls.build = Path(cls.temp.name) / "build"
        subprocess.run(
            ["cmake", "-S", str(CMAKE_SOURCE), "-B", str(cls.build), "-DBUILD_TESTING=ON"],
            check=True,
            capture_output=True,
            text=True,
        )
        subprocess.run(
            ["cmake", "--build", str(cls.build), "--parallel"],
            check=True,
            capture_output=True,
            text=True,
        )
        cls.proxy = cls.build / "ugee_stella_evolution_libretro.so"
        cls.host = cls.build / "proxy_host_test"
        if not cls.proxy.is_file() or not cls.host.is_file():
            raise RuntimeError("CMake concluiu sem gerar a proxy e o host de teste.")

    @classmethod
    def tearDownClass(cls) -> None:
        cls.temp.cleanup()

    @staticmethod
    def unpack_frame(path: Path) -> np.ndarray:
        raw = np.fromfile(path, dtype="<u4").reshape(OUTPUT_SIZE)
        return np.dstack([((raw >> 16) & 255), ((raw >> 8) & 255), (raw & 255)]).astype(np.uint8)

    def run_sequence(
        self, curve: int, steering_values: list[int], input_mode: str = "analog",
        key_sequence: list[str] | None = None, rival_dx: int = 0, rival_dy: int = 0,
    ) -> list[np.ndarray]:
        with tempfile.TemporaryDirectory(prefix="ugee-proxy-case-") as td:
            work = Path(td)
            source = work / "frame.xrgb"
            output_dir = work / "frames"
            write_frame(Image.open(CAPTURE), source, curve, rival_dx=rival_dx, rival_dy=rival_dy)
            env = os.environ.copy()
            env["UGEE_ENDURO_ASSETS"] = str(ASSETS)
            env["UGEE_ENDURO_DEBUG_COLLISION"] = "1"
            env["UGEE_TEST_FRAME"] = str(source)
            log_path = self.proxy.parent / "ugee-stella-evolution.log"
            if log_path.exists():
                log_path.unlink()
            env["UGEE_TEST_STEERING_SEQUENCE"] = ",".join(str(value) for value in steering_values)
            env["UGEE_TEST_INPUT_MODE"] = input_mode
            env["UGEE_TEST_CAPTURE_DIR"] = str(output_dir)
            report = work / "input-report.txt"
            env["UGEE_TEST_INPUT_REPORT"] = str(report)
            if key_sequence is not None:
                env["UGEE_TEST_KEY_SEQUENCE"] = ",".join(key_sequence)
            env["UGEE_TEST_FRAMES"] = str(len(steering_values))
            proc = subprocess.run(
                [str(self.host), str(self.proxy)], cwd=work, env=env,
                capture_output=True, text=True, check=True,
            )
            self.assertIn("output=640x912", proc.stdout)
            if key_sequence is not None:
                self.assertIn("keyboard=ok", proc.stdout)
            self.last_input_report = report.read_text(encoding="utf-8").splitlines() if report.exists() else []
            self.last_proxy_log = log_path.read_text(encoding="utf-8", errors="replace") if log_path.exists() else ""
            captured = sorted(output_dir.glob("frame-*.xrgb"))
            self.assertEqual(len(captured), len(steering_values), proc.stdout)
            return [self.unpack_frame(path) for path in captured]

    def run_case(self, curve: int, steering: int = 0) -> np.ndarray:
        return self.run_sequence(curve, [steering])[-1]

    @staticmethod
    def player_blue_centroid(frame: np.ndarray) -> float:
        # Na região inferior a única massa azul saturada é o monoposto do jogador.
        roi = frame[620:768]
        red, green, blue = roi[..., 0], roi[..., 1], roi[..., 2]
        mask = (blue > 90) & (blue > red * 1.22) & (blue > green * 1.08)
        ys, xs = np.where(mask)
        if len(xs) < 8:
            raise AssertionError("Não foi possível localizar a carroceria azul do jogador no frame.")
        return float(xs.mean())

    @staticmethod
    def yellow_rival_centroid(frame: np.ndarray) -> tuple[float, float]:
        roi = frame[680:768, 120:360]
        red, green, blue = roi[..., 0], roi[..., 1], roi[..., 2]
        mask = (red > 150) & (green > 85) & (red > blue * 1.4) & (green > blue * 1.2)
        ys, xs = np.where(mask)
        if len(xs) < 12:
            raise AssertionError("O monoposto adversário amarelo não foi encontrado no frame remasterizado.")
        return float(xs.mean() + 120), float(ys.mean() + 680)

    def test_callback_preserves_libretro_and_outputs_hd_frames(self) -> None:
        image = self.run_case(0)
        self.assertEqual(image.shape, (912, 640, 3))
        self.assertGreater(int(image.std()), 15)


    def test_road_begins_at_grass_horizon_not_in_sky(self) -> None:
        image = self.run_case(0)
        scene = np.asarray(Image.open(ASSETS / "scene-base.png").convert("RGB"))
        # A linha imediatamente acima do gramado continua sendo cenário original;
        # a primeira linha verde vira asfalto apenas a partir do horizonte (y=420).
        np.testing.assert_array_equal(image[ROAD_HORIZON_Y - 1, 320], scene[ROAD_HORIZON_Y - 1, 320])
        self.assertGreater(int(image[ROAD_HORIZON_Y, 320, 2]), int(image[ROAD_HORIZON_Y, 320, 1]))
        self.assertGreater(int(scene[ROAD_HORIZON_Y, 320, 1]), int(scene[ROAD_HORIZON_Y, 320, 2]))

    def test_keyboard_arrows_are_real_key_events_and_change_lanes(self) -> None:
        center = self.run_sequence(0, [0] * 12, input_mode="keyboard", key_sequence=["none"] * 12)[-1]
        left = self.run_sequence(0, [0] * 12, input_mode="keyboard", key_sequence=["none"] + ["left"] * 11)[-1]
        right = self.run_sequence(0, [0] * 12, input_mode="keyboard", key_sequence=["none"] + ["right"] * 11)[-1]
        x_center = self.player_blue_centroid(center)
        x_left = self.player_blue_centroid(left)
        x_right = self.player_blue_centroid(right)
        self.assertLess(x_left, x_center - 35.0, (x_left, x_center, x_right))
        self.assertGreater(x_right, x_center + 35.0, (x_left, x_center, x_right))

    def test_keyboard_state_poll_fallback_moves_player_without_callback_events(self) -> None:
        center = self.run_sequence(0, [0] * 12, input_mode="keyboard_poll", key_sequence=["none"] * 12)[-1]
        left = self.run_sequence(0, [0] * 12, input_mode="keyboard_poll", key_sequence=["none"] + ["left"] * 11)[-1]
        right = self.run_sequence(0, [0] * 12, input_mode="keyboard_poll", key_sequence=["none"] + ["right"] * 11)[-1]
        x_center = self.player_blue_centroid(center)
        x_left = self.player_blue_centroid(left)
        x_right = self.player_blue_centroid(right)
        self.assertLess(x_left, x_center - 35.0, (x_left, x_center, x_right))
        self.assertGreater(x_right, x_center + 35.0, (x_left, x_center, x_right))

    def test_holding_polled_keyboard_arrow_generates_one_lane_request_and_tracks_core_motion(self) -> None:
        frames = self.run_sequence(0, [0] * 24, input_mode="keyboard_poll", key_sequence=["left"] * 24)
        centers = [self.player_blue_centroid(frame) for frame in frames]
        self.assertTrue(all(a >= b for a, b in zip(centers, centers[1:])), centers)
        self.assertLess(centers[-1], centers[0] - 70.0, centers)
        self.assertEqual(self.last_proxy_log.count("Mudança de faixa solicitada"), 1, self.last_proxy_log)
        self.assertIn("Manobra concluída; monoposto voltou à pose traseira reta", self.last_proxy_log)

    def test_retroarch_mapped_arrow_keys_move_player_without_keyboard_callback(self) -> None:
        center = self.run_sequence(0, [0] * 12, input_mode="mapped_joypad", key_sequence=["none"] * 12)[-1]
        left = self.run_sequence(0, [0] * 12, input_mode="mapped_joypad", key_sequence=["none"] + ["left"] * 11)[-1]
        right = self.run_sequence(0, [0] * 12, input_mode="mapped_joypad", key_sequence=["none"] + ["right"] * 11)[-1]
        x_center = self.player_blue_centroid(center)
        x_left = self.player_blue_centroid(left)
        x_right = self.player_blue_centroid(right)
        self.assertLess(x_left, x_center - 35.0, (x_left, x_center, x_right))
        self.assertGreater(x_right, x_center + 35.0, (x_left, x_center, x_right))

    def test_keyboard_z_reaches_enduro_fire_accelerator(self) -> None:
        self.run_sequence(0, [0], input_mode="keyboard", key_sequence=["z"])
        self.assertTrue(self.last_input_report, "O mock Stella não registrou leituras de controle.")
        self.assertIn("fire=1", self.last_input_report[-1], self.last_input_report[-1])

    def test_start_script_keeps_z_accelerator_and_maps_arrow_steering(self) -> None:
        script = (ROOT / "scripts" / "Start-Enduro-Evolucao.ps1").read_text(encoding="utf-8")
        self.assertIn('input_player1_b = "z"', script)
        self.assertIn('input_player1_left = "left"', script)
        self.assertIn('input_player1_right = "right"', script)
        self.assertIn("Build-UGEE-Stella-Evolution-Proxy.ps1') -Root $Root -Force", script)
        build_script = (ROOT / "scripts" / "Build-UGEE-Stella-Evolution-Proxy.ps1").read_text(encoding="utf-8-sig")
        self.assertIn("[switch]$Force", build_script)
        self.assertIn("if (-not $Force -and (Test-Path -LiteralPath $Destination -PathType Leaf))", build_script)

    def test_track_has_three_lanes_with_two_perspective_dividers(self) -> None:
        image = self.run_case(0)
        # Na zona baixa do asfalto as duas divisórias brancas devem aparecer
        # separadas, além das bordas externas da pista.
        row = image[497, :, :]
        white = (row[:, 0] > 185) & (row[:, 1] > 185) & (row[:, 2] > 175)
        xs = np.where(white)[0]
        groups: list[list[int]] = []
        for x in xs:
            if not groups or x > groups[-1][-1] + 4:
                groups.append([int(x)])
            else:
                groups[-1].append(int(x))
        wide_marks = [group for group in groups if len(group) >= 2]
        self.assertGreaterEqual(len(wide_marks), 2, f"Divisórias não encontradas: {groups}")
        centers = [sum(group) / len(group) for group in wide_marks]
        self.assertTrue(any(190 < x < 275 for x in centers), centers)
        self.assertTrue(any(365 < x < 450 for x in centers), centers)

    def test_lane_change_moves_the_original_stella_player_and_returns_to_straight_pose(self) -> None:
        # Um único toque gera um pulso de direção no Stella; a imagem usa a posição
        # real do carro no frame, não uma posição visual independente.
        frames = self.run_sequence(0, [0, 0, -22000] + [0] * 22)
        initial = self.player_blue_centroid(frames[1])
        during = self.player_blue_centroid(frames[6])
        settled = self.player_blue_centroid(frames[-1])
        self.assertLess(during, initial - 12.0, (initial, during, settled))
        self.assertLess(settled, initial - 35.0, (initial, during, settled))
        self.assertTrue(all(a >= b for a, b in zip(
            [self.player_blue_centroid(frame) for frame in frames[2:]],
            [self.player_blue_centroid(frame) for frame in frames[3:]],
        )))
        self.assertEqual(self.last_proxy_log.count("Mudança de faixa solicitada"), 1, self.last_proxy_log)
        self.assertIn("Manobra concluída; monoposto voltou à pose traseira reta", self.last_proxy_log)


    def test_holding_direction_keeps_player_visual_synced_to_original_game_position(self) -> None:
        frames = self.run_sequence(0, [-22000] * 24)
        centers = [self.player_blue_centroid(frame) for frame in frames]
        self.assertTrue(all(a >= b for a, b in zip(centers, centers[1:])), centers)
        self.assertLess(centers[-1], centers[0] - 70.0, centers)
        self.assertEqual(self.last_proxy_log.count("Mudança de faixa solicitada"), 1, self.last_proxy_log)

    def test_can_drive_center_left_center_right_using_frontend_key_polling(self) -> None:
        # Pressiona esquerda, solta, volta ao centro, solta e avança à direita.
        keys = ["none", "left"] + ["none"] * 10 + ["right"] + ["none"] * 10 + ["right"] + ["none"] * 10
        frames = self.run_sequence(0, [0] * len(keys), input_mode="keyboard_poll", key_sequence=keys)
        center_start = self.player_blue_centroid(frames[0])
        left_lane = self.player_blue_centroid(frames[11])
        center_again = self.player_blue_centroid(frames[22])
        right_lane = self.player_blue_centroid(frames[33])
        self.assertLess(left_lane, center_start - 35.0, (center_start, left_lane, center_again, right_lane))
        self.assertAlmostEqual(center_again, center_start, delta=6.0)
        self.assertGreater(right_lane, center_start + 35.0, (center_start, left_lane, center_again, right_lane))

    def test_player_can_use_left_center_and_right_lanes(self) -> None:
        center = self.run_sequence(0, [0, 0, 0])[-1]
        left = self.run_sequence(0, [0, -22000] + [0] * 11)[-1]
        right = self.run_sequence(0, [0, 22000] + [0] * 11)[-1]
        x_left = self.player_blue_centroid(left)
        x_center = self.player_blue_centroid(center)
        x_right = self.player_blue_centroid(right)
        self.assertLess(x_left, x_center - 35.0, (x_left, x_center, x_right))
        self.assertGreater(x_right, x_center + 35.0, (x_left, x_center, x_right))

    def test_player_sprite_uses_original_depth_and_stays_above_the_hud(self) -> None:
        image = self.run_case(0)
        # O carro original está próximo do fim do campo de jogo; sua versão HD
        # permanece nessa profundidade, rente ao asfalto, sem cair sobre o HUD.
        roi = image[650:768, 330:485]
        red, green, blue = roi[..., 0], roi[..., 1], roi[..., 2]
        mask = (blue > 90) & (blue > red * 1.22) & (blue > green * 1.08)
        ys, xs = np.where(mask)
        self.assertGreater(len(xs), 20)
        self.assertGreater(int(ys.max()) + 650, 700)
        self.assertLessEqual(int(ys.max()) + 650, 767)
        self.assertTrue(np.all((image[768:, :, 0] > 150) | (image[768:, :, 1] < 80)))

    def test_player_sprite_tracks_the_original_stella_collision_position(self) -> None:
        neutral = self.run_sequence(0, [0] * 1)[-1]
        steered = self.run_sequence(0, [-22000] * 10)[-1]
        neutral_x = self.player_blue_centroid(neutral)
        steered_x = self.player_blue_centroid(steered)
        self.assertLess(steered_x, neutral_x - 45.0, (neutral_x, steered_x))
        self.assertIn("Âncora do jogador sincronizada ao frame Stella", self.last_proxy_log)

    def test_rival_sprite_follows_original_collision_x_and_y(self) -> None:
        base = self.run_sequence(0, [0], rival_dx=0, rival_dy=0)[-1]
        moved = self.run_sequence(0, [0], rival_dx=8, rival_dy=4)[-1]
        base_x, base_y = self.yellow_rival_centroid(base)
        moved_x, moved_y = self.yellow_rival_centroid(moved)
        self.assertAlmostEqual(moved_x - base_x, 32.0, delta=3.0, msg=(base_x, moved_x))
        self.assertGreater(moved_y - base_y, 8.0, (base_y, moved_y))
        self.assertLess(moved_y - base_y, 16.0, (base_y, moved_y))


    def test_remastered_vehicle_boxes_use_exact_original_source_size(self) -> None:
        self.run_sequence(0, [0])
        rival = re.search(r"collision_visual_box rival=yellow source_bounds=(\d+),(\d+),(\d+),(\d+).*?output_bounds=(\d+),(\d+),(\d+),(\d+).*?output_size=(\d+)x(\d+)", self.last_proxy_log)
        player_source = re.search(r"collision_visual_box player source_bounds=(\d+),(\d+),(\d+),(\d+).*?source_size=(\d+)x(\d+)", self.last_proxy_log)
        player_output = re.search(r"collision_visual_box player output_bounds=(\d+),(\d+),(\d+),(\d+).*?output_size=(\d+)x(\d+)", self.last_proxy_log)
        self.assertIsNotNone(rival, self.last_proxy_log)
        self.assertIsNotNone(player_source, self.last_proxy_log)
        self.assertIsNotNone(player_output, self.last_proxy_log)

        r = [int(value) for value in rival.groups()]
        rival_source_width = r[2] - r[0]
        self.assertEqual(r[8], rival_source_width * 4, self.last_proxy_log)
        self.assertGreaterEqual(r[9], (r[3] - r[1]) * 3, self.last_proxy_log)
        self.assertLessEqual(r[9], (r[3] - r[1]) * 4, self.last_proxy_log)

        ps = [int(value) for value in player_source.groups()]
        po = [int(value) for value in player_output.groups()]
        self.assertEqual(po[4], (ps[2] - ps[0]) * 4, self.last_proxy_log)
        self.assertGreaterEqual(po[5], (ps[3] - ps[1]) * 3, self.last_proxy_log)
        self.assertLessEqual(po[5], (ps[3] - ps[1]) * 4, self.last_proxy_log)

    def test_visual_overlap_matches_original_stella_collision_bounds(self) -> None:
        self.run_sequence(0, [0], rival_dx=36, rival_dy=0)
        rival = re.search(r"collision_visual_box rival=yellow source_bounds=(\d+),(\d+),(\d+),(\d+).*?output_bounds=(\d+),(\d+),(\d+),(\d+)", self.last_proxy_log)
        player_source = re.search(r"collision_visual_box player source_bounds=(\d+),(\d+),(\d+),(\d+)", self.last_proxy_log)
        player_output = re.search(r"collision_visual_box player output_bounds=(\d+),(\d+),(\d+),(\d+)", self.last_proxy_log)
        self.assertIsNotNone(rival, self.last_proxy_log)
        self.assertIsNotNone(player_source, self.last_proxy_log)
        self.assertIsNotNone(player_output, self.last_proxy_log)
        r = [int(value) for value in rival.groups()]
        ps = [int(value) for value in player_source.groups()]
        po = [int(value) for value in player_output.groups()]
        source_x_overlap = min(r[2], ps[2]) - max(r[0], ps[0])
        output_x_overlap = min(r[6], po[2]) - max(r[4], po[0])
        source_y_overlap = min(r[3], ps[3]) - max(r[1], ps[1])
        output_y_overlap = min(r[7], po[3]) - max(r[5], po[1])
        self.assertGreater(source_x_overlap, 0, (r, ps, self.last_proxy_log))
        self.assertGreater(source_y_overlap, 0, (r, ps, self.last_proxy_log))
        self.assertAlmostEqual(output_x_overlap, source_x_overlap * 4, delta=3, msg=self.last_proxy_log)
        self.assertGreater(output_y_overlap, source_y_overlap * 3, self.last_proxy_log)
        self.assertLess(output_y_overlap, source_y_overlap * 4, self.last_proxy_log)

    def test_rival_motion_does_not_falsely_change_track_curve(self) -> None:
        base = self.run_sequence(0, [0], rival_dx=0, rival_dy=0)[-1]
        moved = self.run_sequence(0, [0], rival_dx=8, rival_dy=0)[-1]
        # A movimentação de um carro adversário não pode ser interpretada como
        # mudança da geometria da pista pela detecção das bordas.
        np.testing.assert_array_equal(base[420:680], moved[420:680])

    def test_track_geometry_changes_only_when_the_frame_contains_a_curve(self) -> None:
        left_curve = self.run_case(1)
        straight = self.run_case(0)
        right_curve = self.run_case(-1)
        road_window = (slice(380, 540), slice(0, 640))
        self.assertFalse(np.array_equal(left_curve[road_window], straight[road_window]))
        self.assertFalse(np.array_equal(right_curve[road_window], straight[road_window]))
        self.assertFalse(np.array_equal(left_curve[road_window], right_curve[road_window]))


if __name__ == "__main__":
    unittest.main(verbosity=2)
