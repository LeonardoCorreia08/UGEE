"""Reproducible AGE CPU synthetic benchmark; excludes neural/render/emulation."""
import argparse,json,time
import numpy as np
from PIL import Image
from ugee_ai.age import AgeEngine

def main():
    p=argparse.ArgumentParser();p.add_argument("--frames",type=int,default=120);a=p.parse_args()
    if not 10<=a.frames<=10000:p.error("frames must be 10..10000")
    results=[]
    for w,h in [(160,228),(320,240),(640,480)]:
        y,x=np.indices((h,w));pixels=np.empty((h,w,4),dtype=np.uint8)
        pixels[:,:,0]=((x//8+y//8)%8)*30;pixels[:,:,1]=((x//16)%4)*60;pixels[:,:,2]=80;pixels[:,:,3]=255
        img=Image.fromarray(pixels);e=AgeEngine(rom_sha256="0"*64,core="synthetic",scale=2);samples=[]
        try:
            for _ in range(a.frames):
                start=time.perf_counter();out,_=e.process(img,"evolution");samples.append((time.perf_counter()-start)*1000)
            results.append({"input":[w,h],"output":list(out.size),"frames":a.frames,**{f"p{p}_ms":round(float(np.percentile(samples,p)),3) for p in (50,95,99)}})
        finally:e.close()
    print(json.dumps(results,indent=2))

if __name__=="__main__":main()
