#version 450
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

void main() {
    FragColor = vec4(enhance(vUV, params.SourceSize.xy, params.SourceSize.xy,
                             params.OutputSize.xy), 1.0);
}
