/* Test the real SoftFilter API v2 implementation with padded rows and colors. */
#include "../../emuladores/age/cpu/softfilter.h"
#include <assert.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <stdlib.h>
#include <time.h>
static void check(unsigned format, unsigned bpp) {
    const struct softfilter_implementation *f = softfilter_get_implementation(0);
    assert(f->api_version==2 && f->query_input_formats() & format);
    void *ctx=f->create(NULL,format,format,320,274,4,0,NULL);
    assert(ctx && f->query_num_threads(ctx)==1);
    unsigned w,h; f->query_output_size(ctx,&w,&h,3,3); assert(w==6&&h==6);
    unsigned char in[3*16],out[6*32]; memset(in,0,sizeof(in)); memset(out,0xcd,sizeof(out));
    uint32_t red=bpp==2?0xf800:0x00ff0000, blue=bpp==2?0x001f:0x000000ff;
    uint32_t colors[3][3]={{red,red,blue},{red,blue,blue},{blue,blue,blue}};
    for(unsigned y=0;y<3;y++)for(unsigned x=0;x<3;x++)memcpy(in+y*16+x*bpp,&colors[y][x],bpp);
    struct softfilter_work_packet p; f->get_work_packets(ctx,&p,out,32,in,3,3,16); p.work(ctx,p.thread_data);
    uint32_t v=0;memcpy(&v,out+2*32+2*bpp,bpp);assert(v==red);
    for(unsigned y=0;y<6;y++)for(unsigned x=0;x<6;x++){
        v=0;memcpy(&v,out+y*32+x*bpp,bpp);assert(v==red||v==blue);
    }
    for(unsigned y=0;y<6;y++)for(unsigned x=6*bpp;x<32;x++)assert(out[y*32+x]==0xcd);
    f->query_output_size(ctx,&w,&h,1,1);assert(w==2&&h==2);
    memset(out,0xcd,sizeof(out));f->get_work_packets(ctx,&p,out,32,in,1,1,16);p.work(ctx,p.thread_data);
    v=0;memcpy(&v,out+32+bpp,bpp);assert(v==red);
    f->destroy(ctx);
    printf("PASS CPU %s: pitch, edge reconstruction, palette, guard bytes, dynamic dimensions\n",bpp==2?"RGB565":"XRGB8888");
}
int main(void) {
    check(SOFTFILTER_FMT_RGB565,2);check(SOFTFILTER_FMT_XRGB8888,4);
    const struct softfilter_implementation *f=softfilter_get_implementation(0);
    void *ctx=f->create(NULL,2,2,1920,1080,1,0,NULL);unsigned w,h;assert(ctx);
    f->query_output_size(ctx,&w,&h,1920,1080);assert(w==1920&&h==1080);f->destroy(ctx);
    ctx=f->create(NULL,2,2,320,274,1,0,NULL);
    uint32_t *in=calloc(320*274,4),*out=calloc(640*548,4);assert(in && out && ctx);
    for(unsigned i=0;i<320*274;i++)in[i]=(i%129)*0x10101;
    struct softfilter_work_packet p;f->get_work_packets(ctx,&p,out,640*4,in,320,274,320*4);
    clock_t start=clock();for(int i=0;i<120;i++)p.work(ctx,p.thread_data);
    printf("CPU benchmark synthetic 320x274 -> 640x548: %.3f ms/frame (host CPU, not user's PC)\n",
        1000.0*(clock()-start)/CLOCKS_PER_SEC/120.0);
    free(in);free(out);f->destroy(ctx);
    puts("PASS CPU resolution budget");
}
