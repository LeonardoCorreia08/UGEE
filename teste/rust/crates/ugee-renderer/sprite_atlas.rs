use ugee_renderer::{SpriteAtlasError, SpriteAtlasManifest};

fn valid_manifest() -> &'static str {
    r#"{
      "format":"ugee-sprite-atlas",
      "formatVersion":1,
      "texture":"assets/atlas.png",
      "textureSha256":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
      "width":64,
      "height":32,
      "sprites":[
        {
          "id":"car","source":"car.png","x":2,"y":2,"width":16,"height":12,
          "pivotX":0.5,"pivotY":1.0,
          "sourceSha256":"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"
        },
        {
          "id":"tree","source":"tree.png","x":22,"y":2,"width":20,"height":24,
          "pivotX":0.5,"pivotY":1.0
        }
      ]
    }"#
}

#[test]
fn carrega_e_consulta_sprite_por_id_sem_diferenciar_maiusculas() {
    let atlas = SpriteAtlasManifest::from_json_str(valid_manifest()).unwrap();
    assert_eq!(atlas.width, 64);
    assert_eq!(atlas.sprites.len(), 2);
    assert_eq!(atlas.sprite("CAR").unwrap().id, "car");
    assert!(atlas.sprite("missing").is_none());
}

#[test]
fn calcula_uv_normalizada_com_origem_no_topo() {
    let atlas = SpriteAtlasManifest::from_json_str(valid_manifest()).unwrap();
    let uv = atlas
        .sprite("car")
        .unwrap()
        .uv_rect(atlas.width, atlas.height)
        .unwrap();
    assert_eq!(uv, [2.5 / 64.0, 2.5 / 32.0, 17.5 / 64.0, 13.5 / 32.0]);
}

#[test]
fn rejeita_sprite_fora_da_atlas() {
    let invalid = valid_manifest().replace("\"x\":22", "\"x\":60");
    let error = SpriteAtlasManifest::from_json_str(&invalid).unwrap_err();
    assert!(matches!(error, SpriteAtlasError::InvalidManifest(_)));
}

#[test]
fn rejeita_caminho_com_travessia_de_diretorio() {
    let invalid = valid_manifest().replace("assets/atlas.png", "../../fora.png");
    let error = SpriteAtlasManifest::from_json_str(&invalid).unwrap_err();
    assert!(matches!(error, SpriteAtlasError::InvalidManifest(_)));
}

#[test]
fn rejeita_sprites_sobrepostos() {
    let invalid = valid_manifest().replace("\"x\":22", "\"x\":12");
    let error = SpriteAtlasManifest::from_json_str(&invalid).unwrap_err();
    assert!(error.to_string().contains("se sobrepõem"));
}

#[test]
fn rejeita_pivo_e_hash_invalidos() {
    let invalid_pivot = valid_manifest().replace("\"pivotX\":0.5", "\"pivotX\":1.5");
    assert!(SpriteAtlasManifest::from_json_str(&invalid_pivot).is_err());
    let invalid_hash = valid_manifest().replace(
        "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
        "xyz",
    );
    assert!(SpriteAtlasManifest::from_json_str(&invalid_hash).is_err());
}

#[test]
fn detecta_divergencia_entre_manifesto_e_textura() {
    let atlas = SpriteAtlasManifest::from_json_str(valid_manifest()).unwrap();
    assert!(atlas.validate_texture_dimensions(64, 32).is_ok());
    assert!(atlas.validate_texture_dimensions(32, 64).is_err());
}

#[test]
fn resolve_frames_de_animacao_por_indice_e_ordena_a_sequencia() {
    let json = r#"{
      "format":"ugee-sprite-atlas",
      "formatVersion":1,
      "texture":"assets/atlas.png",
      "width":64,
      "height":32,
      "sprites":[
        {
          "id":"run_0002","animation":"run","frameIndex":2,"x":2,"y":2,
          "width":8,"height":8,"pivotX":0.5,"pivotY":1.0
        },
        {
          "id":"run_0000","animation":"run","frameIndex":0,"x":14,"y":2,
          "width":8,"height":8,"pivotX":0.5,"pivotY":1.0
        },
        {
          "id":"run_0001","animation":"run","frameIndex":1,"x":26,"y":2,
          "width":8,"height":8,"pivotX":0.5,"pivotY":1.0
        }
      ]
    }"#;
    let atlas = SpriteAtlasManifest::from_json_str(json).unwrap();
    let frames = atlas.animation_frames("RUN");
    assert_eq!(
        frames
            .iter()
            .map(|frame| frame.frame_index.unwrap())
            .collect::<Vec<_>>(),
        [0, 1, 2]
    );
    assert_eq!(atlas.animation_frame("run", 1).unwrap().id, "run_0001");
    assert!(atlas.animation_frame("run", 3).is_none());
}

#[test]
fn rejeita_indice_duplicado_na_mesma_animacao() {
    let json = r#"{
      "format":"ugee-sprite-atlas",
      "formatVersion":1,
      "texture":"assets/atlas.png",
      "width":64,
      "height":32,
      "sprites":[
        {
          "id":"run_a","animation":"run","frameIndex":0,"x":2,"y":2,
          "width":8,"height":8,"pivotX":0.5,"pivotY":1.0
        },
        {
          "id":"run_b","animation":"run","frameIndex":0,"x":14,"y":2,
          "width":8,"height":8,"pivotX":0.5,"pivotY":1.0
        }
      ]
    }"#;
    let error = SpriteAtlasManifest::from_json_str(json).unwrap_err();
    assert!(error.to_string().contains("frameIndex duplicado"));
}
