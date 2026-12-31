"""Run synthetic gameplay in RetroArch for all four profiles on gl/glcore.
Linux test, requires gcc, rustc, RetroArch >= 1.20, active X display, Pillow/numpy.
Set AGE_RETROARCH to binary path; DISPLAY can be an Xvfb display.
"""
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
from PIL import Image
import numpy as np
root=Path(__file__).resolve().parents[2]
binary=Path(os.environ.get("AGE_RETROARCH",shutil.which("retroarch") or "")).resolve()
assert binary.is_file(),"Set AGE_RETROARCH"
out=Path(os.environ.get("AGE_TEST_WORK", tempfile.mkdtemp(prefix="ugee-age-retroarch-"))).resolve()
out.mkdir(parents=True,exist_ok=True)
shaders=out/"emuladores/age/shaders"
shutil.copytree(root/"emuladores/age/shaders",shaders,dirs_exist_ok=True)
cpu_dir=out/"emuladores/age/cpu";cpu_dir.mkdir(parents=True,exist_ok=True)
shutil.copy(root/"emuladores/age/cpu/ugee-age-cpu.filt",cpu_dir)
subprocess.run(["gcc","-O2","-Wall","-Wextra","-Werror","-shared","-fPIC",
                str(root/"emuladores/age/cpu/age_cpu.c"),"-o",str(cpu_dir/"ugee_age_cpu.so")],check=True)
ra=out/"RetroArch";ra.mkdir(exist_ok=True)
exe=ra/"retroarch"
if not exe.exists(): exe.symlink_to(binary)
core=out/"synthetic_libretro.so"
fixture=out/"fixture"
subprocess.run(["gcc","-std=c11","-O2","-shared","-fPIC",str(root/"teste/age/synthetic_core.c"),"-o",str(core)],check=True)
subprocess.run(["rustc","--edition=2024",str(root/"teste/age/retroarch_fixture.rs"),"-o",str(fixture)],check=True)
rom=out/"synthetic.bin";rom.write_bytes(b"UGEE synthetic test content")
env=os.environ.copy();env["HOME"]=str(out);env["LIBGL_ALWAYS_SOFTWARE"]="1"
for driver in os.environ.get("AGE_TEST_DRIVERS","gl,glcore").split(","):
    cfg=ra/"retroarch.cfg"
    base=f'''video_driver = "{driver}"
video_context_driver = "x"
video_fullscreen = "false"
video_windowed_fullscreen = "false"
video_window_custom_size_enable = "true"
video_window_width = "840"
video_window_height = "630"
video_scale = "3.0"
video_vsync = "false"
video_gpu_screenshot = "true"
audio_driver = "null"
audio_enable = "false"
input_driver = "null"
input_joypad_driver = "null"
menu_driver = "rgui"
config_save_on_exit = "false"
video_shader_enable = "false"
auto_shaders_enable = "false"
video_smooth = "false"
savestate_directory = "{out}"
savefile_directory = "{out}"
'''
    cfg.write_text(base)
    images={}
    for profile in ("original","aprimorado_hd","crt_classic","evolution","evolution_cpu"):
        png=out/f"{driver}-{profile}.png"
        subprocess.run([str(fixture),str(out),str(exe),str(core),str(rom),profile,"synthetic",str(png)],
                       check=True,timeout=40,env=env)
        assert cfg.read_text()==base,"Global RetroArch config was modified"
        logs=list((out/"teste/userdata/graphics-profiles/synthetic").glob(f"*-{profile.replace(chr(95), chr(45)) if profile == 'evolution_cpu' else profile}.log"))
        assert len(logs)==1,logs
        log=logs[0].read_text(errors="replace")
        (out/f"{driver}-{profile}.log").write_text(log)
        assert "Content ran for a total" in log,log[-2000:]
        assert png.is_file(),f"No screenshot {driver} {profile}"
        if profile=="evolution_cpu":
            assert "UGEE AGE CPU" in log and "SoftFilter" in log,log[-4000:]
        elif profile!="original":
            if driver=="gl":
                assert "Using GLSL version 120" in log and "Loaded 1 program(s)" in log,log[-4000:]
            else:
                assert ({"evolution":"ugee-age-safe.slang","aprimorado_hd":"ugee-hd-safe.slang","crt_classic":"ugee-crt-safe.slang"}[profile]) in log and "Failed to" not in "\n".join(l for l in log.splitlines() if "Slang" in l or "Shader" in l),log[-4000:]
        images[profile]=np.asarray(Image.open(png).convert("RGB"))
        assert np.unique(images[profile].reshape(-1,3),axis=0).shape[0] >= 4, f"Flat/corrupt output: {driver} {profile}"
    for p in ("aprimorado_hd","crt_classic","evolution","evolution_cpu"):
        if p=="evolution_cpu" and images["original"].shape!=images[p].shape:
            h,w=images["original"].shape[:2]
            images[p]=np.asarray(Image.fromarray(images[p]).resize((w,h),Image.Resampling.NEAREST))
        assert images["original"].shape==images[p].shape
        different=int(np.any(images["original"]!=images[p],axis=2).sum())
        assert different>0,f"No rendered effect: {driver} {p}"
        print(f"PASS RetroArch {driver} {p}: {different} output pixels changed vs Original")
    assert not np.array_equal(images["evolution"],images["aprimorado_hd"])
    assert not np.array_equal(images["evolution"],images["crt_classic"])
    # Output pixels from a constant synthetic region must not change in AGE.
    assert np.array_equal(images["original"][30:60,30:60],images["evolution"][30:60,30:60])
print("PASS: requested real RetroArch sessions; 4 independent profiles and CPU fallback; unchanged global config; actual filtered screenshot output")
print("Evidence:",out)
