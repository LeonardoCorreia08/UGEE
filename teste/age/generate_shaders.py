"""Generate standalone presets from one original GPU algorithm. No runtime dependencies."""
from pathlib import Path
ROOT = Path(__file__).resolve().parents[2] / "emuladores/age/shaders"
ALGORITHM = r'''
// UGEE AGE Live v1: confidence-gated spatial reconstruction.
// Frame history only controls confidence; never mixes old colors into current frame.
float distanceRGB(vec3 a, vec3 b) {
    vec3 d = abs(a - b);
    return max(d.r, max(d.g, d.b));
}
vec3 pixel(vec2 p, vec2 size, vec2 texSize) {
    return READ_SOURCE((clamp(p, vec2(0.0), size - vec2(1.0)) + 0.5) / texSize);
}
vec3 reconstruct(vec2 uv, vec2 size, vec2 texSize, vec2 outputSize,
                 float mode, float frame, vec2 historySize, vec2 historyTextureSize) {
    vec2 pos = clamp(uv * texSize, vec2(0.0), size - vec2(0.0001));
    vec2 cell = floor(pos);
    vec2 local = fract(pos) - 0.5;
    vec2 dir = sign(local);
    vec2 scale = outputSize / size;
    vec3 c = pixel(cell, size, texSize);
    vec3 h = pixel(cell + vec2(dir.x, 0.0), size, texSize);
    vec3 v = pixel(cell + vec2(0.0, dir.y), size, texSize);
    vec3 d = pixel(cell + dir, size, texSize);
    // Sharp bilinear: a small transition band near each source pixel edge.
    vec2 w = clamp((abs(local) - 0.5) * max(scale, vec2(1.0)) + 0.5, 0.0, 0.5);
    vec3 hd = mix(mix(c, h, w.x), mix(v, d, w.x), w.y);
    if (mode < 0.5) return hd;
    if (mode < 1.5) {
        // Independent CRT presentation, never fed into AGE.
        float scan = 1.0 - 0.18 * smoothstep(0.10, 0.50, abs(local.y));
        float stripe = mod(floor(uv.x * texSize.x * scale.x), 3.0);
        vec3 mask = stripe < 1.0 ? vec3(1.0, 0.91, 0.91) :
                    stripe < 2.0 ? vec3(0.91, 1.0, 0.91) : vec3(0.91, 0.91, 1.0);
        return c * mix(1.0, scan, smoothstep(1.5, 3.0, scale.y)) * mask;
    }
    // At native resolution/downscaling, avoid inventing detail.
    if (min(scale.x, scale.y) <= 1.01) return c;
    vec3 oh = pixel(cell - vec2(dir.x, 0.0), size, texSize);
    vec3 ov = pixel(cell - vec2(0.0, dir.y), size, texSize);
    float dh = distanceRGB(c, h), dv = distanceRGB(c, v);
    float agreement = distanceRGB(h, v);
    float contrast = max(max(dh, dv), max(distanceRGB(c, oh), distanceRGB(c, ov)));
    // Protect thin lines, isolated points, text-like strokes and flat palette colors.
    float corner = (1.0 - smoothstep(0.045, 0.14, agreement)) *
                   smoothstep(0.05, 0.20, min(dh, dv)) *
                   smoothstep(0.08, 0.24, min(distanceRGB(h, oh), distanceRGB(v, ov))) *
                   (1.0 - smoothstep(0.12, 0.30, max(distanceRGB(c, oh), distanceRGB(c, ov))));
    // Local stability: conservative when the region moves or changes palette.
    // No image accumulation - no trailing/ghost pixels. Size mismatch => spatial only.
    float stable = 1.0;
    if (frame > 1.0 && all(lessThan(abs(historySize - size), vec2(0.5))) &&
        all(greaterThan(historyTextureSize, vec2(0.0)))) {
        vec3 prev = READ_HISTORY((cell + 0.5) / historyTextureSize);
        stable = 1.0 - smoothstep(0.045, 0.25, distanceRGB(c, prev));
    }
    float diag = smoothstep(0.37, 0.82, abs(local.x) + abs(local.y));
    // High confidence diagonal: interpolate toward a color from the original palette.
    vec3 edge = mix(c, (h + v) * 0.5, corner * diag * mix(0.65, 1.0, stable));
    // Smooth low-contrast texture/gradient, preserve crisp high-contrast pixels.
    float detail = (1.0 - smoothstep(0.09, 0.30, contrast)) * 0.82;
    vec3 result = mix(edge, hd, detail);
    // Guardian: output may never exceed the local color envelope (no ringing).
    vec3 lo = min(c, min(min(h, v), min(d, min(oh, ov))));
    vec3 hi = max(c, max(max(h, v), max(d, max(oh, ov))));
    return clamp(result, lo, hi);
}
'''
GLSL = r'''#version 130
#pragma parameter UGEE_MODE "UGEE: HD 0 / CRT 1 / AGE 2" 2.0 0.0 2.0 1.0
#if defined(VERTEX)
in vec4 VertexCoord;
in vec2 TexCoord;
uniform mat4 MVPMatrix;
out vec2 vUV;
void main() { gl_Position = MVPMatrix * VertexCoord; vUV = TexCoord; }
#elif defined(FRAGMENT)
in vec2 vUV;
out vec4 FragColor;
uniform sampler2D Texture;
uniform sampler2D PrevTexture;
uniform vec2 InputSize;
uniform vec2 TextureSize;
uniform vec2 OutputSize;
uniform vec2 PrevInputSize;
uniform vec2 PrevTextureSize;
uniform int FrameCount;
uniform float UGEE_MODE;
#define READ_SOURCE(uv) texture(Texture, uv).rgb
#define READ_HISTORY(uv) texture(PrevTexture, uv).rgb
''' + ALGORITHM + r'''
void main() {
    FragColor = vec4(reconstruct(vUV, InputSize, TextureSize, OutputSize,
        UGEE_MODE, float(FrameCount), PrevInputSize, PrevTextureSize), 1.0);
}
#endif
'''
SLANG = r'''#version 450
#pragma parameter UGEE_MODE "UGEE: HD 0 / CRT 1 / AGE 2" 2.0 0.0 2.0 1.0
layout(push_constant) uniform Push {
    vec4 SourceSize;
    vec4 OutputSize;
    vec4 OriginalHistorySize1;
    float UGEE_MODE;
    uint FrameCount;
} params;
#pragma stage vertex
layout(location = 0) in vec4 Position;
layout(location = 1) in vec2 TexCoord;
layout(location = 0) out vec2 vUV;
layout(set = 0, binding = 0, std140) uniform UBO { mat4 MVP; } global;
void main() { gl_Position = global.MVP * Position; vUV = TexCoord; }
#pragma stage fragment
layout(location = 0) in vec2 vUV;
layout(location = 0) out vec4 FragColor;
layout(set = 0, binding = 1) uniform sampler2D Source;
layout(set = 0, binding = 2) uniform sampler2D OriginalHistory1;
#define READ_SOURCE(uv) texture(Source, uv).rgb
#define READ_HISTORY(uv) texture(OriginalHistory1, uv).rgb
''' + ALGORITHM + r'''
void main() {
    FragColor = vec4(reconstruct(vUV, params.SourceSize.xy, params.SourceSize.xy,
        params.OutputSize.xy, params.UGEE_MODE, float(params.FrameCount),
        params.OriginalHistorySize1.xy, params.OriginalHistorySize1.xy), 1.0);
}
'''
# Compatibility-first AGE: no previous frame, no output framebuffer, no dynamic
# mode branch, no extra sampler. The final pass goes straight to the viewport.
SAFE_ALGORITHM = r''' 
float distanceRGB(vec3 a, vec3 b) {
    vec3 d = abs(a - b);
    return max(d.r, max(d.g, d.b));
}
vec3 pixel(vec2 p, vec2 size, vec2 texSize) {
    return READ_SOURCE((clamp(p, vec2(0.0), size - vec2(1.0)) + 0.5) / texSize);
}
vec3 enhance(vec2 uv, vec2 size, vec2 texSize, vec2 outputSize) {
    // Invalid/absent geometry must never turn good source video into black.
    if (min(size.x,size.y) < 1.0 || min(texSize.x,texSize.y) < 1.0 ||
        size.x > texSize.x || size.y > texSize.y)
        return READ_SOURCE(uv);
    vec2 pos = clamp(uv * texSize, vec2(0.0), size - vec2(0.0001));
    vec2 cell = floor(pos);
    vec2 local = fract(pos) - 0.5;
    vec2 dir = sign(local);
    vec2 scale = max(outputSize, size) / size;
    vec3 c = pixel(cell, size, texSize);
    if (min(scale.x, scale.y) <= 1.01) return c;
    vec3 h = pixel(cell + vec2(dir.x, 0.0), size, texSize);
    vec3 v = pixel(cell + vec2(0.0, dir.y), size, texSize);
    vec3 d = pixel(cell + dir, size, texSize);
    vec3 oh = pixel(cell - vec2(dir.x, 0.0), size, texSize);
    vec3 ov = pixel(cell - vec2(0.0, dir.y), size, texSize);
    float dh = distanceRGB(c, h), dv = distanceRGB(c, v);
    float agreement = distanceRGB(h, v);
    float contrast = max(max(dh, dv), max(distanceRGB(c, oh), distanceRGB(c, ov)));
    float corner = (1.0 - smoothstep(0.045, 0.14, agreement)) *
                   smoothstep(0.05, 0.20, min(dh, dv)) *
                   smoothstep(0.08, 0.24, min(distanceRGB(h, oh), distanceRGB(v, ov))) *
                   (1.0 - smoothstep(0.12, 0.30, max(distanceRGB(c, oh), distanceRGB(c, ov))));
    float diag = smoothstep(0.37, 0.82, abs(local.x) + abs(local.y));
    vec3 edge = mix(c, (h + v) * 0.5, corner * diag * 0.8);
    vec2 w = clamp((abs(local) - 0.5) * max(scale, vec2(1.0)) + 0.5, 0.0, 0.5);
    vec3 hd = mix(mix(c, h, w.x), mix(v, d, w.x), w.y);
    float detail = (1.0 - smoothstep(0.09, 0.30, contrast)) * 0.82;
    vec3 lo = min(c, min(min(h, v), min(d, min(oh, ov))));
    vec3 hi = max(c, max(max(h, v), max(d, max(oh, ov))));
    return clamp(mix(edge, hd, detail), lo, hi);
}
'''
SAFE_GLSL = r'''#version 120
#if defined(VERTEX)
attribute vec4 VertexCoord;
attribute vec2 TexCoord;
uniform mat4 MVPMatrix;
varying vec2 vUV;
void main() { gl_Position = MVPMatrix * VertexCoord; vUV = TexCoord; }
#elif defined(FRAGMENT)
varying vec2 vUV;
uniform sampler2D Texture;
uniform vec2 InputSize;
uniform vec2 TextureSize;
uniform vec2 OutputSize;
#define READ_SOURCE(uv) texture2D(Texture, uv).rgb
''' + SAFE_ALGORITHM + r'''
void main() {
    gl_FragColor = vec4(enhance(vUV, InputSize, TextureSize, OutputSize), 1.0);
}
#endif
'''
SAFE_SLANG = r'''#version 450
layout(push_constant) uniform Push {
    vec4 SourceSize;
    vec4 OutputSize;
} params;
#pragma stage vertex
layout(location = 0) in vec4 Position;
layout(location = 1) in vec2 TexCoord;
layout(location = 0) out vec2 vUV;
layout(set = 0, binding = 0, std140) uniform UBO { mat4 MVP; } global;
void main() { gl_Position = global.MVP * Position; vUV = TexCoord; }
#pragma stage fragment
layout(location = 0) in vec2 vUV;
layout(location = 0) out vec4 FragColor;
layout(set = 0, binding = 1) uniform sampler2D Source;
#define READ_SOURCE(uv) texture(Source, uv).rgb
''' + SAFE_ALGORITHM + r'''
void main() {
    FragColor = vec4(enhance(vUV, params.SourceSize.xy, params.SourceSize.xy,
                             params.OutputSize.xy), 1.0);
}
'''
# HD and CRT use separate, history-free direct-to-viewport passes.
# A missing size uniform is not a reason to discard the source frame.
PRESENTATION_PREFIX = r"""
vec3 pixel(vec2 p, vec2 size, vec2 texSize) {
    return READ_SOURCE((clamp(p, vec2(0.0), size - vec2(1.0)) + 0.5) / texSize);
}
vec3 enhance(vec2 uv, vec2 size, vec2 texSize, vec2 outputSize) {
    if (min(size.x,size.y) < 1.0 || min(texSize.x,texSize.y) < 1.0 ||
        size.x > texSize.x || size.y > texSize.y ||
        min(outputSize.x,outputSize.y) < 1.0)
        return READ_SOURCE(uv);
    vec2 pos = clamp(uv * texSize, vec2(0.0), size - vec2(0.0001));
    vec2 cell = floor(pos);
    vec2 local = fract(pos) - 0.5;
    vec2 scale = outputSize / size;
    vec3 c = pixel(cell, size, texSize);
    if (min(scale.x, scale.y) <= 1.01) return c;
"""
HD_ALGORITHM = PRESENTATION_PREFIX + r"""
    vec2 dir = sign(local);
    vec3 h = pixel(cell + vec2(dir.x, 0.0), size, texSize);
    vec3 v = pixel(cell + vec2(0.0, dir.y), size, texSize);
    vec3 d = pixel(cell + dir, size, texSize);
    vec2 w = clamp((abs(local) - 0.5) * min(max(scale, vec2(1.0)), vec2(2.0)) + 0.5, 0.0, 0.5);
    return mix(mix(c, h, w.x), mix(v, d, w.x), w.y);
}
"""
CRT_ALGORITHM = PRESENTATION_PREFIX + r"""
    float scan = 1.0 - 0.18 * smoothstep(0.10, 0.50, abs(local.y));
    float stripe = mod(floor(pos.x * scale.x), 3.0);
    vec3 mask = stripe < 1.0 ? vec3(1.0, 0.91, 0.91) :
                stripe < 2.0 ? vec3(0.91, 1.0, 0.91) : vec3(0.91, 0.91, 1.0);
    return c * mix(1.0, scan, smoothstep(1.5, 3.0, scale.y)) * mask;
}
"""
def generated():
    yield "ugee-live.glsl", GLSL
    yield "ugee-live.slang", SLANG
    yield "ugee-age-safe.glsl", SAFE_GLSL
    yield "ugee-age-safe.slang", SAFE_SLANG
    for name, algorithm in (("hd", HD_ALGORITHM), ("crt", CRT_ALGORITHM)):
        yield f"ugee-{name}-safe.glsl", SAFE_GLSL.replace(SAFE_ALGORITHM, algorithm)
        yield f"ugee-{name}-safe.slang", SAFE_SLANG.replace(SAFE_ALGORITHM, algorithm)
    for ext in ("glsl", "slang"):
        yield f"ugee-evolution.{ext}p", f'''# UGEE AGE direct viewport compatibility pass
shaders = "1"
shader0 = "ugee-age-safe.{ext}"
filter_linear0 = "false"
wrap_mode0 = "clamp_to_edge"
'''
        for name in ("hd", "crt"):
            yield f"ugee-{name}.{ext}p", f'''# UGEE {name} - direct viewport compatibility pass
shaders = "1"
shader0 = "ugee-{name}-safe.{ext}"
filter_linear0 = "false"
wrap_mode0 = "clamp_to_edge"
'''
if __name__ == "__main__":
    import sys
    ROOT.mkdir(parents=True, exist_ok=True)
    for name, content in generated():
        path = ROOT / name
        if "--check" in sys.argv:
            assert path.read_text(encoding="utf-8") == content, name
        else:
            path.write_text(content, encoding="utf-8")
