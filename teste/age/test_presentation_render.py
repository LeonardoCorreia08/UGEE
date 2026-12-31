"""Render the actual HD/CRT presets on OpenGL. No game files required."""
from pathlib import Path
import numpy as np
import moderngl

root = Path(__file__).resolve().parents[2] / "emuladores/age/shaders"
ctx = moderngl.create_standalone_context(backend="egl", require=210)
# Multiple strong colors and a fine pattern. A flat blue or black image fails.
frame = np.zeros((16, 24, 3), dtype=np.uint8)
frame[:8, :12] = (225, 30, 50)
frame[:8, 12:] = (20, 210, 70)
frame[8:, :12] = (30, 60, 230)
frame[8:, 12:] = (210, 190, 80)
frame[5:11, 11:13] = (250, 250, 250)
h, w = frame.shape[:2]
scale = 4
# Simulate the padded RetroArch texture and crop via texture coordinates.
padded = np.zeros((32, 32, 3), dtype=np.uint8)
padded[:h,:w] = frame
src = ctx.texture((32,32), 3, padded.tobytes())
src.filter = (moderngl.NEAREST, moderngl.NEAREST)
src.repeat_x = src.repeat_y = False
src.use(0)
vertices = np.array([[-1,-1,0,1,0,0],[1,-1,0,1,w/32,0],[-1,1,0,1,0,h/32],[1,1,0,1,w/32,h/32]], dtype="f4")
vbo = ctx.buffer(vertices.tobytes())
target = ctx.simple_framebuffer((w*scale,h*scale), components=4)
target.use()
nearest = frame.repeat(scale,axis=0).repeat(scale,axis=1)
rendered = {}
for name in ("hd","crt"):
    preset = (root / f"ugee-{name}.glslp").read_text()
    shader_name = next(line.split('"')[1] for line in preset.splitlines() if line.startswith("shader0"))
    assert shader_name == f"ugee-{name}-safe.glsl"
    assert "scale_type" not in preset
    code = (root / shader_name).read_text()
    assert "PrevTexture" not in code and "UGEE_MODE" not in code
    program = ctx.program(vertex_shader=code.replace("#version 120","#version 120\n#define VERTEX 1",1),
                          fragment_shader=code.replace("#version 120","#version 120\n#define FRAGMENT 1",1))
    vao = ctx.vertex_array(program, [(vbo, "4f 2f", "VertexCoord", "TexCoord")])
    program["MVPMatrix"].write(np.eye(4,dtype="f4").tobytes())
    program["Texture"].value = 0
    def render(size=(w,h), tex=(32,32), output=(w*scale,h*scale)):
        program["InputSize"].value = size
        program["TextureSize"].value = tex
        program["OutputSize"].value = output
        target.clear(0,0,0,1)
        vao.render(moderngl.TRIANGLE_STRIP)
        return np.frombuffer(target.read(components=3,alignment=1),dtype=np.uint8).reshape(h*scale,w*scale,3).copy()
    image=render()
    rendered[name]=image
    assert not np.array_equal(nearest,image), f"{name}: no effect"
    assert np.unique(image.reshape(-1,3),axis=0).shape[0] >= 5, f"{name}: flat image"
    # In all four colored quadrants, strong original channel(s) survive.
    for y,x in [(2,2),(2,16),(12,2),(12,16)]:
        tile=image[y*scale:(y+1)*scale,x*scale:(x+1)*scale].astype(int)
        c=frame[y,x].astype(int)
        assert np.all(tile >= c*0.72-1) and np.all(tile <= c+1), (name,y,x)
    # Geometry unavailable: exact source bypass, not black/blue.
    for size,tex,output in [((0,0),(32,32),(96,64)),((24,16),(0,0),(96,64)),((33,33),(32,32),(96,64)),((24,16),(32,32),(0,0))]:
        assert np.array_equal(render(size,tex,output),nearest), (name,size,tex,output)
    assert np.array_equal(render(output=(w,h)),nearest), "native scale bypass"
    print(f"PASS {name}: actual GLSL preset, padded source, multicolor frame, effect active, invalid geometry and native bypass")
assert not np.array_equal(rendered["hd"],rendered["crt"])
print("PASS: independent HD / CRT; renderer:",ctx.info["GL_RENDERER"],ctx.info["GL_VERSION"])
