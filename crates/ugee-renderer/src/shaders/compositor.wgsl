struct Effects {
    primary: vec4<f32>,   // scanlines, vignette, bloom, gamma
    secondary: vec4<f32>, // brightness, saturation, bloom threshold, dithering
    output_size: vec4<f32>,
    extra: vec4<f32>,     // contrast, sharpness, RGB mask intensity, phosphor intensity
};

@group(0) @binding(0) var frame_texture: texture_2d<f32>;
@group(0) @binding(1) var frame_sampler: sampler;
@group(0) @binding(2) var<uniform> effects: Effects;

struct VertexInput {
    @location(0) position: vec2<f32>,
    @location(1) uv: vec2<f32>,
};

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(input: VertexInput) -> VertexOutput {
    var output: VertexOutput;
    output.position = vec4<f32>(input.position, 0.0, 1.0);
    output.uv = input.uv;
    return output;
}

fn luminance(rgb: vec3<f32>) -> f32 {
    return dot(rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
}

fn noise(pixel: vec2<f32>) -> f32 {
    return fract(sin(dot(pixel, vec2<f32>(12.9898, 78.233))) * 43758.5453) - 0.5;
}

@fragment
fn fs_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let color = textureSample(frame_texture, frame_sampler, input.uv);
    var rgb = color.rgb;
    let source_size = vec2<f32>(textureDimensions(frame_texture, 0));
    let texel = 1.0 / max(source_size, vec2<f32>(1.0));

    let sample_right = textureSample(frame_texture, frame_sampler, input.uv + vec2<f32>( texel.x, 0.0)).rgb;
    let sample_left  = textureSample(frame_texture, frame_sampler, input.uv + vec2<f32>(-texel.x, 0.0)).rgb;
    let sample_down  = textureSample(frame_texture, frame_sampler, input.uv + vec2<f32>(0.0,  texel.y)).rgb;
    let sample_up    = textureSample(frame_texture, frame_sampler, input.uv + vec2<f32>(0.0, -texel.y)).rgb;
    let neighborhood = (sample_right + sample_left + sample_down + sample_up) * 0.25;

    // Nitidez usa o detalhe local, sem alterar a resolução de origem.
    rgb += (rgb - neighborhood) * effects.extra.y;

    // Bloom é independente da nitidez e só adiciona realces acima do limiar.
    let threshold = vec3<f32>(effects.secondary.z);
    let bloom_highlights = max(neighborhood - threshold, vec3<f32>(0.0));
    rgb += bloom_highlights * effects.primary.z;

    // Contraste centrado em 50% para evitar uma simples multiplicação de brilho.
    rgb = (rgb - vec3<f32>(0.5)) * effects.extra.x + vec3<f32>(0.5);

    // Máscara de fósforo RGB: simulação espacial estática; não representa persistência temporal.
    let pixel_phase = u32(floor(input.position.x)) % 3u;
    let mask_strength = clamp(effects.extra.z, 0.0, 1.0);
    let phosphor_strength = clamp(effects.extra.w, 0.0, 1.0);
    let dim = 1.0 - 0.22 * mask_strength;
    var triad = vec3<f32>(1.0, dim, dim);
    if pixel_phase == 1u {
        triad = vec3<f32>(dim, 1.0, dim);
    } else if pixel_phase == 2u {
        triad = vec3<f32>(dim, dim, 1.0);
    }
    rgb *= mix(vec3<f32>(1.0), triad, mask_strength);
    rgb *= mix(vec3<f32>(1.0), triad, phosphor_strength * 0.35);

    // Scanlines em coordenadas de saída; intensidade 0 mantém a imagem limpa.
    let scan = 1.0 - effects.primary.x * (0.5 + 0.5 * sin(input.position.y * 3.14159265));
    rgb *= scan;

    let centered = input.uv * 2.0 - vec2<f32>(1.0);
    let vignette = clamp(1.0 - dot(centered, centered) * 0.28 * effects.primary.y, 0.0, 1.0);
    rgb *= vignette;

    let gray = luminance(rgb);
    rgb = mix(vec3<f32>(gray), rgb, effects.secondary.y);
    rgb *= effects.secondary.x;
    rgb = pow(max(rgb, vec3<f32>(0.0)), vec3<f32>(1.0 / effects.primary.w));
    rgb += noise(input.position.xy) * effects.secondary.w;
    return vec4<f32>(clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0)), color.a);
}
