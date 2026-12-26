/// Índices do estado arquitetural usados pelo backend nativo 6507.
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

/// Posição dos flags no registrador de status do NMOS 6502/6507.
pub(crate) fn flag_bit(name: &str) -> Option<u8> {
    match name {
        "C" => Some(0),
        "Z" => Some(1),
        "I" => Some(2),
        "D" => Some(3),
        "B" => Some(4),
        "V" => Some(6),
        "N" => Some(7),
        _ => None,
    }
}
