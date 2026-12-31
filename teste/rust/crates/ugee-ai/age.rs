use ugee_ai::{AiRequest, SoftwarePixelFormat, decode_software_frame};
#[test]
fn software_frames_decode_padding_and_duplicates() {
    let mut data = Vec::new();
    data.extend_from_slice(&0xf800u16.to_ne_bytes());
    data.extend_from_slice(&0x07e0u16.to_ne_bytes());
    data.extend_from_slice(&[0, 0, 0, 0]);
    let frame = decode_software_frame(Some(&data), 2, 1, 8, SoftwarePixelFormat::Rgb565)
        .unwrap()
        .unwrap();
    assert_eq!(frame.pixels(), &[255, 0, 0, 255, 0, 255, 0, 255]);
    assert!(
        decode_software_frame(None, 2, 1, 8, SoftwarePixelFormat::Rgb565)
            .unwrap()
            .is_none()
    );
    assert!(decode_software_frame(Some(&data), 2, 2, 8, SoftwarePixelFormat::Rgb565).is_err());
    let rgb = 0x00112233u32.to_ne_bytes();
    assert_eq!(
        decode_software_frame(Some(&rgb), 1, 1, 4, SoftwarePixelFormat::Xrgb8888)
            .unwrap()
            .unwrap()
            .pixels(),
        &[17, 34, 51, 255]
    );
}
#[test]
fn age_request_uses_json_lines() {
    let req = AiRequest::AgeFrame {
        input_path: "in".into(),
        output_path: "out".into(),
        width: 2,
        height: 1,
        profile: "evolution".into(),
    };
    let value = serde_json::to_value(req).unwrap();
    assert_eq!(value["op"], "age_frame");
    assert_eq!(value["profile"], "evolution");
}
