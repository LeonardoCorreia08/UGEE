/* SPDX-License-Identifier: GPL-3.0-or-later
 * UGEE AGE CPU: original implementation of local edge-directed 2x scaling.
 * Libretro SoftFilter API v2. No ROMs, neural weights or external dependencies.
 */
#include "softfilter.h"
#include <stdlib.h>
#include <string.h>
#ifdef _WIN32
#define EXPORT __declspec(dllexport)
#else
#define EXPORT __attribute__((visibility("default")))
#endif

struct age_cpu {
    unsigned format, factor, width, height;
    size_t input_stride, output_stride;
    const unsigned char *input;
    unsigned char *output;
};
static unsigned input_formats(void) { return SOFTFILTER_FMT_RGB565 | SOFTFILTER_FMT_XRGB8888; }
static unsigned output_formats(unsigned format) { return format & input_formats(); }
static void *create(const struct softfilter_config *config,
        unsigned in_fmt, unsigned out_fmt, unsigned max_width, unsigned max_height,
        unsigned threads, softfilter_simd_mask_t simd, void *userdata) {
    struct age_cpu *f;
    (void)config; (void)simd; (void)userdata;
    if (!threads || !max_width || !max_height || in_fmt != out_fmt ||
        !(in_fmt == SOFTFILTER_FMT_RGB565 || in_fmt == SOFTFILTER_FMT_XRGB8888)) return NULL;
    f = (struct age_cpu *)calloc(1, sizeof(*f));
    if (!f) return NULL;
    f->format = in_fmt;
    /* Bound CPU and texture cost for high-resolution software cores. */
    f->factor = max_width <= 1024 && max_height <= 1024 ? 2 : 1;
    return f;
}
static void destroy(void *p) { free(p); }
static unsigned num_threads(void *p) { (void)p; return 1; }
static void size(void *p, unsigned *ow, unsigned *oh, unsigned w, unsigned h) {
    const struct age_cpu *f = (const struct age_cpu *)p;
    *ow = w * f->factor; *oh = h * f->factor;
}
static uint32_t load_pixel(const struct age_cpu *f, unsigned x, unsigned y, unsigned bpp) {
    const unsigned char *p = f->input + (size_t)y * f->input_stride + (size_t)x * bpp;
    uint32_t v = 0;
    memcpy(&v, p, bpp);
    return v;
}
static void store_pixel(struct age_cpu *f, unsigned x, unsigned y, unsigned bpp, uint32_t v) {
    unsigned char *p = f->output + (size_t)y * f->output_stride + (size_t)x * bpp;
    memcpy(p, &v, bpp);
}
static void process(void *data, void *thread_data) {
    struct age_cpu *f = (struct age_cpu *)data;
    unsigned x, y, bpp = f->format == SOFTFILTER_FMT_RGB565 ? 2 : 4;
    const uint32_t mask = bpp == 2 ? 0xffffu : 0xffffffu;
    (void)thread_data;
    if (!f->width || !f->height || !f->input || !f->output ||
        f->input_stride < (size_t)f->width*bpp ||
        f->output_stride < (size_t)f->width*f->factor*bpp) return;
    if (f->factor == 1) {
        for (y=0; y<f->height; y++) memcpy(f->output+(size_t)y*f->output_stride,
                f->input+(size_t)y*f->input_stride,(size_t)f->width*bpp);
        return;
    }
    for (y=0; y<f->height; y++) {
        for (x=0; x<f->width; x++) {
            uint32_t c=load_pixel(f,x,y,bpp);
            uint32_t l=load_pixel(f,x?x-1:x,y,bpp), r=load_pixel(f,x+1<f->width?x+1:x,y,bpp);
            uint32_t u=load_pixel(f,x,y?y-1:y,bpp), d=load_pixel(f,x,y+1<f->height?y+1:y,bpp);
            uint32_t a=c,b=c,e=c,g=c;
            /* Only reconstruct a corner if adjacent colors agree and the
               opposite directions disagree. Flat areas and isolated lines
               remain identical; output colors come from the original palette. */
            if ((u&mask)!=(d&mask) && (l&mask)!=(r&mask)) {
                if ((l&mask)==(u&mask)) a=l;
                if ((u&mask)==(r&mask)) b=r;
                if ((l&mask)==(d&mask)) e=l;
                if ((d&mask)==(r&mask)) g=r;
            }
            store_pixel(f,2*x,2*y,bpp,a); store_pixel(f,2*x+1,2*y,bpp,b);
            store_pixel(f,2*x,2*y+1,bpp,e); store_pixel(f,2*x+1,2*y+1,bpp,g);
        }
    }
}
static void packets(void *data, struct softfilter_work_packet *p, void *output,
        size_t output_stride, const void *input, unsigned w, unsigned h, size_t input_stride) {
    struct age_cpu *f=(struct age_cpu *)data;
    f->output=(unsigned char *)output; f->input=(const unsigned char *)input;
    f->output_stride=output_stride; f->input_stride=input_stride; f->width=w; f->height=h;
    p[0].work=process; p[0].thread_data=NULL;
}
static const struct softfilter_implementation implementation = {
    input_formats, output_formats, create, destroy, num_threads, size, packets,
    SOFTFILTER_API_VERSION, "UGEE AGE CPU", "ugee_age_cpu"
};
EXPORT const struct softfilter_implementation *softfilter_get_implementation(softfilter_simd_mask_t simd) {
    (void)simd; return &implementation;
}
