use ugee_renderer::{ScaleMode, TextureFilter, VisualProfile};

#[test]
fn existem_exatamente_quatro_perfis_visuais() {
    assert_eq!(VisualProfile::ALL.len(), 4);
    assert_eq!(
        VisualProfile::ALL.map(VisualProfile::id),
        ["original", "aprimorado_hd", "crt_classic", "evolution"]
    );
}

#[test]
fn original_preserva_pixel_art_e_escala_inteira() {
    let preset = VisualProfile::Original.preset();
    assert_eq!(preset.texture_filter, TextureFilter::Nearest);
    assert_eq!(preset.scale_mode, ScaleMode::Integer);
    assert!(preset.preserve_pixel_art);
    assert!(!preset.requires_game_assets);
    assert_eq!(preset.post_process.scanline_intensity, 0.0);
}

#[test]
fn aprimorado_hd_recomenda_super_resolucao_e_mantem_pixel_art() {
    let preset = VisualProfile::EnhancedHd.preset();
    assert_eq!(preset.recommended_ai_scale, Some(2));
    assert_eq!(preset.texture_filter, TextureFilter::Nearest);
    assert_eq!(preset.scale_mode, ScaleMode::Fit);
    assert!(preset.preserve_pixel_art);
    assert!(!preset.requires_game_assets);
    assert!(preset.post_process.sharpness > 0.0);
    assert!(preset.post_process.contrast > 1.0);
}

#[test]
fn crt_classico_tem_efeitos_visiveis_e_mascara_rgb() {
    let effects = VisualProfile::CrtClassic.preset().post_process;
    assert!(effects.scanline_intensity >= 0.5);
    assert!(effects.rgb_mask_intensity >= 0.25);
    assert!(effects.vignette_intensity > 0.0);
    assert!(effects.phosphor_intensity > 0.0);
}

#[test]
fn evolucao_exige_assets_especificos_do_jogo() {
    let preset = VisualProfile::Evolution.preset();
    assert!(preset.requires_game_assets);
    assert!(!preset.preserve_pixel_art);
    assert_eq!(preset.recommended_ai_scale, None);
}

#[test]
fn ids_de_perfil_sao_estaveis_e_aceitam_aliases() {
    assert_eq!(
        VisualProfile::from_id("aprimorado_hd"),
        Some(VisualProfile::EnhancedHd)
    );
    assert_eq!(
        VisualProfile::from_id("crt"),
        Some(VisualProfile::CrtClassic)
    );
    assert_eq!(
        VisualProfile::from_id("evolucao"),
        Some(VisualProfile::Evolution)
    );
    assert_eq!(VisualProfile::from_id("not-a-profile"), None);
}
