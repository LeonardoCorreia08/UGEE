use serde_json::json;
use ugee_ai::AiRequest;
use ugee_renderer::VisualProfile;

#[test]
fn protocolo_de_lista_modelos_e_perfis_usa_ids_estaveis() {
    let request = serde_json::to_value(AiRequest::ListModels).expect("request serializável");
    assert_eq!(request["op"], "list_models");
    assert_eq!(VisualProfile::EnhancedHd.id(), "aprimorado_hd");
    assert_eq!(VisualProfile::Evolution.id(), "evolution");
}

#[test]
fn manifesto_de_modelo_pixel_art_tem_metadados_verificaveis() {
    let model = json!({
        "id": "ugee-enduro-pixel-x2",
        "architecture": "ugee_espcn_v1",
        "scale": 2,
        "content_type": "pixel_art",
        "game_scope": "atari2600"
    });
    assert_eq!(model["content_type"], "pixel_art");
    assert_eq!(model["scale"], 2);
}
