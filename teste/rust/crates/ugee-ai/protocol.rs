use ugee_ai::AiRequest;

#[test]
fn diagnostics_request_uses_json_lines_contract() {
    let value = serde_json::to_value(AiRequest::Diagnostics).expect("request serializável");
    assert_eq!(
        value.get("op").and_then(|value| value.as_str()),
        Some("diagnostics")
    );
}

#[test]
fn upscale_request_contains_explicit_model_and_frame_metadata() {
    let request = AiRequest::Upscale {
        input_path: "in.rgba".into(),
        output_path: "out.rgba".into(),
        width: 320,
        height: 240,
        scale: 2,
        model_id: "baseline:bicubic".into(),
        preserve_pixel_art: false,
        tile_size: 128,
        device: "auto".into(),
    };
    let value = serde_json::to_value(request).expect("request serializável");
    assert_eq!(value["op"], "upscale");
    assert_eq!(value["width"], 320);
    assert_eq!(value["scale"], 2);
    assert_eq!(value["model_id"], "baseline:bicubic");
}
