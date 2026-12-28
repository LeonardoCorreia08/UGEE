from __future__ import annotations
import sys
from pathlib import Path
from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "teste" / "python"))
from test_proxy_live import LiveProxyCallbackTests  # noqa: E402


def main() -> None:
    LiveProxyCallbackTests.setUpClass()
    test = LiveProxyCallbackTests()
    try:
        frames = {
            "CURVA À ESQUERDA": test.run_case(1),
            "PISTA RETA": test.run_case(0),
            "CURVA À DIREITA": test.run_case(-1),
        }
        steering_frames = {
            "CONTROLE À ESQUERDA (RETA)": test.run_case(0, steering=-20000),
            "CONTROLE NEUTRO (RETA)": test.run_case(0, steering=0),
            "CONTROLE À DIREITA (RETA)": test.run_case(0, steering=20000),
        }

        # Demonstra a sequência de troca de faixa: centro -> esquerda -> centro -> direita.
        lane_sequence = [0, -22000] + [0] * 10 + [0, 22000] + [0] * 10 + [0, 22000] + [0] * 10
        lane_frames = test.run_sequence(0, lane_sequence)
    finally:
        LiveProxyCallbackTests.tearDownClass()

    out_dir = ROOT / "emuladores" / "atari2600" / "evolution" / "enduro" / "referencias"
    out_dir.mkdir(parents=True, exist_ok=True)
    panels = []
    for index, (label, array) in enumerate(frames.items()):
        image = Image.fromarray(array, "RGB")
        image.save(out_dir / ["enduro-curva-esquerda.png", "enduro-reta.png", "enduro-curva-direita.png"][index])
        panels.append((label, image))

    font = ImageFont.load_default()
    width, height = 1920, 1000
    sheet = Image.new("RGB", (width, height), (9, 15, 22))
    draw = ImageDraw.Draw(sheet)
    panel_w, panel_h = 640, 912
    for index, (label, image) in enumerate(panels):
        x = index * panel_w
        draw.rectangle((x + 12, 10, x + panel_w - 12, 54), fill=(9, 26, 42), outline=(29, 164, 228), width=2)
        draw.text((x + 28, 25), label, fill=(245, 248, 251), font=font)
        sheet.paste(image, (x, 70))
    draw.text((22, 985), "UGEE · Enduro Evolução IA · callback Libretro + core mock · captura de referência real do Stella", fill=(170, 195, 215), font=font)
    sheet.save(out_dir / "enduro-callback-tres-estados.png")

    gif_frames = []
    for _, image in panels:
        gif_frames.extend([image, image])
    gif_frames[0].save(
        out_dir / "enduro-callback-tres-estados.gif",
        save_all=True,
        append_images=gif_frames[1:],
        duration=300,
        loop=0,
        optimize=True,
    )

    # Testa a direção do jogador numa reta: muda somente o monoposto, não o asfalto.
    steering_panels = []
    for index, (label, array) in enumerate(steering_frames.items()):
        image = Image.fromarray(array, "RGB")
        steering_panels.append((label, image))
        image.save(out_dir / ["enduro-controle-esquerda-na-reta.png", "enduro-controle-neutro-na-reta.png", "enduro-controle-direita-na-reta.png"][index])
    steering_sheet = Image.new("RGB", (1920, 1000), (9, 15, 22))
    steering_draw = ImageDraw.Draw(steering_sheet)
    for index, (label, image) in enumerate(steering_panels):
        x = index * panel_w
        steering_draw.rectangle((x + 12, 10, x + panel_w - 12, 54), fill=(9, 26, 42), outline=(29, 164, 228), width=2)
        steering_draw.text((x + 28, 25), label, fill=(245, 248, 251), font=font)
        steering_sheet.paste(image, (x, 70))
    steering_draw.text((22, 985), "UGEE · Controle horizontal · pista permanece reta · callback C++ + core mock", fill=(170, 195, 215), font=font)
    steering_sheet.save(out_dir / "enduro-controle-tres-estados-na-reta.png")
    steering_gif_frames = []
    for _, image in steering_panels:
        steering_gif_frames.extend([image, image])
    steering_gif_frames[0].save(
        out_dir / "enduro-controle-tres-estados-na-reta.gif",
        save_all=True,
        append_images=steering_gif_frames[1:],
        duration=260,
        loop=0,
        optimize=True,
    )
    # Comparação das três posições finais, no mesmo traçado reto.
    lane_state_frames = [lane_frames[11], lane_frames[23], lane_frames[35]]
    lane_labels = ["FAIXA ESQUERDA", "FAIXA CENTRAL", "FAIXA DIREITA"]
    lane_sheet = Image.new("RGB", (1920, 1000), (9, 15, 22))
    lane_draw = ImageDraw.Draw(lane_sheet)
    lane_width, lane_height = 640, 912
    for index, (label, array) in enumerate(zip(lane_labels, lane_state_frames)):
        image = Image.fromarray(array, "RGB")
        image.save(out_dir / ["enduro-faixa-esquerda.png", "enduro-faixa-central.png", "enduro-faixa-direita.png"][index])
        lane_draw.rectangle((index * lane_width + 12, 10, (index + 1) * lane_width - 12, 54), fill=(9, 26, 42), outline=(29, 164, 228), width=2)
        lane_draw.text((index * lane_width + 28, 25), label, fill=(245, 248, 251), font=font)
        lane_sheet.paste(image, (index * lane_width, 70))
    lane_draw.text((22, 985), "UGEE · 3 faixas discretas · troca gradual · sprite reto após concluir · pneus apoiados no asfalto", fill=(170, 195, 215), font=font)
    lane_sheet.save(out_dir / "enduro-tres-faixas.png")

    # GIF do callback frame a frame mostrando a manobra e o retorno à pose traseira reta.
    animated = [Image.fromarray(frame, "RGB") for frame in lane_frames]
    animated[0].save(
        out_dir / "enduro-troca-de-faixa.gif",
        save_all=True,
        append_images=animated[1:],
        duration=85,
        loop=0,
        optimize=True,
    )
    print("Pré-visualizações de curva, três faixas e troca frame a frame geradas pelo callback C++ da proxy.")


if __name__ == "__main__":
    main()
