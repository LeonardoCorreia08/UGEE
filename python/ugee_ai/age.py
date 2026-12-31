"""AGE: local adaptive enhancement of authorized software-video frames.

The engine does not modify games, audio, input, ROMs or core state. Its tile
identity is exact, not semantic sprite recognition. No remote generation.
"""
from __future__ import annotations

from collections import OrderedDict, deque
from concurrent.futures import Future, ThreadPoolExecutor
from contextlib import closing
from dataclasses import dataclass
import hashlib
import math
from pathlib import Path
import sqlite3
import time
from typing import Callable

import numpy as np
from PIL import Image

PROFILES = {"original", "aprimorado_hd", "crt_classic", "evolution"}
MAX_PIXELS = 4_000_000
MAX_HD_PIXELS = 16_000_000
MAX_STORAGE = 512 * 1024 * 1024
VERSION = "age-v2"


def sha(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


# AGE Vision
def capture_frame(data: bytes, width: int, height: int, pitch: int,
                  pixel_format: str = "rgba8") -> Image.Image:
    """Convert Libretro software formats in native byte order, respecting pitch."""
    if width <= 0 or height <= 0 or width * height > MAX_PIXELS:
        raise ValueError("invalid frame dimensions")
    bpp = {"rgba8": 4, "xrgb8888": 4, "rgb565": 2, "0rgb1555": 2}.get(pixel_format)
    if bpp is None:
        raise ValueError("unsupported software pixel format")
    if pitch < width*bpp or pitch*height > 64*1024*1024 or len(data) != pitch*height:
        raise ValueError("invalid frame pitch or buffer")
    rows = np.frombuffer(data, dtype=np.uint8).reshape(height, pitch)[:, :width*bpp].copy()
    if pixel_format == "rgba8":
        return Image.fromarray(rows.reshape(height, width, 4))
    packed = rows.view(np.uint32 if bpp == 4 else np.uint16).reshape(height, width).astype(np.uint32)
    out = np.empty((height, width, 4), dtype=np.uint8)
    if bpp == 4:
        out[:,:,0], out[:,:,1], out[:,:,2] = packed>>16, packed>>8, packed
    else:
        shift, mask = (11,63) if pixel_format == "rgb565" else (10,31)
        out[:,:,0] = (((packed>>shift)&31)*255+15)//31
        out[:,:,1] = (((packed>>5)&mask)*255+mask//2)//mask
        out[:,:,2] = ((packed&31)*255+15)//31
    out[:,:,3] = 255
    return Image.fromarray(out)


@dataclass(frozen=True)
class Vision:
    style: str
    colors: int
    edge_ratio: float
    palette_sha256: str


def inspect_frame(image: Image.Image) -> Vision:
    """Bounded palette/edge heuristic; unknown is never treated as a known sprite."""
    data = np.asarray(image if image.mode == "RGBA" else image.convert("RGBA"))
    sample = data[::max(1, math.ceil(image.height/96)), ::max(1,math.ceil(image.width/96)), :3]
    packed = (sample[:,:,0].astype(np.uint32)<<16) | (sample[:,:,1].astype(np.uint32)<<8) | sample[:,:,2]
    palette = np.unique(packed).astype("<u4", copy=False)
    edge = float(np.mean(packed[:,1:] != packed[:,:-1])) if packed.shape[1]>1 else 0.0
    style = "pixel_art" if len(palette)<=64 else "continuous" if len(palette)>=256 else "unknown"
    return Vision(style, len(palette), edge, sha(palette.tobytes()))


# AGE Instant
def _scale2x(image: Image.Image) -> Image.Image:
    src = np.asarray(image)
    p = np.pad(src, ((1,1),(1,1),(0,0)), mode="edge")
    b,d,e,f,h = p[:-2,1:-1],p[1:-1,:-2],src,p[1:-1,2:],p[2:,1:-1]
    def equal(a,z): return np.all(a==z,axis=2)
    active = ~equal(b,h) & ~equal(d,f)
    out = np.empty((src.shape[0]*2,src.shape[1]*2,4),dtype=np.uint8)
    for yy,xx,a,z in ((0,0,d,b),(0,1,b,f),(1,0,d,h),(1,1,h,f)):
        out[yy::2,xx::2] = np.where((active & equal(a,z))[:,:,None],a,e)
    result = Image.fromarray(out)
    result.putalpha(image.getchannel("A").resize(result.size, Image.Resampling.NEAREST))
    return result


def instant(image: Image.Image, scale: int, style: str, adaptive=False) -> Image.Image:
    method = Image.Resampling.BICUBIC if style=="continuous" else Image.Resampling.NEAREST
    out = image.resize((image.width*scale,image.height*scale),method)
    if adaptive and style=="pixel_art":
        edge = _scale2x(image)
        if scale==4: edge = _scale2x(edge)
        margin=max(1,image.height//8)*scale
        if edge.height>2*margin:
            out.paste(edge.crop((0,margin,edge.width,edge.height-margin)),(0,margin))
    out.putalpha(image.getchannel("A").resize(out.size,Image.Resampling.NEAREST))
    return out


# AGE Guardian
def guard(src: Image.Image, candidate: Image.Image, scale: int) -> bool:
    if candidate.mode!="RGBA" or candidate.size!=(src.width*scale,src.height*scale):
        return False
    alpha=src.getchannel("A").resize(candidate.size,Image.Resampling.NEAREST)
    if candidate.getchannel("A").tobytes()!=alpha.tobytes(): return False
    down=np.asarray(candidate.convert("RGB").resize(src.size,Image.Resampling.BOX),dtype=np.int16)
    delta=np.abs(down-np.asarray(src.convert("RGB"),dtype=np.int16))
    return float(delta.mean())<=8 and float(np.quantile(delta,.95))<=24


# AGE Memory
class Memory:
    def __init__(self, budget:int):
        if not 0<=budget<=MAX_STORAGE: raise ValueError("invalid memory budget")
        self.budget=budget
        self.size=0
        self.entries: OrderedDict[str,bytes]=OrderedDict()

    def get(self,key:str)->bytes|None:
        value=self.entries.get(key)
        if value is not None: self.entries.move_to_end(key)
        return value

    def put(self,key:str,value:bytes)->None:
        if not value or len(value)>self.budget: return
        self.size-=len(self.entries.pop(key,b""))
        while self.entries and self.size+len(value)>self.budget:
            self.size-=len(self.entries.popitem(last=False)[1])
        self.entries[key]=value
        self.size+=len(value)


class DiskMemory:
    """Persistent exact content cache with payload quota, not SQLite file quota."""
    def __init__(self,path:Path,budget:int):
        if not 0<=budget<=MAX_STORAGE: raise ValueError("invalid disk budget")
        self.path,self.budget=Path(path),budget

    def _connect(self):
        self.path.parent.mkdir(parents=True,exist_ok=True)
        db=sqlite3.connect(self.path,timeout=1)
        db.execute("CREATE TABLE IF NOT EXISTS resources (key TEXT PRIMARY KEY, digest TEXT, payload BLOB, touched INTEGER)")
        return db

    def get(self,key:str,expected:int)->bytes|None:
        if expected>self.budget: return None
        with closing(self._connect()) as db,db:
            row=db.execute("SELECT digest,payload FROM resources WHERE key=? AND length(payload)=?",(key,expected)).fetchone()
            if not row or sha(row[1])!=row[0]:
                db.execute("DELETE FROM resources WHERE key=?",(key,))
                return None
            db.execute("UPDATE resources SET touched=? WHERE key=?",(time.time_ns(),key))
            return row[1]

    def put(self,key:str,value:bytes)->None:
        if not value or len(value)>self.budget: return
        with closing(self._connect()) as db,db:
            db.execute("BEGIN IMMEDIATE")
            db.execute("INSERT OR REPLACE INTO resources VALUES(?,?,?,?)",(key,sha(value),value,time.time_ns()))
            total=db.execute("SELECT COALESCE(SUM(length(payload)),0) FROM resources").fetchone()[0]
            while total>self.budget:
                k,n=db.execute("SELECT key,length(payload) FROM resources ORDER BY touched,key LIMIT 1").fetchone()
                db.execute("DELETE FROM resources WHERE key=?",(k,))
                total-=n


# AGE Neural
@dataclass(frozen=True)
class Model:
    identity: str
    infer: Callable[[Image.Image,int],Image.Image]


def select_model(scale:int,style:str)->Model|None:
    """Only explicitly licensed/versioned local ESPCN models; lazy worker loading."""
    from .models import ModelRegistry,load_model
    from .device import resolve_torch_device
    from .inference import tiled_forward
    reg=ModelRegistry()
    for entry in reg.list_models():
        if not (entry.get("available") and entry.get("content_type")==style
                and entry.get("scale")==scale and entry.get("license") and entry.get("version")
                and entry.get("architecture")=="ugee_espcn_v1"):
            continue
        checkpoint=Path(entry["checkpoint"])
        stat=checkpoint.stat()
        if stat.st_size>MAX_STORAGE: continue
        with checkpoint.open("rb") as stream: digest=hashlib.file_digest(stream,"sha256").hexdigest()
        identity=sha(f"{entry['id']}:{entry['version']}:{digest}".encode())
        loaded=None
        device=None
        def infer(image,factor):
            nonlocal loaded,device
            import torch
            current=reg.resolve(entry["id"])
            check=checkpoint.stat()
            if (current["checkpoint_path"]!=checkpoint or current.get("version")!=entry["version"]
                    or current.get("license")!=entry["license"]
                    or (check.st_size,check.st_mtime_ns)!=(stat.st_size,stat.st_mtime_ns)):
                raise ValueError("model checkpoint or registry changed")
            if loaded is None:
                with checkpoint.open("rb") as stream:
                    if hashlib.file_digest(stream,"sha256").hexdigest()!=digest:
                        raise ValueError("model checkpoint changed")
                device,_=resolve_torch_device("auto")
                loaded,_=load_model(entry["id"],device,reg)
            tensor=torch.from_numpy(np.asarray(image.convert("RGB"),dtype=np.float32)/255).permute(2,0,1).unsqueeze(0)
            try:
                pred=tiled_forward(loaded,tensor.to(device),factor)
            except (RuntimeError,MemoryError):
                if str(device)=="cpu": raise
                device=torch.device("cpu")
                loaded,_=load_model(entry["id"],device,reg)
                pred=tiled_forward(loaded,tensor.to(device),factor)
            out=Image.fromarray(pred.squeeze(0).permute(1,2,0).clamp(0,1).mul(255).byte().cpu().numpy()).convert("RGBA")
            out.putalpha(image.getchannel("A").resize(out.size,Image.Resampling.NEAREST))
            return out
        return Model(identity,infer)
    return None


# AGE Governor
class Governor:
    def __init__(self,budget_ms:float):
        if not math.isfinite(budget_ms) or not .1<=budget_ms<=1000:
            raise ValueError("invalid budget")
        self.budget_ms=budget_ms
        self.samples=deque(maxlen=120)
        self.cooldown=0

    def observe(self,ms:float):
        self.samples.append(ms)
        self.cooldown=8 if ms>self.budget_ms else max(0,self.cooldown-1)

    def percentile(self,p:float)->float:
        values=sorted(self.samples)
        return values[max(0,math.ceil(len(values)*p)-1)] if values else 0.0

    @property
    def allow_neural(self):
        return not self.cooldown and self.percentile(.95)<=self.budget_ms


class AgeEngine:
    """Session with one producer and one in-flight neural job. Never waits on
    neural inference in process(). Each exact tile must recur before promotion.
    """
    def __init__(self,*,rom_sha256:str,core:str,scale=2,budget_ms=4.0,
                 memory_bytes=32*1024*1024,disk:DiskMemory|None=None,
                 model:Model|None=None,tile=32):
        if len(rom_sha256)!=64 or any(c not in "0123456789abcdef" for c in rom_sha256):
            raise ValueError("actual ROM SHA-256 required")
        if not core or len(core)>256 or scale not in (2,4) or not 8<=tile<=128:
            raise ValueError("invalid AGE configuration")
        self.namespace=sha(f"{VERSION}:{rom_sha256}:{core}:{scale}:{tile}:{model.identity if model else 'baseline'}".encode())
        self.scale,self.tile,self.model=scale,tile,model
        self.memory=Memory(memory_bytes)
        self.disk=disk
        self.governor=Governor(budget_ms)
        self.executor=ThreadPoolExecutor(max_workers=1,thread_name_prefix="age")
        self.pending: tuple[str,Future]|None=None
        self.previous:Image.Image|None=None
        self.seen:set[str]=set()
        self.rejected:OrderedDict[str,None]=OrderedDict()
        self.frames=self.hits=self.accepted=self.errors=0
        self.closed=False

    def _job(self,key,source):
        size=(source.width*self.scale,source.height*self.scale)
        if self.disk:
            cached=self.disk.get(key,size[0]*size[1]*4)
            if cached is not None and guard(source,Image.frombytes("RGBA",size,cached),self.scale):
                return cached
        candidate=self.model.infer(source,self.scale)
        if not guard(source,candidate,self.scale): return None
        baseline=instant(source,self.scale,"pixel_art")
        b=self.scale
        if candidate.width>2*b and candidate.height>2*b:
            baseline.paste(candidate.crop((b,b,candidate.width-b,candidate.height-b)),(b,b))
        if not guard(source,baseline,self.scale): return None
        data=baseline.tobytes()
        if self.disk: self.disk.put(key,data)
        return data

    def _collect(self):
        if self.pending is None or not self.pending[1].done(): return
        key,future=self.pending
        self.pending=None
        try:
            data=future.result()
            if data is not None:
                self.memory.put(key,data)
                self.accepted+=1
                return
        except Exception: self.errors+=1
        self.rejected[key]=None
        while len(self.rejected)>1024: self.rejected.popitem(last=False)

    def stats(self):
        return {"frames":self.frames,"cache_hits":self.hits,"accepted":self.accepted,
                "rejected":len(self.rejected),"worker_errors":self.errors,"pending":self.pending is not None,
                "memory_bytes":self.memory.size,"p95_ms":self.governor.percentile(.95),
                "p99_ms":self.governor.percentile(.99),"neural_enabled":self.model is not None,
                "cooldown":self.governor.cooldown}

    def process(self,image:Image.Image|None,profile:str):
        if self.closed or profile not in PROFILES: raise ValueError("invalid session or profile")
        start=time.perf_counter()
        if image is None:
            if self.previous is None: raise ValueError("duplicate before initial frame")
            image=self.previous
        else:
            if not 0<image.width*image.height<=MAX_PIXELS: raise ValueError("invalid frame size")
            image=image if image.mode=="RGBA" else image.convert("RGBA")
            if self.previous is not None and self.previous.size!=image.size: self.seen.clear()
            self.previous=image.copy()
        self.frames+=1
        if profile!="evolution": self.seen.clear()
        if profile in {"original","crt_classic"}: return image.copy(),{**self.stats(),"profile":profile,"engine":"renderer_bypass"}
        if image.width*image.height*self.scale**2>MAX_HD_PIXELS:
            return image.copy(),{**self.stats(),"profile":profile,"engine":"size_fallback"}
        vision=inspect_frame(image)
        # Avoid expensive processing at higher resolutions under a tight budget.
        adaptive=self.governor.allow_neural and image.width*image.height<=100_000
        output=instant(image,self.scale,vision.style,adaptive=adaptive)
        if profile=="evolution":
            self._collect()
            now=set()
            if self.model and vision.style=="pixel_art" and self.governor.allow_neural:
                for y in range(self.tile,image.height-self.tile,self.tile):
                    for x in range(0,image.width-self.tile+1,self.tile):
                        if (time.perf_counter()-start)*1000>self.governor.budget_ms: break
                        tile=image.crop((x,y,x+self.tile,y+self.tile))
                        local=inspect_frame(tile)
                        # HUD heuristic: margin bands and low-color/high-frequency tiles.
                        if local.colors<=4 or local.edge_ratio>.8: continue
                        key=sha(self.namespace.encode()+tile.tobytes())
                        now.add(key)
                        cached=self.memory.get(key)
                        if cached is not None:
                            candidate=Image.frombytes("RGBA",(self.tile*self.scale,)*2,cached)
                            b=self.scale
                            output.paste(candidate.crop((b,b,candidate.width-b,candidate.height-b)),(x*self.scale+b,y*self.scale+b))
                            self.hits+=1
                        elif key in self.seen and key not in self.rejected and self.pending is None:
                            self.pending=(key,self.executor.submit(self._job,key,tile))
                    else: continue
                    break
            self.seen=now
        self.governor.observe((time.perf_counter()-start)*1000)
        return output,{**self.stats(),"profile":profile,"engine":"age_cpu","style":vision.style,"palette_sha256":vision.palette_sha256}

    def close(self):
        if not self.closed:
            self.closed=True
            self.executor.shutdown(wait=True,cancel_futures=True)
