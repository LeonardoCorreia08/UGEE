import json
import os
import shutil
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch
import base64

from PIL import Image, ImageDraw

from ugee_ai.remaster import (
    build_remaster_asset_plan,
    run_remaster_job,
    validate_ugeehd_package,
    _generate_with_gemini,
    _generator_command,
)
from ugee_ai.sprite_pipeline import build_sprite_atlas


ENDURO_SPRITES = [
    "car-player-blue", "car-rival-green", "car-rival-red", "car-rival-silver",
    "car-rival-yellow", "roadside-bollard", "roadside-sign", "roadside-rocks",
    "scenery-bush", "scenery-evergreen", "scenery-oak", "weather-snow-evergreen",
]


def create_enduro_fixture(workspace: Path) -> Path:
    source = workspace / "emuladores" / "atari2600" / "evolution" / "enduro"
    sprites = workspace / "fixture-sprites-input"
    sprites.mkdir(parents=True, exist_ok=True)
    for index, sprite_id in enumerate(ENDURO_SPRITES):
        image = Image.new("RGBA", (32, 28), (0, 0, 0, 0))
        draw = ImageDraw.Draw(image)
        color = ((40 + index * 12) % 255, (80 + index * 9) % 255, (120 + index * 7) % 255, 255)
        draw.rectangle((3, 4, 28, 23), fill=color, outline=(8, 8, 8, 255), width=2)
        image.save(sprites / f"{sprite_id}.png")

    build_sprite_atlas(sprites, source, max_width=512, max_height=512, padding=3, pivot_x=0.5, pivot_y=0.9)
    runtime_sprites = source / "sprites"
    runtime_sprites.mkdir(parents=True, exist_ok=True)
    for file in sprites.glob("*.png"):
        import shutil
        shutil.copy2(file, runtime_sprites / file.name)
    metadata = source / "metadata"
    metadata.mkdir(parents=True, exist_ok=True)
    (metadata / "sprite-roles.json").write_text(json.dumps({
        "format": "ugee-enduro-sprite-roles",
        "formatVersion": 1,
        "platform": "atari2600",
        "game": "enduro",
        "visualProfile": "evolution",
        "renderingIntent": {"vehicleStyle": "open-wheel-formula-racing"},
        "roles": [],
    }), encoding="utf-8")

    layers = source / "layers"
    (layers / "environment").mkdir(parents=True)
    (layers / "ui").mkdir(parents=True)
    Image.new("RGBA", (64, 96), (24, 80, 140, 255)).save(layers / "environment" / "enduro-track-background.png")
    hud = Image.new("RGBA", (192, 32), (0, 0, 0, 0))
    ImageDraw.Draw(hud).rectangle((2, 2, 189, 29), fill=(15, 16, 24, 255), outline=(235, 90, 38, 255), width=2)
    hud.save(layers / "ui" / "enduro-hud-panel.png")
    (metadata / "scene-layers.json").write_text(json.dumps({
        "format": "ugee-scene-layers",
        "formatVersion": 1,
        "game": "enduro",
        "platform": "atari2600",
        "layers": [
            {"id": "enduro-track-background", "path": "layers/environment/enduro-track-background.png"},
            {"id": "enduro-hud-panel", "path": "layers/ui/enduro-hud-panel.png"},
        ],
    }), encoding="utf-8")
    return source


def write_mock_image_provider(path: Path) -> Path:
    provider = path / "mock_image_provider.py"
    provider.write_text(r'''import json, sys
from pathlib import Path
from PIL import Image, ImageDraw
request = json.load(sys.stdin)
name = request["assetName"]
out = Path(request["outputPath"])
out.parent.mkdir(parents=True, exist_ok=True)
if name == "enduro-formula-cars":
    image = Image.new("RGBA", (300, 200), (0, 0, 0, 0)); draw = ImageDraw.Draw(image)
    for i in range(5):
        x=(i%3)*100; y=(i//3)*100
        draw.rectangle((x+12,y+20,x+88,y+80), fill=(30+i*35,80+i*20,150,255), outline=(5,5,5,255), width=3)
elif name == "enduro-roadside-scenery":
    image = Image.new("RGBA", (400, 200), (0, 0, 0, 0)); draw = ImageDraw.Draw(image)
    for i in range(7):
        x=(i%4)*100; y=(i//4)*100
        draw.ellipse((x+20,y+20,x+80,y+80), fill=(35,120+i*10,40,255), outline=(5,5,5,255), width=3)
elif name == "enduro-hud-panel":
    image = Image.new("RGBA", (600,150), (0,0,0,0)); draw=ImageDraw.Draw(image)
    draw.rectangle((8,8,592,142), fill=(14,15,20,255), outline=(240,90,30,255), width=8)
else:
    image = Image.new("RGBA", (360,540), (0,0,0,0)); draw=ImageDraw.Draw(image)
    draw.rectangle((0,0,359,539), fill=(35,90,145,255))
image.save(out, "PNG")
''', encoding="utf-8")
    return provider


class AutomaticRemasterTests(unittest.TestCase):
    def test_enduro_evolution_prompt_plan_contains_formula_cars_landscape_and_hud(self):
        plan = build_remaster_asset_plan("Enduro (1983) (Activision-Dactar) (PAL-M)", "Atari 2600", "Evolução IA")
        self.assertEqual(len(plan), 4)
        cars = next(item for item in plan if item["assetName"] == "enduro-formula-cars")
        self.assertIn("Fórmula 1", cars["prompt"])
        self.assertIn("cockpit aberto", cars["prompt"])
        self.assertIn("PROIBIDO: sedãs", cars["prompt"])
        self.assertTrue(any(item["assetName"] == "enduro-hud-panel" for item in plan))
        self.assertTrue(any(item["assetName"] == "enduro-landscape-layers" for item in plan))

    def test_profile_original_does_not_start_asset_generation(self):
        with self.assertRaisesRegex(ValueError, "somente em Evolução IA"):
            build_remaster_asset_plan("Enduro", "Atari 2600", "Original")

    def test_existing_enduro_assets_are_packaged_and_verified_without_provider(self):
        with tempfile.TemporaryDirectory() as directory:
            workspace = Path(directory)
            create_enduro_fixture(workspace)
            status = workspace / ".appdata" / "remaster-jobs" / "job-existing.json"
            result = run_remaster_job(
                game_title="Enduro", platform="Atari 2600", profile="Evolução IA",
                workspace_root=workspace, job_id="job-existing-001", status_path=status,
            )
            self.assertEqual(result["state"], "ready")
            self.assertEqual(result["validation"]["assetsChecked"], 18)
            package = Path(result["package"]["packagePath"])
            self.assertTrue(package.is_file())
            self.assertIn("packages", package.parts)
            self.assertNotIn("userdata", package.parts)
            self.assertTrue(package.is_relative_to(workspace / "emuladores" / "atari2600" / "evolution" / "enduro"))
            self.assertTrue(validate_ugeehd_package(package)["valid"])
            state = json.loads(status.read_text(encoding="utf-8"))
            self.assertEqual(state["progress"], 100)
            self.assertIn("trackBackground", state["previewAssets"])

    def test_completed_hd_package_is_reused_without_regenerating_or_creating_new_version(self):
        with tempfile.TemporaryDirectory() as directory:
            workspace = Path(directory)
            create_enduro_fixture(workspace)
            first = run_remaster_job(
                game_title="Enduro", platform="Atari 2600", profile="Evolução IA",
                workspace_root=workspace, job_id="job-cache-first", 
                status_path=workspace / ".appdata/remaster-jobs/first.json",
            )
            second = run_remaster_job(
                game_title="Enduro", platform="Atari 2600", profile="Evolução IA",
                workspace_root=workspace, job_id="job-cache-second",
                status_path=workspace / ".appdata/remaster-jobs/second.json",
            )
            self.assertEqual(second["generationMode"], "reused_completed_package")
            self.assertEqual(second["package"]["packagePath"], first["package"]["packagePath"])
            self.assertEqual(second["package"]["packageVersion"], "1.0.0")

    def test_backend_generates_prompts_calls_provider_and_builds_complete_enduro_package(self):
        with tempfile.TemporaryDirectory() as directory:
            workspace = Path(directory)
            provider = write_mock_image_provider(workspace)
            command = f'"{sys.executable}" "{provider}"'
            with patch.dict(os.environ, {"UGEE_IMAGE_GENERATOR_COMMAND": command}):
                status = workspace / ".appdata" / "remaster-jobs" / "job-generated.json"
                result = run_remaster_job(
                    game_title="Enduro", platform="Atari 2600", profile="Evolução IA",
                    workspace_root=workspace, job_id="job-generated-001", status_path=status,
                )
            self.assertEqual(result["state"], "ready")
            self.assertEqual(result["generationMode"], "generated_by_configured_provider")
            self.assertEqual(result["validation"]["assetsChecked"], 18)
            prompt_plan = Path(result["promptPlan"])
            self.assertTrue(prompt_plan.is_file())
            self.assertIn(".appdata", prompt_plan.parts)
            self.assertNotIn("userdata", prompt_plan.parts)
            saved = json.loads(prompt_plan.read_text(encoding="utf-8"))
            self.assertEqual(len(saved["assets"]), 4)
            self.assertTrue(validate_ugeehd_package(result["package"]["packagePath"])["valid"])

    def test_missing_provider_for_unknown_game_fails_without_publishing_incomplete_package(self):
        with tempfile.TemporaryDirectory() as directory:
            workspace = Path(directory)
            status = workspace / ".appdata" / "remaster-jobs" / "job-no-provider.json"
            with patch.dict(os.environ, {"UGEE_IMAGE_GENERATOR_COMMAND": ""}):
                with self.assertRaisesRegex(RuntimeError, "UGEE_IMAGE_GENERATOR_COMMAND"):
                    run_remaster_job(
                        game_title="Outro Jogo", platform="Mega Drive", profile="Evolução IA",
                        workspace_root=workspace, job_id="job-no-provider-01", status_path=status,
                    )

    def test_gemini_provider_uses_interactions_api_and_saves_image_response(self):
        class FakeResponse:
            def __enter__(self):
                return self
            def __exit__(self, *_args):
                return False
            def read(self):
                # 1x1 transparent PNG generated locally for deterministic provider testing.
                image = Image.new("RGBA", (1, 1), (10, 20, 30, 255))
                from io import BytesIO
                stream = BytesIO()
                image.save(stream, format="PNG")
                return json.dumps({"output_image": {"data": base64.b64encode(stream.getvalue()).decode("ascii")}}).encode("utf-8")

        captured = {}
        def fake_urlopen(request, timeout):
            captured["url"] = request.full_url
            captured["headers"] = {key.lower(): value for key, value in request.header_items()}
            captured["payload"] = json.loads(request.data.decode("utf-8"))
            captured["timeout"] = timeout
            return FakeResponse()

        with tempfile.TemporaryDirectory() as directory:
            output = Path(directory) / "generated.png"
            with patch("ugee_ai.remaster.urlopen", side_effect=fake_urlopen):
                _generate_with_gemini(
                    "test-key",
                    {"assetName": "enduro-formula-cars", "assetKind": "vehicle", "prompt": "F1 pixel art"},
                    output,
                )
            self.assertTrue(output.is_file())
            self.assertEqual(captured["url"], "https://generativelanguage.googleapis.com/v1beta/interactions")
            self.assertEqual(captured["headers"]["x-goog-api-key"], "test-key")
            self.assertEqual(captured["payload"]["model"], "gemini-nano-banana-3")
            self.assertEqual(captured["payload"]["response_format"]["background"], "transparent")
            self.assertEqual(captured["payload"]["input"][0]["text"], "F1 pixel art")
            self.assertEqual(captured["timeout"], 1800)

    def test_job_id_path_traversal_is_rejected(self):
        with tempfile.TemporaryDirectory() as directory:
            with self.assertRaisesRegex(ValueError, "job_id inválido"):
                run_remaster_job(
                    game_title="Enduro", platform="Atari 2600", profile="Evolução IA",
                    workspace_root=directory, job_id="../../bad", status_path=Path(directory) / "job.json",
                )


if __name__ == "__main__":
    unittest.main()


class GeneratorCommandTests(unittest.TestCase):
    def test_quoted_argv(self):
        import subprocess,shlex
        argv=[sys.executable,str(Path("folder with spaces")/"provider.py"),"quoted argument"]
        command=subprocess.list2cmdline(argv) if os.name=="nt" else shlex.join(argv)
        with patch.dict(os.environ,{"UGEE_IMAGE_GENERATOR_COMMAND":command}):
            self.assertEqual(_generator_command(),argv)
