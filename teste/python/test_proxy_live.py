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


def write_frame(
    image: Image.Image, path: Path, curve: int, rival_dx: int = 0, rival_dy: int = 0,
    offroad_rival: bool = False, unknown_rival: bool = False,
) -> None:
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
    if offroad_rival:
        # Mancha amarela com área/tamanho de candidato a carro, mas claramente
        # fora da pista: deve ser descartada pelo filtro espacial do proxy.
        a[160:164, 1:7] = np.array([153, 153, 32], dtype=np.uint8)
    if unknown_rival:
        # Veículo sintético com paleta fora das quatro cores RGB calibradas.
        y = min(height - 6, int(height * 0.70))
        row = a[y]
        neutral = (np.ptp(row.astype(np.int16), axis=1) < 8) & (row[:, 0] >= 48) & (row[:, 0] <= 145)
        road_x = np.where(neutral)[0]
        if len(road_x) >= 16:
            center = int((road_x.min() + road_x.max()) // 2)
            x0 = max(int(road_x.min()) + 4, min(int(road_x.max()) - 7, center + 8))
            a[y - 2:y + 3, x0:x0 + 6] = np.array([35, 210, 220], dtype=np.uint8)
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
        offroad_rival: bool = False, unknown_rival: bool = False,
    ) -> list[np.ndarray]:
        with tempfile.TemporaryDirectory(prefix="ugee-proxy-case-") as td:
            work = Path(td)
            source = work / "frame.xrgb"
            output_dir = work / "frames"
            write_frame(
                Image.open(CAPTURE), source, curve, rival_dx=rival_dx, rival_dy=rival_dy,
                offroad_rival=offroad_rival, unknown_rival=unknown_rival,
            )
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

    def test_keyboard_arrows_are_forwarded_without_visual_hitbox_desync(self) -> None:
        center = self.run_sequence(0, [0] * 12, input_mode="keyboard", key_sequence=["none"] * 12)[-1]
        left = self.run_sequence(0, [0] * 12, input_mode="keyboard", key_sequence=["none"] + ["left"] * 11)[-1]
        right = self.run_sequence(0, [0] * 12, input_mode="keyboard", key_sequence=["none"] + ["right"] * 11)[-1]
        x_center = self.player_blue_centroid(center)
        self.assertAlmostEqual(self.player_blue_centroid(left), x_center, delta=4.0)
        self.assertAlmostEqual(self.player_blue_centroid(right), x_center, delta=4.0)
        self.assertIn("player_authority=stella_source_x", self.last_proxy_log)
    def test_keyboard_state_poll_fallback_does_not_move_only_the_overlay(self) -> None:
        center = self.run_sequence(0, [0] * 12, input_mode="keyboard_poll", key_sequence=["none"] * 12)[-1]
        left = self.run_sequence(0, [0] * 12, input_mode="keyboard_poll", key_sequence=["none"] + ["left"] * 11)[-1]
        right = self.run_sequence(0, [0] * 12, input_mode="keyboard_poll", key_sequence=["none"] + ["right"] * 11)[-1]
        x_center = self.player_blue_centroid(center)
        self.assertAlmostEqual(self.player_blue_centroid(left), x_center, delta=4.0)
        self.assertAlmostEqual(self.player_blue_centroid(right), x_center, delta=4.0)
        self.assertIn("player_authority=stella_source_x", self.last_proxy_log)
    def test_holding_polled_keyboard_arrow_generates_one_lane_request_and_feedback(self) -> None:
        # O mock mantém o frame Stella estático; por isso a imagem não pode se
        # deslocar artificialmente. O log deve, porém, mostrar que LEFT segue
        # aplicado até o X real alcançar o centro da faixa esquerda.
        frames = self.run_sequence(0, [0] * 24, input_mode="keyboard_poll", key_sequence=["left"] * 24)
        centers = [self.player_blue_centroid(frame) for frame in frames]
        self.assertTrue(all(abs(value - centers[0]) <= 4.0 for value in centers), centers)
        self.assertEqual(self.last_proxy_log.count("Mudança de faixa solicitada"), 1, self.last_proxy_log)
        self.assertRegex(self.last_proxy_log, r"lane_controller lane=ESQUERDA target=-1 .*?drive=LEFT")
        self.assertTrue(any("left=1" in line for line in self.last_input_report), self.last_input_report)
    def test_retroarch_mapped_arrow_keys_do_not_desync_visual_player(self) -> None:
        center = self.run_sequence(0, [0] * 12, input_mode="mapped_joypad", key_sequence=["none"] * 12)[-1]
        left = self.run_sequence(0, [0] * 12, input_mode="mapped_joypad", key_sequence=["none"] + ["left"] * 11)[-1]
        right = self.run_sequence(0, [0] * 12, input_mode="mapped_joypad", key_sequence=["none"] + ["right"] * 11)[-1]
        x_center = self.player_blue_centroid(center)
        self.assertAlmostEqual(self.player_blue_centroid(left), x_center, delta=4.0)
        self.assertAlmostEqual(self.player_blue_centroid(right), x_center, delta=4.0)
        self.assertIn("player_authority=stella_source_x", self.last_proxy_log)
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

    def test_lane_change_does_not_invent_position_before_stella_moves_hitbox(self) -> None:
        frames = self.run_sequence(0, [0, 0, -22000] + [0] * 22)
        centers = [self.player_blue_centroid(frame) for frame in frames]
        self.assertTrue(all(abs(value - centers[0]) <= 4.0 for value in centers), centers)
        self.assertEqual(self.last_proxy_log.count("Mudança de faixa solicitada"), 1, self.last_proxy_log)
        self.assertIn("player_authority=stella_source_x", self.last_proxy_log)
    def test_holding_direction_does_not_move_overlay_away_from_static_stella_hitbox(self) -> None:
        frames = self.run_sequence(0, [-22000] * 24)
        centers = [self.player_blue_centroid(frame) for frame in frames]
        self.assertTrue(all(abs(value - centers[0]) <= 4.0 for value in centers), centers)
        self.assertEqual(self.last_proxy_log.count("Mudança de faixa solicitada"), 1, self.last_proxy_log)
    def test_control_sequence_does_not_fake_lanes_without_core_frame_motion(self) -> None:
        keys = ["none", "left"] + ["none"] * 10 + ["right"] + ["none"] * 10 + ["right"] + ["none"] * 10
        frames = self.run_sequence(0, [0] * len(keys), input_mode="keyboard_poll", key_sequence=keys)
        centers = [self.player_blue_centroid(frame) for frame in frames]
        self.assertTrue(all(abs(value - centers[0]) <= 4.0 for value in centers), centers)

    def test_all_three_lane_targets_are_reachable_left_center_right(self) -> None:
        # Esquerda -> centro -> direita, soltando entre toques para manter uma
        # troca discreta por comando e respeitar o movimento físico do Stella.
        keys = (["none"] + ["left"] * 11 + ["none"] * 2 +
                ["right"] * 11 + ["none"] * 2 + ["right"] * 11)
        self.run_sequence(0, [0] * len(keys), input_mode="keyboard_poll", key_sequence=keys)
        self.assertIn("target=-1", self.last_proxy_log, self.last_proxy_log)
        self.assertIn("target=0", self.last_proxy_log, self.last_proxy_log)
        self.assertIn("target=1", self.last_proxy_log, self.last_proxy_log)
        self.assertRegex(self.last_proxy_log, r"lane_controller lane=ESQUERDA target=-1 .*?drive=LEFT")
        self.assertRegex(self.last_proxy_log, r"lane_controller lane=CENTRAL target=0 .*?drive=NEUTRAL")
        self.assertRegex(self.last_proxy_log, r"lane_controller lane=DIREITA target=1 .*?drive=RIGHT")

    def test_three_lane_controller_computes_distinct_left_center_right_targets(self) -> None:
        keys = (["none"] + ["left"] * 11 + ["none"] * 2 +
                ["right"] * 11 + ["none"] * 2 + ["right"] * 11)
        self.run_sequence(0, [0] * len(keys), input_mode="keyboard_poll", key_sequence=keys)
        targets = re.findall(r"lane_controller lane=(?:ESQUERDA|CENTRAL|DIREITA) target=(-?\d+) current_x=\d+ target_x=(\d+)", self.last_proxy_log)
        by_lane = {}
        for lane, x in targets:
            by_lane[int(lane)] = int(x)
        self.assertEqual(set(by_lane), {-1, 0, 1}, self.last_proxy_log)
        self.assertLess(by_lane[-1], by_lane[0], self.last_proxy_log)
        self.assertLess(by_lane[0], by_lane[1], self.last_proxy_log)

    def test_direct_right_to_left_direction_change_is_not_dropped(self) -> None:
        # Trocar de direção sem um frame neutro deve produzir o comando esquerdo;
        # manter a mesma tecla pressionada continua sem repetição automática.
        keys = ["right"] * 12 + ["left"] * 12
        self.run_sequence(0, [0] * len(keys), input_mode="keyboard_poll", key_sequence=keys)
        requests = re.findall(r"Entrada de direção detectada no frontend: (ESQUERDA|DIREITA)", self.last_proxy_log)
        self.assertEqual(requests, ["DIREITA", "ESQUERDA"], self.last_proxy_log)

    def test_direct_left_to_right_direction_change_is_not_dropped(self) -> None:
        keys = ["left"] * 12 + ["right"] * 12
        self.run_sequence(0, [0] * len(keys), input_mode="keyboard_poll", key_sequence=keys)
        requests = re.findall(r"Entrada de direção detectada no frontend: (ESQUERDA|DIREITA)", self.last_proxy_log)
        self.assertEqual(requests, ["ESQUERDA", "DIREITA"], self.last_proxy_log)
    def test_player_lane_visual_follows_only_the_position_in_stella_frame(self) -> None:
        center = self.run_sequence(0, [0, 0, 0])[-1]
        left = self.run_sequence(0, [0, -22000] + [0] * 11)[-1]
        right = self.run_sequence(0, [0, 22000] + [0] * 11)[-1]
        x_center = self.player_blue_centroid(center)
        self.assertAlmostEqual(self.player_blue_centroid(left), x_center, delta=4.0)
        self.assertAlmostEqual(self.player_blue_centroid(right), x_center, delta=4.0)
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

    def test_player_sprite_stays_at_real_stella_x_when_source_frame_is_static(self) -> None:
        neutral = self.run_sequence(0, [0] * 1)[-1]
        steered = self.run_sequence(0, [-22000] * 10)[-1]
        neutral_x = self.player_blue_centroid(neutral)
        steered_x = self.player_blue_centroid(steered)
        self.assertAlmostEqual(steered_x, neutral_x, delta=4.0, msg=(neutral_x, steered_x))
        self.assertIn("player_authority=stella_source_x", self.last_proxy_log)
    def test_rival_sprite_follows_original_collision_x_and_y(self) -> None:
        base = self.run_sequence(0, [0], rival_dx=0, rival_dy=0)[-1]
        moved = self.run_sequence(0, [0], rival_dx=8, rival_dy=4)[-1]
        base_x, base_y = self.yellow_rival_centroid(base)
        moved_x, moved_y = self.yellow_rival_centroid(moved)
        self.assertAlmostEqual(moved_x - base_x, 32.0, delta=3.0, msg=(base_x, moved_x))
        self.assertGreater(moved_y - base_y, 8.0, (base_y, moved_y))
        self.assertLess(moved_y - base_y, 16.0, (base_y, moved_y))


    def test_rival_sprite_starts_small_and_scales_against_player_depth(self) -> None:
        self.run_sequence(0, [0])
        rival = re.search(
            r"collision_visual_box rival=yellow source_bounds=(\d+),(\d+),(\d+),(\d+).*?"
            r"output_bounds=(\d+),(\d+),(\d+),(\d+).*?output_size=(\d+)x(\d+).*?"
            r"scale_mode=depth_to_player_perspective.*?depth=([0-9.]+).*?"
            r"perspective_factor=([0-9.]+).*?lane_width=(\d+).*?rival_sprite_aspect=([0-9.]+)",
            self.last_proxy_log,
        )
        player_source = re.search(r"collision_visual_box player source_bounds=(\d+),(\d+),(\d+),(\d+).*?source_size=(\d+)x(\d+)", self.last_proxy_log)
        player_output = re.search(r"collision_visual_box player output_bounds=(\d+),(\d+),(\d+),(\d+).*?output_size=(\d+)x(\d+)", self.last_proxy_log)
        self.assertIsNotNone(rival, self.last_proxy_log)
        self.assertIsNotNone(player_source, self.last_proxy_log)
        self.assertIsNotNone(player_output, self.last_proxy_log)

        r = [int(value) for value in rival.groups()[:10]]
        depth = float(rival.group(11))
        factor = float(rival.group(12))
        lane_width = int(rival.group(13))
        sprite_aspect = float(rival.group(14))
        expected_factor = 0.045 + 0.925 * (depth ** 1.72)
        self.assertAlmostEqual(factor, expected_factor, delta=0.015, msg=self.last_proxy_log)
        self.assertGreaterEqual(r[8], 7, self.last_proxy_log)
        self.assertLessEqual(r[8], lane_width * 0.96 + 2, self.last_proxy_log)
        self.assertAlmostEqual(r[9] / r[8], sprite_aspect, delta=0.08, msg=self.last_proxy_log)

        po = [int(value) for value in player_output.groups()]
        self.assertLessEqual(r[8], po[4], self.last_proxy_log)
        # O carro de Evolução continua com arte HD, mas os adversários agora
        # recebem a mesma ampliação efetiva, limitada à largura da faixa.
        self.assertGreaterEqual(po[4], 112, self.last_proxy_log)
        self.assertLessEqual(po[4], 154, self.last_proxy_log)
        self.assertGreaterEqual(po[5], 42, self.last_proxy_log)
        self.assertLessEqual(po[5], 120, self.last_proxy_log)

    def test_rival_visual_scale_increases_when_it_moves_closer(self) -> None:
        self.run_sequence(0, [0], rival_dy=0)
        far = re.search(r"collision_visual_box rival=yellow .*?output_size=(\d+)x(\d+).*?lane_width=(\d+)", self.last_proxy_log)
        self.assertIsNotNone(far, self.last_proxy_log)
        far_width, far_lane = int(far.group(1)), int(far.group(3))

        self.run_sequence(0, [0], rival_dy=5)
        near = re.search(r"collision_visual_box rival=yellow .*?output_size=(\d+)x(\d+).*?lane_width=(\d+)", self.last_proxy_log)
        self.assertIsNotNone(near, self.last_proxy_log)
        near_width, near_lane = int(near.group(1)), int(near.group(3))
        self.assertGreater(near_lane, far_lane, self.last_proxy_log)
        self.assertGreater(near_width, far_width, self.last_proxy_log)

    def test_rival_detection_reaches_the_lower_contact_zone(self) -> None:
        # Move o carro amarelo sintético até a região baixa do frame, onde a
        # revisão anterior encerrava a busca em 86% da altura.
        self.run_sequence(0, [0], rival_dy=26)
        self.assertIn("collision_visual_box rival=yellow", self.last_proxy_log)

    def test_stationary_false_rival_candidate_expires_instead_of_staying_on_scene(self) -> None:
        # Um componente colorido parado pode ser textura/marcação da pista;
        # após 24 frames sem movimento, ele não deve continuar como carro HD.
        self.run_sequence(0, [0] * 30, unknown_rival=True)
        self.assertIn("rival_candidate_suppressed stationary", self.last_proxy_log)
        last_draw = self.last_proxy_log.rfind("collision_visual_box rival=")
        suppressed = self.last_proxy_log.rfind("rival_candidate_suppressed stationary")
        self.assertGreater(suppressed, last_draw, self.last_proxy_log)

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
        self.assertGreaterEqual(output_x_overlap, source_x_overlap * 4 - 3, self.last_proxy_log)
        self.assertGreaterEqual(output_y_overlap, source_y_overlap * 3, self.last_proxy_log)
        # Mesmo quando o rival invade a área do jogador, ele deve ser composto
        # por cima do sprite HD para não parecer uma colisão com carro invisível.
        self.assertIn("draw_layer=after_player", self.last_proxy_log)

    def test_offroad_color_component_is_rejected_as_a_rival_vehicle(self) -> None:
        self.run_sequence(0, [0], offroad_rival=True)
        self.assertIn(
            "collision_vehicle_rejected offroad color=yellow source_bounds=1,160,7,164",
            self.last_proxy_log,
        )
        self.assertNotIn(
            "collision_visual_box rival=yellow source_bounds=1,160,7,164",
            self.last_proxy_log,
        )

    def test_unknown_rival_palette_is_still_rendered_as_a_visible_opponent(self) -> None:
        self.run_sequence(0, [0], unknown_rival=True)
        self.assertRegex(self.last_proxy_log, r"collision_visual_box rival=(yellow|green|red|silver) .*?detector=generic")
        self.assertIn("generic_candidates=", self.last_proxy_log)

    def test_every_rendered_rival_box_stays_inside_the_asphalt(self) -> None:
        self.run_sequence(0, [0], rival_dx=8)
        records = re.findall(
            r"collision_visual_box rival=\w+ .*?output_bounds=(\d+),(\d+),(\d+),(\d+).*?output_road=(\d+),(\d+)",
            self.last_proxy_log,
        )
        self.assertTrue(records, self.last_proxy_log)
        for record in records:
            left, _top, right, _bottom, road_left, road_right = map(int, record)
            self.assertGreaterEqual(left, road_left, (record, self.last_proxy_log))
            self.assertLessEqual(right, road_right, (record, self.last_proxy_log))

    def test_visual_lane_control_never_moves_player_away_from_static_stella_hitbox(self) -> None:
        # Se o frame do Stella não deslocou a hitbox, o proxy não pode mover
        # apenas a arte HD para outra faixa: isso criava colisões fantasma.
        center = self.run_sequence(0, [0] * 12, input_mode="keyboard_poll", key_sequence=["none"] * 12)[-1]
        left = self.run_sequence(0, [0] * 12, input_mode="keyboard_poll", key_sequence=["none"] + ["left"] * 11)[-1]
        right = self.run_sequence(0, [0] * 12, input_mode="keyboard_poll", key_sequence=["none"] + ["right"] * 11)[-1]
        x_center = self.player_blue_centroid(center)
        x_left = self.player_blue_centroid(left)
        x_right = self.player_blue_centroid(right)
        self.assertAlmostEqual(x_left, x_center, delta=4.0, msg=(x_center, x_left, x_right))
        self.assertAlmostEqual(x_right, x_center, delta=4.0, msg=(x_center, x_left, x_right))
        self.assertIn("player_authority=stella_source_x", self.last_proxy_log)

    def test_red_white_kerbs_animate_between_consecutive_frames(self) -> None:
        frames = self.run_sequence(0, [0] * 5)
        # Localiza um pixel do zebrado esquerdo pela cor real do compositor;
        # a mesma coordenada deve alternar entre vermelho e branco com o scroll.
        y = 650
        red = np.array([192, 43, 46], dtype=np.uint8)
        white = np.array([226, 225, 214], dtype=np.uint8)
        row = frames[0][y]
        mask = np.all(row == red, axis=1) | np.all(row == white, axis=1)
        candidates = np.where(mask & (np.arange(mask.size) < 260))[0]
        self.assertGreater(len(candidates), 0, "Zebrado esquerdo não encontrado no frame.")
        sample_x = int(candidates[0])
        first = tuple(int(v) for v in frames[0][y, sample_x])
        fourth = tuple(int(v) for v in frames[3][y, sample_x])
        self.assertNotEqual(first, fourth, (sample_x, first, fourth))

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
