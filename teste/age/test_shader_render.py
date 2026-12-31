"""Execute shipped GLSL on a real OpenGL context (EGL/llvmpipe supported).
Requires moderngl and numpy; never reads ROMs or game assets.
"""
from pathlib import Path
import time
import moderngl
import numpy as np

root = Path(__file__).resolve().parents[2]
shader = (root / "emuladores/age/shaders/ugee-live.glsl").read_text()
ctx = moderngl.create_standalone_context(backend="egl", require=330)
program = ctx.program(vertex_shader=shader.replace("#version 130", "#version 130\n#define VERTEX 1",1),
                      fragment_shader=shader.replace("#version 130", "#version 130\n#define FRAGMENT 1",1))
vertices=np.array([[-1,-1,0,1,0,0],[1,-1,0,1,1,0],[-1,1,0,1,0,1],[1,1,0,1,1,1]],dtype="f4")
vbo=ctx.buffer(vertices.tobytes())
vao=ctx.vertex_array(program,[(vbo,"4f 2f","VertexCoord","TexCoord")])
program["MVPMatrix"].write(np.eye(4,dtype="f4").tobytes())
program["Texture"].value=0
program["PrevTexture"].value=1

def render(frame, mode=2, previous=None, scale=4, count=3):
    if previous is None: previous=frame
    h,w=frame.shape[:2]; ph,pw=previous.shape[:2]
    src=ctx.texture((w,h),3,np.ascontiguousarray(frame).tobytes())
    prev=ctx.texture((pw,ph),3,np.ascontiguousarray(previous).tobytes())
    for tex in (src,prev):
        tex.filter=(moderngl.NEAREST,moderngl.NEAREST)
        tex.repeat_x=tex.repeat_y=False
    src.use(0);prev.use(1)
    output=ctx.simple_framebuffer((w*scale,h*scale),components=4)
    output.use()
    program["TextureSize"].value=(w,h)
    program["InputSize"].value=(w,h)
    program["OutputSize"].value=(w*scale,h*scale)
    program["PrevTextureSize"].value=(pw,ph)
    program["PrevInputSize"].value=(pw,ph)
    program["FrameCount"].value=count
    program["UGEE_MODE"].value=mode
    vao.render(moderngl.TRIANGLE_STRIP)
    data=np.frombuffer(output.read(components=3,alignment=1),dtype=np.uint8).reshape(h*scale,w*scale,3).copy()
    output.release();prev.release();src.release()
    return data

def nearest(x,scale=4): return x.repeat(scale,axis=0).repeat(scale,axis=1)
# Synthetic diagonal boundary, 1px stroke, isolated dot, and gradient panel.
frame=np.zeros((32,48,3),dtype=np.uint8)
frame[:]=(18,28,38)
for y in range(8,23):
    frame[y,4:y+1]=(228,164,64)
frame[4:28,30]=(245,245,245); frame[5,34]=(242,60,85)
for x in range(36,47): frame[10:23,x]=(100+x-36,130+x-36,160+x-36)
base=nearest(frame)
hd=render(frame,0);crt=render(frame,1);age=render(frame,2)
assert not np.array_equal(hd,age), "HD and AGE identical"
assert not np.array_equal(crt,age), "CRT and AGE identical"
assert not np.array_equal(base,age), "AGE didn't alter presentation"
assert np.array_equal(render(frame,2,scale=1),frame), "Native scale must be unchanged"
# Exact flat color and thin high-contrast features preserved.
assert np.all(age[0:8,0:8]==frame[0,0])
assert np.all(age[12*4:20*4,30*4:31*4]==frame[12,30])
assert np.all(age[5*4:6*4,34*4:35*4]==frame[5,34])
# Each output channel bounded by local 3x3 input neighborhood.
for y in range(frame.shape[0]):
    for x in range(frame.shape[1]):
        patch=frame[max(0,y-1):y+2,max(0,x-1):x+2].reshape(-1,3)
        tile=age[y*4:(y+1)*4,x*4:(x+1)*4]
        assert np.all(tile>=patch.min(axis=0)) and np.all(tile<=patch.max(axis=0)), (x,y)
# Abrupt scene change must not blend prior colors in a flat region.
new=np.full_like(frame,(31,190,99))
assert np.array_equal(render(new,2,previous=frame),nearest(new))
# Temporal gating changes edge reconstruction on motion, history-size mismatch falls back.
old=np.zeros_like(frame);old[:]=(77,12,190)
motion=render(frame,2,previous=old)
assert np.any(motion!=age),"Temporal confidence did not affect diagonal"
assert np.array_equal(render(frame,2,previous=old[:16,:24]),render(frame,2,count=0)), "Size change not safely handled"
print("PASS: GLSL compiled, all four profiles distinct/bypass, native pixel accuracy, thin-line/point preservation, color envelope, temporal confidence, no trails on scene cut, resolution change")
print("Renderer:",ctx.info["GL_RENDERER"],ctx.info["GL_VERSION"])
print("AGE changed output pixels:",int(np.any(age!=base,axis=2).sum()),"/",age.shape[0]*age.shape[1])
# Benchmark includes upload/readback, not physical gameplay FPS.
big=np.tile(frame,(8,7,1))[:240,:320]
times=[]
for i in range(10):
    t=time.perf_counter();render(big,2,scale=4);times.append((time.perf_counter()-t)*1000)
print(f"CPU software EGL, 320x240 -> 1280x960 incl upload/readback: median {np.median(times):.2f} ms, p95 {np.percentile(times,95):.2f} ms (not hardware FPS)")
