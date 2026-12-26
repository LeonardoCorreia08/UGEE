use crate::{
    error::RecompilerError,
    model::{ConsoleTarget, ExecutableSection, ProgramImage, SnesMapping},
    platforms::snes::memory::snes_cpu_to_rom_offset,
};
use sha2::{Digest, Sha256};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SnesHeader {
    pub mapping: SnesMapping,
    pub header_offset: usize,
    pub title: String,
    pub map_mode: u8,
    pub rom_size_code: u8,
    pub ram_size_code: u8,
    pub region_code: u8,
    pub checksum_complement: u16,
    pub checksum: u16,
    pub reset_vector: u16,
    pub entry_point: u32,
    pub confidence_score: u8,
    pub warnings: Vec<String>,
}

pub fn inspect_snes_rom(bytes: &[u8]) -> Result<SnesHeader, RecompilerError> {
    let mut candidates = Vec::new();
    for (base, mapping) in [
        (0x7FC0usize, SnesMapping::LoRom),
        (0xFFC0, SnesMapping::HiRom),
        (0x40FFC0, SnesMapping::ExHiRom),
    ] {
        for copier in [0usize, 512usize] {
            let offset = base + copier;
            if offset + 0x40 <= bytes.len() {
                let map = bytes[offset + 0x15];
                let score = score_header(bytes, offset, mapping, map);
                candidates.push((score, offset, mapping));
            }
        }
    }
    candidates.sort_by_key(|(score, offset, _)| (*score, std::cmp::Reverse(*offset)));
    let Some((score, offset, mapping)) = candidates.pop() else {
        return Err(RecompilerError::InvalidFormat(
            "ROM SNES pequena demais para conter um cabeçalho LoROM/HiROM/ExHiROM".into(),
        ));
    };
    if score < 3 {
        return Err(RecompilerError::InvalidFormat(
            "não foi encontrado cabeçalho SNES plausível nos offsets LoROM, HiROM ou ExHiROM"
                .into(),
        ));
    }
    let title_raw = &bytes[offset..offset + 21];
    let title = String::from_utf8_lossy(title_raw)
        .trim_matches(|c| c == '\0' || c == ' ')
        .to_owned();
    let map_mode = bytes[offset + 0x15];
    let checksum_complement = u16::from_le_bytes([bytes[offset + 0x1C], bytes[offset + 0x1D]]);
    let checksum = u16::from_le_bytes([bytes[offset + 0x1E], bytes[offset + 0x1F]]);
    let reset_vector = u16::from_le_bytes([bytes[offset + 0x3C], bytes[offset + 0x3D]]);
    let mut warnings = Vec::new();
    if checksum_complement ^ checksum != 0xFFFF {
        warnings.push(
            "Checksum complementar do cabeçalho não confere; pode estar ausente ou adulterado."
                .into(),
        );
    }
    if reset_vector < 0x8000 {
        warnings.push(format!(
            "Vetor de reset 0x{reset_vector:04X} aponta para uma área não-ROM no banco inicial."
        ));
    }
    if bytes.len() % 0x8000 != 0 && bytes.len() % 0x10000 != 0 {
        warnings.push("Tamanho da imagem não é múltiplo de 32/64 KiB; verificar cabeçalho copier ou dump truncado.".into());
    }
    let entry_point = reset_vector as u32;
    if snes_cpu_to_rom_offset(mapping, entry_point, bytes.len() as u64).is_none() {
        warnings
            .push("Vetor de reset não pode ser mapeado para um offset válido nesta imagem.".into());
    }
    Ok(SnesHeader {
        mapping,
        header_offset: offset,
        title,
        map_mode,
        rom_size_code: bytes[offset + 0x17],
        ram_size_code: bytes[offset + 0x18],
        region_code: bytes[offset + 0x19],
        checksum_complement,
        checksum,
        reset_vector,
        entry_point,
        confidence_score: score,
        warnings,
    })
}

fn score_header(bytes: &[u8], offset: usize, expected: SnesMapping, map_mode: u8) -> u8 {
    let mut score = 0;
    let mode_ok = match expected {
        SnesMapping::LoRom => matches!(map_mode, 0x20 | 0x30 | 0x32),
        SnesMapping::HiRom => matches!(map_mode, 0x21 | 0x31 | 0x35 | 0x3A),
        SnesMapping::ExHiRom => matches!(map_mode, 0x25 | 0x35),
        SnesMapping::Unknown => false,
    };
    if mode_ok {
        score += 3;
    }
    let complement = u16::from_le_bytes([bytes[offset + 0x1C], bytes[offset + 0x1D]]);
    let checksum = u16::from_le_bytes([bytes[offset + 0x1E], bytes[offset + 0x1F]]);
    if complement ^ checksum == 0xFFFF && checksum != 0 && complement != 0 {
        score += 2;
    }
    if bytes[offset..offset + 21]
        .iter()
        .filter(|b| **b == 0 || **b == b' ' || b.is_ascii_graphic())
        .count()
        >= 18
    {
        score += 1;
    }
    let reset = u16::from_le_bytes([bytes[offset + 0x3C], bytes[offset + 0x3D]]);
    if reset >= 0x8000 {
        score += 2;
    }
    if bytes[offset + 0x16] <= 0x0F && bytes[offset + 0x17] <= 0x0F && bytes[offset + 0x18] <= 0x0F
    {
        score += 1;
    }
    score
}

pub fn snes_program_image(bytes: &[u8], header: &SnesHeader) -> ProgramImage {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let hash = hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    let header_copier = header.header_offset.saturating_sub(match header.mapping {
        SnesMapping::LoRom => 0x7FC0,
        SnesMapping::HiRom => 0xFFC0,
        SnesMapping::ExHiRom => 0x40FFC0,
        SnesMapping::Unknown => 0,
    });
    ProgramImage {
        target: ConsoleTarget::Snes,
        entry_point: header.entry_point as u64,
        sections: vec![ExecutableSection {
            name: "ROM do cartucho".into(),
            file_offset: header_copier as u64,
            file_size: bytes.len().saturating_sub(header_copier) as u64,
            virtual_address: 0,
            memory_size: bytes.len().saturating_sub(header_copier) as u64,
            executable: true,
            writable: false,
            notes: vec![format!(
                "Mapa {:?}; cabeçalho em 0x{:X}",
                header.mapping, header.header_offset
            )],
        }],
        warnings: header.warnings.clone(),
        source_sha256: hash,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn detects_synthetic_lorom_header_and_reset_vector() {
        let mut rom = vec![0xFF; 0x8000];
        let o = 0x7FC0;
        rom[o..o + 21].copy_from_slice(b"UGEE TEST CARTRIDGE  ");
        rom[o + 0x15] = 0x20;
        rom[o + 0x16] = 0;
        rom[o + 0x17] = 5;
        rom[o + 0x18] = 0;
        rom[o + 0x1C..o + 0x1E].copy_from_slice(&0x1234u16.to_le_bytes());
        rom[o + 0x1E..o + 0x20].copy_from_slice(&(0x1234u16 ^ 0xFFFF).to_le_bytes());
        rom[o + 0x3C..o + 0x3E].copy_from_slice(&0x8000u16.to_le_bytes());
        let h = inspect_snes_rom(&rom).expect("cabeçalho SNES");
        assert_eq!(h.mapping, SnesMapping::LoRom);
        assert_eq!(h.entry_point, 0x8000);
    }
}
