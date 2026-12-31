"""Only synthetic, locally generated images and checkpoints."""
import sqlite3
from contextlib import closing
import struct
import tempfile
import threading
import time
import unittest
from unittest.mock import patch
from pathlib import Path
from PIL import Image
from ugee_ai.age import (AgeEngine, DiskMemory, Governor, Memory, Model,
                          capture_frame, guard, inspect_frame, instant, select_model)
from ugee_ai.worker import handle_request

ROM="a"*64

def source():
    img=Image.new("RGBA",(32,48),(20,30,40,255))
    for y in range(8,40):
        for x in range(32):
            img.putpixel((x,y),(((x//2+y//2)%8)*25,50,80,255))
    return img

class AgeTests(unittest.TestCase):
    def test_formats_pitch_and_rejection(self):
        img=capture_frame(struct.pack("=HH",0xf800,0x07e0)+b"PAD!",2,1,8,"rgb565")
        self.assertEqual([img.getpixel((x,0)) for x in range(2)],[(255,0,0,255),(0,255,0,255)])
        self.assertEqual(capture_frame(struct.pack("=I",0x00112233),1,1,4,"xrgb8888").getpixel((0,0)),(17,34,51,255))
        self.assertEqual(capture_frame(struct.pack("=H",0x001f),1,1,2,"0rgb1555").getpixel((0,0)),(0,0,255,255))
        with self.assertRaises(ValueError): capture_frame(b"abc",1,1,3)
        with self.assertRaises(ValueError): capture_frame(b"",100000,100000,400000)

    def test_profile_isolation_and_duplicate(self):
        img=source()
        e=AgeEngine(rom_sha256=ROM,core="test",budget_ms=1000)
        self.addCleanup(e.close)
        with self.assertRaises(ValueError): e.process(None,"evolution")
        for p in ("original","crt_classic"):
            out,meta=e.process(img,p)
            self.assertEqual(out.tobytes(),img.tobytes())
            self.assertEqual(meta["engine"],"renderer_bypass")
        for p in ("aprimorado_hd","evolution"):
            out,_=e.process(None,p)
            self.assertEqual(out.size,(64,96))
        out,_=e.process(Image.new("RGBA",(4,6)),"evolution")
        self.assertEqual(out.size,(8,12))
        self.assertEqual(e.stats()["cache_hits"],0)

    def test_vision_guard_and_palette(self):
        img=source()
        self.assertEqual(inspect_frame(img).style,"pixel_art")
        self.assertTrue(guard(img,instant(img,2,"pixel_art"),2))
        self.assertFalse(guard(img,Image.new("RGBA",(64,96),"white"),2))
        self.assertFalse(guard(img,Image.new("RGBA",(64,96),(20,30,40,0)),2))
        small=Image.new("RGBA",(8,8),(0,0,0,255))
        for p in ((3,2),(2,3),(3,3),(4,4)):small.putpixel(p,(255,255,255,255))
        out=instant(small,2,"pixel_art",adaptive=True)
        nearest=instant(small,2,"pixel_art")
        self.assertNotEqual(out.tobytes(),nearest.tobytes())
        self.assertEqual(set(out.getpixel((x,y)) for y in range(16) for x in range(16)),{(0,0,0,255),(255,255,255,255)})
        self.assertEqual(out.crop((0,0,16,2)).tobytes(),nearest.crop((0,0,16,2)).tobytes())

    def test_memory_lru_corruption_and_quota(self):
        memory=Memory(8)
        memory.put("a",b"1111");memory.put("b",b"2222")
        memory.get("a");memory.put("c",b"3333")
        self.assertIsNone(memory.get("b"))
        self.assertEqual(memory.size,8)
        with tempfile.TemporaryDirectory() as directory:
            path=Path(directory)/"cache.sqlite"
            disk=DiskMemory(path,8)
            disk.put("a",b"1111");disk.put("b",b"2222")
            self.assertEqual(disk.get("a",4),b"1111")
            disk.put("c",b"3333")
            self.assertIsNone(disk.get("b",4))
            with closing(sqlite3.connect(path)) as conn,conn:
                conn.execute("UPDATE resources SET payload=? WHERE key='a'",(b"9999",))
            self.assertIsNone(disk.get("a",4))
            self.assertIsNone(DiskMemory(path,0).get("c",4))

    def test_async_temporal_reuse_and_profile_isolation(self):
        entered=threading.Event()
        release=threading.Event()
        def infer(tile,scale):
            entered.set();release.wait(3)
            return instant(tile,scale,"pixel_art")
        e=AgeEngine(rom_sha256=ROM,core="test",tile=8,budget_ms=1000,model=Model("synthetic",infer))
        try:
            img=source()
            e.process(img,"aprimorado_hd")
            self.assertFalse(entered.is_set())
            e.process(img,"evolution")
            self.assertFalse(entered.is_set())
            e.process(img,"evolution")
            self.assertTrue(entered.wait(2))
            start=time.monotonic()
            e.process(img,"evolution")
            self.assertLess(time.monotonic()-start,1.5)
            self.assertTrue(e.stats()["pending"])
            release.set()
            for _ in range(40):
                e.process(img,"evolution")
                if e.stats()["cache_hits"]:break
                time.sleep(.01)
            self.assertGreater(e.stats()["cache_hits"],0)
            self.assertGreater(e.stats()["accepted"],0)
        finally:
            release.set();e.close()

    def test_bad_model_rejected(self):
        e=AgeEngine(rom_sha256=ROM,core="test",tile=8,budget_ms=1000,
                    model=Model("bad",lambda im,s:Image.new("RGBA",(im.width*s,im.height*s),"white")))
        self.addCleanup(e.close)
        for _ in range(20):
            e.process(source(),"evolution")
            if e.stats()["rejected"]:break
            time.sleep(.01)
        self.assertGreater(e.stats()["rejected"],0)
        self.assertEqual(e.stats()["accepted"],0)

    def test_governor(self):
        g=Governor(4);g.observe(8)
        self.assertFalse(g.allow_neural)
        self.assertEqual(g.percentile(.99),8)

    def test_model_registry_real_inference(self):
        try: import torch
        except ImportError: self.skipTest("no PyTorch")
        from ugee_ai.models import ModelRegistry,build_espcn
        with tempfile.TemporaryDirectory() as directory:
            reg=ModelRegistry(Path(directory));reg.models_root.mkdir()
            cp=reg.models_root/"model.pth"
            torch.save({"model_state_dict":build_espcn(2).state_dict()},cp)
            entry={"id":"synthetic","architecture":"ugee_espcn_v1","scale":2,"checkpoint":"model.pth","content_type":"pixel_art","version":"1"}
            reg.register(entry)
            with patch("ugee_ai.models.ModelRegistry",return_value=reg):
                self.assertIsNone(select_model(2,"pixel_art"))
                reg.register({**entry,"license":"MIT"})
                model=select_model(2,"pixel_art")
                img=Image.new("RGBA",(8,8),(40,70,90,120))
                out=model.infer(img,2)
                self.assertEqual(out.size,(16,16))
                self.assertEqual(out.getpixel((0,0))[3],120)
                self.assertEqual(model.infer(img,2).tobytes(),out.tobytes())
                cp.write_bytes(b"changed")
                with self.assertRaisesRegex(ValueError,"changed"):model.infer(img,2)

    def test_worker_protocol(self):
        with tempfile.TemporaryDirectory() as directory:
            root=Path(directory);img=source()
            raw=root/"in.rgba";raw.write_bytes(img.tobytes())
            output=root/"out.rgba"
            with self.assertRaises(ValueError):
                handle_request({"op":"age_open","rom_sha256":ROM,"core":"fixture"})
            handle_request({"op":"age_open","rom_sha256":ROM,"core":"fixture","authorized_assets":True})
            try:
                res=handle_request({"op":"age_frame","profile":"evolution","input_path":str(raw),"output_path":str(output),"width":32,"height":48})
                self.assertEqual((res["width"],res["height"]),(64,96))
                self.assertEqual(output.stat().st_size,64*96*4)
                self.assertEqual(handle_request({"op":"age_status"})["frames"],1)
            finally:handle_request({"op":"age_close"})

if __name__=="__main__":unittest.main()
