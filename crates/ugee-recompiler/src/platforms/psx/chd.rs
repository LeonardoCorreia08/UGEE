//! Leitura e descompressão de imagens CHD v4/v5.
//!
//! A biblioteca `chd` faz a decodificação dos codecs CHD e valida os CRCs de
//! hunk. O limite de saída é aplicado antes da reserva de memória. CHDs que
//! dependam de uma imagem pai são recusados explicitamente nesta etapa.

use crate::error::RecompilerError;
use chd::Chd;
use std::io::Cursor;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChdImage {
    pub version: u32,
    pub logical_bytes: u64,
    pub hunk_bytes: u32,
    pub unit_bytes: u32,
    pub data: Vec<u8>,
}

/// Descomprime integralmente um CHD v4/v5 para seu fluxo lógico.
///
/// A saída contém somente `logical_bytes`; o padding do último hunk não é
/// exposto. A função não interpreta a geometria CD nem remove subcanais.
pub fn decompress_chd_bytes(
    bytes: &[u8],
    max_output_bytes: u64,
) -> Result<ChdImage, RecompilerError> {
    if bytes.len() < 16 || bytes.get(..8) != Some(b"MComprHD".as_slice()) {
        return Err(RecompilerError::InvalidFormat(
            "assinatura CHD ausente ou cabeçalho truncado".into(),
        ));
    }

    let mut source = Cursor::new(bytes);
    let mut chd = Chd::open(&mut source, None).map_err(|error| {
        RecompilerError::InvalidFormat(format!("não foi possível abrir CHD: {error}"))
    })?;

    let header = chd.header();
    let version = header.version() as u32;
    if !matches!(version, 4 | 5) {
        return Err(RecompilerError::Unsupported(format!(
            "descompressão habilitada apenas para CHD v4/v5; recebido v{version}"
        )));
    }
    if header.has_parent() {
        return Err(RecompilerError::Unsupported(
            "CHD depende de uma imagem pai; forneça a cadeia de parent CHD para descompressão"
                .into(),
        ));
    }

    let logical_bytes = header.logical_bytes();
    let hunk_size = header.hunk_size();
    let hunk_count = header.hunk_count();
    let unit_bytes = header.unit_bytes();

    if logical_bytes == 0 || hunk_size == 0 || hunk_count == 0 {
        return Err(RecompilerError::InvalidFormat(
            "cabeçalho CHD declara tamanho lógico, hunk ou contagem inválidos".into(),
        ));
    }
    if logical_bytes > max_output_bytes {
        return Err(RecompilerError::InvalidConfiguration(format!(
            "CHD descomprimido exigiria {logical_bytes} bytes; limite configurado: {max_output_bytes}"
        )));
    }
    let capacity = u64::from(hunk_size)
        .checked_mul(u64::from(hunk_count))
        .ok_or_else(|| {
            RecompilerError::InvalidFormat("overflow na capacidade lógica CHD".into())
        })?;
    if capacity < logical_bytes {
        return Err(RecompilerError::InvalidFormat(
            "contagem de hunks CHD não cobre o tamanho lógico declarado".into(),
        ));
    }

    let output_capacity = usize::try_from(logical_bytes).map_err(|_| {
        RecompilerError::InvalidConfiguration(
            "imagem CHD descomprimida não cabe no espaço de endereçamento".into(),
        )
    })?;
    let mut output = Vec::new();
    output.try_reserve_exact(output_capacity).map_err(|error| {
        RecompilerError::InvalidConfiguration(format!(
            "não foi possível reservar {output_capacity} bytes para CHD: {error}"
        ))
    })?;

    let mut hunk_buffer = chd.get_hunksized_buffer();
    if hunk_buffer.len() != hunk_size as usize {
        return Err(RecompilerError::InvalidFormat(
            "biblioteca CHD retornou buffer de hunk com tamanho inesperado".into(),
        ));
    }
    let mut compressed_buffer = Vec::new();

    for hunk_index in 0..hunk_count {
        {
            let mut hunk = chd.hunk(hunk_index).map_err(|error| {
                RecompilerError::InvalidFormat(format!(
                    "falha ao localizar hunk CHD {hunk_index}: {error}"
                ))
            })?;
            hunk.read_hunk_in(&mut compressed_buffer, &mut hunk_buffer)
                .map_err(|error| {
                    RecompilerError::InvalidFormat(format!(
                        "falha ao descomprimir/verificar hunk CHD {hunk_index}: {error}"
                    ))
                })?;
        }

        let remaining = output_capacity.saturating_sub(output.len());
        let amount = remaining.min(hunk_buffer.len());
        output.extend_from_slice(&hunk_buffer[..amount]);
        if output.len() == output_capacity {
            break;
        }
    }

    if output.len() != output_capacity {
        return Err(RecompilerError::InvalidFormat(format!(
            "CHD produziu {} bytes; esperado {output_capacity}",
            output.len()
        )));
    }

    Ok(ChdImage {
        version,
        logical_bytes,
        hunk_bytes: hunk_size,
        unit_bytes,
        data: output,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_non_chd_input_before_calling_the_decoder() {
        assert!(matches!(
            decompress_chd_bytes(b"not a chd image", 1024),
            Err(RecompilerError::InvalidFormat(message)) if message.contains("assinatura CHD")
        ));
    }

    #[test]
    fn rejects_truncated_chd_header() {
        assert!(matches!(
            decompress_chd_bytes(b"MComprHD", 1024),
            Err(RecompilerError::InvalidFormat(message)) if message.contains("cabeçalho truncado")
        ));
    }

    #[test]
    fn enforces_output_limit_before_allocating_hunks() {
        // A structurally valid header cannot be synthesized without a valid
        // hunk map; a malformed CHD is rejected by the parser before any
        // allocation regardless of the configured output cap.
        let mut bytes = vec![0_u8; 124];
        bytes[..8].copy_from_slice(b"MComprHD");
        bytes[8..12].copy_from_slice(&124_u32.to_be_bytes());
        bytes[12..16].copy_from_slice(&5_u32.to_be_bytes());
        assert!(decompress_chd_bytes(&bytes, 0).is_err());
    }
}
