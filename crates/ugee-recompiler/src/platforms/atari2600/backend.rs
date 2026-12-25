/// Índices do estado arquitetural para uso futuro pelo backend 6507.
/// A geração nativa permanece desabilitada até existir semântica de flags e bus.
pub(crate) fn register_index(name: &str) -> Option<u8> {
    match name {
        "A" => Some(0),
        "X" => Some(1),
        "Y" => Some(2),
        "SP" => Some(3),
        "P" => Some(4),
        "PC" => Some(5),
        _ => None,
    }
}
