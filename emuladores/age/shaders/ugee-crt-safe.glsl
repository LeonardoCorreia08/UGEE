#version 120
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
    gl_FragColor = vec4(enhance(vUV, InputSize, TextureSize, OutputSize), 1.0);
}
#endif
