"""Validate both GPU shader formats using actual GLSL/SPIR-V tools."""
from pathlib import Path
import subprocess
import tempfile
import sys
from generate_shaders import ROOT
subprocess.run([sys.executable, str(Path(__file__).with_name("generate_shaders.py")), "--check"], check=True)
with tempfile.TemporaryDirectory() as tmp:
    tmp=Path(tmp)
    for name, version in (("ugee-live",130),("ugee-age-safe",120),("ugee-hd-safe",120),("ugee-crt-safe",120)):
        slang=(ROOT/f"{name}.slang").read_text()
        shared, rest=slang.split("#pragma stage vertex")
        vertex, fragment=rest.split("#pragma stage fragment")
        glsl=(ROOT/f"{name}.glsl").read_text()
        for stage,macro,body in [("vert","VERTEX",vertex),("frag","FRAGMENT",fragment)]:
            s=tmp/f"age.{stage}";s.write_text(shared+body)
            spv=s.with_suffix(f".{stage}.spv")
            subprocess.run(["glslangValidator","-V",str(s),"-o",str(spv)],check=True)
            subprocess.run(["spirv-val",str(spv)],check=True)
            g=tmp/f"age-gl.{stage}"
            g.write_text(glsl.replace(f"#version {version}",f"#version {version}\n#define {macro} 1",1))
            subprocess.run(["glslangValidator",str(g)],check=True)
            print(f"PASS {stage}: GLSL, Slang/SPIR-V")
for fmt in ("glsl","slang"):
    for name, mode in (("hd",0),("crt",1),("evolution",2)):
        p=ROOT/f"ugee-{name}.{fmt}p"
        assert p.is_file()
        if name=="evolution":
            assert "ugee-age-safe." in p.read_text() and "scale_type" not in p.read_text()
        else: assert f"ugee-{name}-safe." in p.read_text() and "scale_type" not in p.read_text() and "UGEE_MODE" not in p.read_text()
print("PASS: six self-contained presets")
