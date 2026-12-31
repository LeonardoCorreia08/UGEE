#version 450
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

void main() {
    FragColor = vec4(reconstruct(vUV, params.SourceSize.xy, params.SourceSize.xy,
        params.OutputSize.xy, params.UGEE_MODE, float(params.FrameCount),
        params.OriginalHistorySize1.xy, params.OriginalHistorySize1.xy), 1.0);
}
