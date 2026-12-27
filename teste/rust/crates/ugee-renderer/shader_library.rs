use ugee_renderer::{ShaderLibrary, ShaderSourceKind};

#[test]
fn shader_principal_expoe_entry_points_wgsl() {
    let source = ShaderLibrary::source(ShaderSourceKind::FrameCompositor);
    assert!(source.contains("@vertex"));
    assert!(source.contains("fn vs_main"));
    assert!(source.contains("@fragment"));
    assert!(source.contains("fn fs_main"));
}

#[test]
fn shader_contem_filtros_e_efeitos_do_bloco() {
    let source = ShaderLibrary::source(ShaderSourceKind::FrameCompositor);
    assert!(source.contains("scan"));
    assert!(source.contains("vignette"));
    assert!(source.contains("bloom"));
    assert!(source.contains("gamma"));
    assert!(source.contains("dithering") || source.contains("noise"));
    assert!(source.contains("RGB mask") || source.contains("rgb_mask"));
    assert!(source.contains("sharpness"));
    assert!(source.contains("phosphor"));
}

#[test]
fn shader_wgsl_e_sintaticamente_valido() {
    let source = ShaderLibrary::source(ShaderSourceKind::FrameCompositor);
    let module = naga::front::wgsl::parse_str(source)
        .expect("o shader WGSL precisa ser aceito pelo parser Naga");
    let mut validator = naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    );
    validator
        .validate(&module)
        .expect("o shader WGSL precisa passar pela validação semântica");
}
