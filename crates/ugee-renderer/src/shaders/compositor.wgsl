struct Effects {
    primary: vec4<f32>,   // scanlines, vignette, bloom, gamma
    secondary: vec4<f32>, // brightness, saturation, bloom threshold, dithering
    output_size: vec4<f32>,
    extra: vec4<f32>,     // contrast, sharpness, RGB mask, phosphor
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

    let left = textureSample(frame_texture, frame_sampler, input.uv + vec2<f32>(-texel.x, 0.0)).rgb;
    let right = textureSample(frame_texture, frame_sampler, input.uv + vec2<f32>(texel.x, 0.0)).rgb;
    let up = textureSample(frame_texture, frame_sampler, input.uv + vec2<f32>(0.0, -texel.y)).rgb;
    let down = textureSample(frame_texture, frame_sampler, input.uv + vec2<f32>(0.0, texel.y)).rgb;
    let local_average = (left + right + up + down) * 0.25;

    // Nitidez controlada para HD; valor zero preserva a amostra original.
    rgb = clamp(rgb + (rgb - local_average) * effects.extra.y, vec3<f32>(0.0), vec3<f32>(1.0));

    // Bloom suave: realces são adicionados sem substituir o frame original.
    let bloom_highlights = max(local_average - vec3<f32>(effects.secondary.z), vec3<f32>(0.0));
    rgb += bloom_highlights * effects.primary.z;

    // Scanlines e vinheta para CRT.
    let scan = 1.0 - effects.primary.x * (0.5 + 0.5 * sin(input.position.y * 3.14159265));
    rgb *= scan;
    let centered = input.uv * 2.0 - vec2<f32>(1.0);
    let vignette = clamp(1.0 - dot(centered, centered) * 0.28 * effects.primary.y, 0.0, 1.0);
    rgb *= vignette;

    let gray = luminance(rgb);
    rgb = mix(vec3<f32>(gray), rgb, effects.secondary.y);
    rgb = (rgb - vec3<f32>(0.5)) * effects.extra.x + vec3<f32>(0.5);
    rgb *= effects.secondary.x;

    // RGB mask (máscara em tríades verticais) torna o perfil CRT visualmente verificável.
    let triad = u32(floor(input.position.x)) % 3u;
    var mask = vec3<f32>(1.0, 0.76, 0.76);
    if triad == 1u {
        mask = vec3<f32>(0.76, 1.0, 0.76);
    } else if triad == 2u {
        mask = vec3<f32>(0.76, 0.76, 1.0);
    }
    rgb *= mix(vec3<f32>(1.0), mask, effects.extra.z);

    // Leve tonalidade de fósforo para aproximar a resposta de tubos CRT.
    let phosphor_tint = vec3<f32>(1.0 + 0.025 * effects.extra.w, 1.0, 1.0 - 0.018 * effects.extra.w);
    rgb *= phosphor_tint;

    rgb = pow(max(rgb, vec3<f32>(0.0)), vec3<f32>(1.0 / effects.primary.w));
    rgb += noise(input.position.xy) * effects.secondary.w;
    return vec4<f32>(clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0)), color.a);
}
