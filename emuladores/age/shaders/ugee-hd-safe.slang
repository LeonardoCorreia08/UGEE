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

    vec2 dir = sign(local);
    vec3 h = pixel(cell + vec2(dir.x, 0.0), size, texSize);
    vec3 v = pixel(cell + vec2(0.0, dir.y), size, texSize);
    vec3 d = pixel(cell + dir, size, texSize);
    vec2 w = clamp((abs(local) - 0.5) * min(max(scale, vec2(1.0)), vec2(2.0)) + 0.5, 0.0, 0.5);
    return mix(mix(c, h, w.x), mix(v, d, w.x), w.y);
}

void main() {
    FragColor = vec4(enhance(vUV, params.SourceSize.xy, params.SourceSize.xy,
                             params.OutputSize.xy), 1.0);
}
