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

    vec2 dir = sign(local);
    vec3 h = pixel(cell + vec2(dir.x, 0.0), size, texSize);
    vec3 v = pixel(cell + vec2(0.0, dir.y), size, texSize);
    vec3 d = pixel(cell + dir, size, texSize);
    vec2 w = clamp((abs(local) - 0.5) * min(max(scale, vec2(1.0)), vec2(2.0)) + 0.5, 0.0, 0.5);
    return mix(mix(c, h, w.x), mix(v, d, w.x), w.y);
}

void main() {
    gl_FragColor = vec4(enhance(vUV, InputSize, TextureSize, OutputSize), 1.0);
}
#endif
