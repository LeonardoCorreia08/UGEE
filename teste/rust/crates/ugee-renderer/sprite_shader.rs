#[test]
fn shaders_de_compositor_e_sprite_sao_validos_no_naga() {
    let shaders = [
        include_str!("../../../../crates/ugee-renderer/src/shaders/compositor.wgsl"),
        include_str!("../../../../crates/ugee-renderer/src/shaders/sprite.wgsl"),
    ];
    for source in shaders {
        let module = naga::front::wgsl::parse_str(source)
            .expect("shader WGSL precisa ser aceito pelo parser Naga");
        let mut validator = naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::all(),
        );
        validator
            .validate(&module)
            .expect("shader WGSL precisa passar pela validação semântica");
    }
}

#[test]
fn shader_sprite_declara_alpha_composicao_e_atlas() {
    let source = include_str!("../../../../crates/ugee-renderer/src/shaders/sprite.wgsl");
    assert!(source.contains("sprite_atlas"));
    assert!(source.contains("sprite_sampler"));
    assert!(source.contains("textureSample"));
}

#[test]
fn compositor_consumes_os_quatro_parametros_extras_enviados_pelo_rust() {
    let source = include_str!("../../../../crates/ugee-renderer/src/shaders/compositor.wgsl");
    assert!(source.contains("extra: vec4<f32>"));
    assert!(source.contains("effects.extra.x"));
    assert!(source.contains("effects.extra.y"));
    assert!(source.contains("effects.extra.z"));
    assert!(source.contains("effects.extra.w"));
}
