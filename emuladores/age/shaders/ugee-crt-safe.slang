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

    float scan = 1.0 - 0.18 * smoothstep(0.10, 0.50, abs(local.y));
    float stripe = mod(floor(pos.x * scale.x), 3.0);
    vec3 mask = stripe < 1.0 ? vec3(1.0, 0.91, 0.91) :
                stripe < 2.0 ? vec3(0.91, 1.0, 0.91) : vec3(0.91, 0.91, 1.0);
    return c * mix(1.0, scan, smoothstep(1.5, 3.0, scale.y)) * mask;
}

void main() {
    FragColor = vec4(enhance(vUV, params.SourceSize.xy, params.SourceSize.xy,
                             params.OutputSize.xy), 1.0);
}
