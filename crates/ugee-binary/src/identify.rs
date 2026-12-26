use crate::{
    BinaryFamily, BinaryFormat, BinaryIdentification, CpuArchitecture, DetectionConfidence,
    DetectionEvidence, DetectionMethod, Endianness,
};

const GB_LOGO: [u8; 48] = [
    0xCE, 0xED, 0x66, 0x66, 0xCC, 0x0D, 0x00, 0x0B, 0x03, 0x73, 0x00, 0x83, 0x00, 0x0C, 0x00, 0x0D,
    0x00, 0x08, 0x11, 0x1F, 0x88, 0x89, 0x00, 0x0E, 0xDC, 0xCC, 0x6E, 0xE6, 0xDD, 0xDD, 0xD9, 0x99,
    0xBB, 0xBB, 0x67, 0x63, 0x6E, 0x0E, 0xEC, 0xCC, 0xDD, 0xDC, 0x99, 0x9F, 0xBB, 0xB9, 0x33, 0x3E,
];

/// Identifica um formato a partir de um nome e de uma amostra inicial do arquivo.
///
/// A função não executa o conteúdo, não altera o arquivo e não tenta
/// inferir uma plataforma quando a assinatura disponível é ambígua.
pub fn identify_bytes(file_name: &str, bytes: &[u8]) -> BinaryIdentification {
    // ROM Atari 2600 não possui magic bytes. A identificação de confiança alta
    // exige extensão .a26, tamanho de cartucho 2/4 KiB e vetor RESET coerente.
    if extension_of(file_name).as_deref() == Some("a26") {
        if let Some((rom_size, reset_vector)) = detect_atari2600_cartridge(bytes) {
            return identified(
                BinaryFormat::Atari2600Rom,
                BinaryFamily::Atari,
                DetectionConfidence::High,
                DetectionMethod::HeaderStructure,
                Some(CpuArchitecture::Mos6507),
                Some(Endianness::Little),
                Some((rom_size - 4) as u64),
                bytes.get(rom_size - 4..rom_size - 2),
                &format!(
                    "Cartucho Atari 2600 de {rom_size} bytes; vetor RESET=0x{reset_vector:04X} compatível com o mapeamento fixo."
                ),
            );
        }
    }
    if bytes.starts_with(b"PS-X EXE") {
        return identified(
            BinaryFormat::PlaystationExecutable,
            BinaryFamily::Sony,
            DetectionConfidence::High,
            DetectionMethod::MagicBytes,
            Some(CpuArchitecture::Mips),
            Some(Endianness::Little),
            Some(0),
            Some(&bytes[..8]),
            "Assinatura PS-X EXE encontrada no início do arquivo.",
        );
    }

    if let Some((offset, mapping, checksum_valid)) = detect_snes_header(bytes) {
        let confidence = if checksum_valid {
            DetectionConfidence::High
        } else {
            DetectionConfidence::Medium
        };
        let mut result = identified(
            BinaryFormat::SuperNintendoRom,
            BinaryFamily::Nintendo,
            confidence,
            DetectionMethod::HeaderStructure,
            Some(CpuArchitecture::Wdc65816),
            Some(Endianness::Little),
            Some(offset as u64),
            bytes.get(offset + 0x15..offset + 0x20),
            &format!(
                "Cabeçalho SNES plausível ({mapping}); checksum complementar {}.",
                if checksum_valid {
                    "válido"
                } else {
                    "não confirmado"
                }
            ),
        );
        if !checksum_valid {
            result.notes.push("Identificação baseada no modo de mapeamento e vetor de reset; checksum pode estar ausente ou incorreto.".into());
        }
        return result;
    }

    if bytes.starts_with(b"NES\x1A") {
        return identified(
            BinaryFormat::NesInes,
            BinaryFamily::Nintendo,
            DetectionConfidence::High,
            DetectionMethod::MagicBytes,
            Some(CpuArchitecture::Mos6502),
            Some(Endianness::Little),
            Some(0),
            Some(&bytes[..4]),
            "Cabeçalho iNES encontrado.",
        );
    }

    if bytes.starts_with(b"UNIF") {
        return identified(
            BinaryFormat::NesUnif,
            BinaryFamily::Nintendo,
            DetectionConfidence::High,
            DetectionMethod::MagicBytes,
            Some(CpuArchitecture::Mos6502),
            Some(Endianness::Little),
            Some(0),
            Some(&bytes[..4]),
            "Cabeçalho UNIF encontrado.",
        );
    }

    if bytes.len() >= 4 {
        let n64 = match &bytes[..4] {
            [0x80, 0x37, 0x12, 0x40] => {
                Some((Endianness::Big, "Ordem de bytes big-endian (.z64)."))
            }
            [0x37, 0x80, 0x40, 0x12] => Some((
                Endianness::ByteSwapped,
                "Ordem de bytes byte-swapped (.v64).",
            )),
            [0x40, 0x12, 0x37, 0x80] => {
                Some((Endianness::Little, "Ordem de bytes little-endian (.n64)."))
            }
            _ => None,
        };
        if let Some((endianness, description)) = n64 {
            return identified(
                BinaryFormat::Nintendo64Rom,
                BinaryFamily::Nintendo,
                DetectionConfidence::High,
                DetectionMethod::MagicBytes,
                Some(CpuArchitecture::Mips),
                Some(endianness),
                Some(0),
                Some(&bytes[..4]),
                description,
            );
        }
    }

    if bytes.len() >= 0x104 + GB_LOGO.len()
        && bytes.get(0x104..0x104 + GB_LOGO.len()) == Some(GB_LOGO.as_slice())
    {
        let is_color = matches!(bytes.get(0x143).copied(), Some(0x80 | 0xC0));
        return identified(
            if is_color {
                BinaryFormat::GameBoyColorRom
            } else {
                BinaryFormat::GameBoyRom
            },
            BinaryFamily::Nintendo,
            DetectionConfidence::High,
            DetectionMethod::HeaderStructure,
            None,
            Some(Endianness::Little),
            Some(0x104),
            Some(&bytes[0x104..0x104 + GB_LOGO.len()]),
            "Logo Nintendo e posição do cabeçalho Game Boy reconhecidos.",
        );
    }

    if bytes.len() >= 0xC0
        && bytes.get(0xB2) == Some(&0x96)
        && bytes.get(0xAC..0xB2).is_some_and(is_ascii_code)
    {
        return identified(
            BinaryFormat::GameBoyAdvanceRom,
            BinaryFamily::Nintendo,
            DetectionConfidence::Medium,
            DetectionMethod::HeaderStructure,
            Some(CpuArchitecture::Arm),
            Some(Endianness::Little),
            Some(0xA0),
            Some(&bytes[0xA0..0xB3]),
            "Campos principais e byte fixo do cabeçalho GBA parecem válidos.",
        );
    }

    if bytes.len() >= 0x104 && bytes.get(0x100..0x104) == Some(b"SEGA") {
        return identified(
            BinaryFormat::MegaDriveRom,
            BinaryFamily::Sega,
            DetectionConfidence::High,
            DetectionMethod::MagicBytes,
            Some(CpuArchitecture::M68k),
            Some(Endianness::Big),
            Some(0x100),
            Some(&bytes[0x100..0x104]),
            "Assinatura SEGA encontrada no cabeçalho do cartucho.",
        );
    }

    if bytes.starts_with(b"\0PBP") {
        return identified(
            BinaryFormat::PbpPackage,
            BinaryFamily::Sony,
            DetectionConfidence::High,
            DetectionMethod::MagicBytes,
            None,
            Some(Endianness::Little),
            Some(0),
            Some(&bytes[..4]),
            "Assinatura PBP encontrada.",
        );
    }

    if bytes.starts_with(b"MComprHD") {
        return identified(
            BinaryFormat::ChdDiskImage,
            BinaryFamily::DiskImage,
            DetectionConfidence::High,
            DetectionMethod::MagicBytes,
            None,
            None,
            Some(0),
            Some(&bytes[..8]),
            "Cabeçalho CHD encontrado.",
        );
    }

    if bytes.starts_with(b"\x7FELF") && bytes.len() >= 20 {
        let endianness = match bytes.get(5) {
            Some(1) => Endianness::Little,
            Some(2) => Endianness::Big,
            _ => Endianness::Unknown,
        };
        let machine = read_u16(&bytes[18..20], endianness);
        let architecture = machine
            .map(map_elf_machine)
            .unwrap_or(CpuArchitecture::Unknown);
        let class = match bytes.get(4) {
            Some(1) => "32 bits",
            Some(2) => "64 bits",
            _ => "classe desconhecida",
        };
        return identified(
            BinaryFormat::ElfExecutable,
            BinaryFamily::GenericExecutable,
            DetectionConfidence::High,
            DetectionMethod::MagicBytes,
            Some(architecture),
            Some(endianness),
            Some(0),
            Some(&bytes[..20]),
            &format!("Cabeçalho ELF ({class}); máquina={}.", machine.unwrap_or(0)),
        );
    }

    if bytes.starts_with(b"MZ") {
        if bytes.len() >= 0x40 {
            let pe_offset =
                u32::from_le_bytes([bytes[0x3C], bytes[0x3D], bytes[0x3E], bytes[0x3F]]) as usize;
            if let Some(signature) = bytes.get(pe_offset..pe_offset.saturating_add(6)) {
                if signature.len() == 6 && &signature[..4] == b"PE\0\0" {
                    let machine = u16::from_le_bytes([signature[4], signature[5]]);
                    return identified(
                        BinaryFormat::PeExecutable,
                        BinaryFamily::GenericExecutable,
                        DetectionConfidence::High,
                        DetectionMethod::HeaderStructure,
                        Some(map_pe_machine(machine)),
                        Some(Endianness::Little),
                        Some(pe_offset as u64),
                        Some(signature),
                        &format!("Assinatura PE/COFF encontrada; máquina=0x{machine:04X}."),
                    );
                }
            }
        }

        return identified(
            BinaryFormat::DosMzExecutable,
            BinaryFamily::GenericExecutable,
            DetectionConfidence::Medium,
            DetectionMethod::MagicBytes,
            Some(CpuArchitecture::X86),
            Some(Endianness::Little),
            Some(0),
            Some(&bytes[..2]),
            "Cabeçalho MZ encontrado; assinatura PE não confirmada na amostra.",
        );
    }

    if let Some((endianness, description)) = macho_signature(bytes) {
        return identified(
            BinaryFormat::MachOExecutable,
            BinaryFamily::GenericExecutable,
            DetectionConfidence::High,
            DetectionMethod::MagicBytes,
            None,
            Some(endianness),
            Some(0),
            Some(&bytes[..4]),
            description,
        );
    }

    let extension = extension_of(file_name);
    if extension.as_deref() == Some("cue") && looks_like_cue_sheet(bytes) {
        return identified(
            BinaryFormat::CueSheet,
            BinaryFamily::DiskImage,
            DetectionConfidence::Medium,
            DetectionMethod::HeaderStructure,
            None,
            None,
            Some(0),
            Some(&bytes[..bytes.len().min(32)]),
            "Texto inicial compatível com uma folha CUE.",
        );
    }

    if let Some((format, family, architecture, endianness, note)) =
        extension_fallback(extension.as_deref())
    {
        return identified(
            format,
            family,
            DetectionConfidence::Low,
            DetectionMethod::ExtensionOnly,
            architecture,
            endianness,
            None,
            None,
            note,
        );
    }

    BinaryIdentification {
        format: BinaryFormat::Unknown,
        family: BinaryFamily::Unknown,
        confidence: DetectionConfidence::None,
        method: DetectionMethod::Unknown,
        architecture: None,
        endianness: None,
        evidence: Vec::new(),
        notes: vec!["Nenhuma assinatura conhecida foi identificada na amostra.".to_owned()],
    }
}

fn identified(
    format: BinaryFormat,
    family: BinaryFamily,
    confidence: DetectionConfidence,
    method: DetectionMethod,
    architecture: Option<CpuArchitecture>,
    endianness: Option<Endianness>,
    offset: Option<u64>,
    matched_bytes: Option<&[u8]>,
    description: &str,
) -> BinaryIdentification {
    BinaryIdentification {
        format,
        family,
        confidence,
        method,
        architecture,
        endianness,
        evidence: vec![DetectionEvidence {
            method,
            offset,
            matched_bytes_hex: matched_bytes.map(to_hex),
            description: description.to_owned(),
        }],
        notes: Vec::new(),
    }
}

fn detect_atari2600_cartridge(bytes: &[u8]) -> Option<(usize, u16)> {
    if !matches!(bytes.len(), 2048 | 4096) {
        return None;
    }
    // NMI/RESET/IRQ-BRK são os seis bytes finais; RESET fica em len-4..len-2.
    // O 6507 expõe apenas A0..A12, portanto o cartucho é selecionado por 0x1000..0x1FFF.
    let vector_offset = bytes.len().checked_sub(4)?;
    let reset = u16::from_le_bytes([*bytes.get(vector_offset)?, *bytes.get(vector_offset + 1)?]);
    let bus_address = reset & 0x1FFF;
    if !(0x1000..=0x1FFF).contains(&bus_address) {
        return None;
    }
    Some((bytes.len(), reset))
}

fn extension_of(file_name: &str) -> Option<String> {
    std::path::Path::new(file_name)
        .extension()
        .and_then(|value| value.to_str())
        .map(str::to_ascii_lowercase)
}

fn extension_fallback(
    extension: Option<&str>,
) -> Option<(
    BinaryFormat,
    BinaryFamily,
    Option<CpuArchitecture>,
    Option<Endianness>,
    &'static str,
)> {
    let value = match extension? {
        "a26" => (
            BinaryFormat::Atari2600Rom,
            BinaryFamily::Atari,
            Some(CpuArchitecture::Mos6507),
            Some(Endianness::Little),
            "Extensão .a26 reconhecida, mas tamanho/vetor RESET não validaram um cartucho fixo de 2/4 KiB.",
        ),
        "sfc" | "smc" => (
            BinaryFormat::SuperNintendoRom,
            BinaryFamily::Nintendo,
            Some(CpuArchitecture::Wdc65816),
            Some(Endianness::Little),
            "Extensão SNES reconhecida; cabeçalho de mapeamento não confirmado.",
        ),
        "nes" => (
            BinaryFormat::NesInes,
            BinaryFamily::Nintendo,
            Some(CpuArchitecture::Mos6502),
            Some(Endianness::Little),
            "Extensão .nes reconhecida; assinatura iNES/UNIF não confirmada.",
        ),
        "unf" | "unif" => (
            BinaryFormat::NesUnif,
            BinaryFamily::Nintendo,
            Some(CpuArchitecture::Mos6502),
            Some(Endianness::Little),
            "Extensão UNIF reconhecida; cabeçalho não confirmado.",
        ),
        "z64" | "n64" | "v64" => (
            BinaryFormat::Nintendo64Rom,
            BinaryFamily::Nintendo,
            Some(CpuArchitecture::Mips),
            None,
            "Extensão de ROM Nintendo 64 reconhecida; ordem de bytes não confirmada.",
        ),
        "gen" | "md" | "bin" if extension != Some("bin") => (
            BinaryFormat::MegaDriveRom,
            BinaryFamily::Sega,
            Some(CpuArchitecture::M68k),
            Some(Endianness::Big),
            "Extensão Mega Drive reconhecida; cabeçalho SEGA não confirmado.",
        ),
        "gb" => (
            BinaryFormat::GameBoyRom,
            BinaryFamily::Nintendo,
            None,
            Some(Endianness::Little),
            "Extensão .gb reconhecida; logo Nintendo não confirmado.",
        ),
        "gbc" => (
            BinaryFormat::GameBoyColorRom,
            BinaryFamily::Nintendo,
            None,
            Some(Endianness::Little),
            "Extensão .gbc reconhecida; logo Nintendo não confirmado.",
        ),
        "gba" | "agb" => (
            BinaryFormat::GameBoyAdvanceRom,
            BinaryFamily::Nintendo,
            Some(CpuArchitecture::Arm),
            Some(Endianness::Little),
            "Extensão GBA reconhecida; estrutura do cabeçalho não confirmada.",
        ),
        "nds" => (
            BinaryFormat::NintendoDsRom,
            BinaryFamily::Nintendo,
            Some(CpuArchitecture::Arm),
            Some(Endianness::Little),
            "Extensão .nds reconhecida; cabeçalho Nintendo DS ainda não validado.",
        ),
        "pbp" => (
            BinaryFormat::PbpPackage,
            BinaryFamily::Sony,
            None,
            Some(Endianness::Little),
            "Extensão .pbp reconhecida; assinatura PBP não confirmada.",
        ),
        "chd" => (
            BinaryFormat::ChdDiskImage,
            BinaryFamily::DiskImage,
            None,
            None,
            "Extensão .chd reconhecida; assinatura CHD não confirmada.",
        ),
        "cue" => (
            BinaryFormat::CueSheet,
            BinaryFamily::DiskImage,
            None,
            None,
            "Extensão .cue reconhecida; conteúdo da folha não confirmado.",
        ),
        "iso" | "img" | "cso" | "gcm" | "wbfs" => (
            BinaryFormat::GenericDiskImage,
            BinaryFamily::DiskImage,
            None,
            None,
            "Extensão de imagem de disco reconhecida; plataforma não inferida.",
        ),
        _ => return None,
    };
    Some(value)
}

fn looks_like_cue_sheet(bytes: &[u8]) -> bool {
    let text = String::from_utf8_lossy(&bytes[..bytes.len().min(256)]);
    let first = text.lines().map(str::trim).find(|line| !line.is_empty());
    first.is_some_and(|line| {
        let upper = line.to_ascii_uppercase();
        upper.starts_with("FILE ") || upper.starts_with("REM ") || upper.starts_with("PERFORMER ")
    })
}

fn detect_snes_header(bytes: &[u8]) -> Option<(usize, &'static str, bool)> {
    let candidates = [
        (0x7FC0usize, "LoROM", &[0x20u8, 0x30, 0x32][..]),
        (0xFFC0usize, "HiROM", &[0x21u8, 0x31, 0x35, 0x3A][..]),
        (0x40FFC0usize, "ExHiROM", &[0x25u8, 0x35][..]),
    ];
    for (base, name, modes) in candidates {
        for copier in [0usize, 512usize] {
            let offset = base + copier;
            if offset + 0x40 > bytes.len() {
                continue;
            }
            if !modes.contains(&bytes[offset + 0x15]) {
                continue;
            }
            let reset = u16::from_le_bytes([bytes[offset + 0x3C], bytes[offset + 0x3D]]);
            if reset < 0x8000 {
                continue;
            }
            let title = &bytes[offset..offset + 21];
            let printable = title
                .iter()
                .filter(|b| b.is_ascii_graphic() || **b == b' ')
                .count();
            if printable < 12 {
                continue;
            }
            let complement = u16::from_le_bytes([bytes[offset + 0x1C], bytes[offset + 0x1D]]);
            let checksum = u16::from_le_bytes([bytes[offset + 0x1E], bytes[offset + 0x1F]]);
            return Some((
                offset,
                name,
                complement ^ checksum == 0xFFFF && checksum != 0,
            ));
        }
    }
    None
}

fn is_ascii_code(bytes: &[u8]) -> bool {
    bytes
        .iter()
        .all(|byte| byte.is_ascii_alphanumeric() || *byte == b' ')
}

fn read_u16(bytes: &[u8], endianness: Endianness) -> Option<u16> {
    if bytes.len() < 2 {
        return None;
    }
    Some(match endianness {
        Endianness::Little => u16::from_le_bytes([bytes[0], bytes[1]]),
        Endianness::Big => u16::from_be_bytes([bytes[0], bytes[1]]),
        _ => return None,
    })
}

fn map_elf_machine(machine: u16) -> CpuArchitecture {
    match machine {
        3 => CpuArchitecture::X86,
        8 => CpuArchitecture::Mips,
        20 | 21 => CpuArchitecture::PowerPc,
        40 => CpuArchitecture::Arm,
        62 => CpuArchitecture::X86_64,
        183 => CpuArchitecture::Aarch64,
        243 => CpuArchitecture::RiscV,
        42 => CpuArchitecture::SuperH,
        _ => CpuArchitecture::Unknown,
    }
}

fn map_pe_machine(machine: u16) -> CpuArchitecture {
    match machine {
        0x014C => CpuArchitecture::X86,
        0x8664 => CpuArchitecture::X86_64,
        0x01C0 | 0x01C4 => CpuArchitecture::Arm,
        0xAA64 => CpuArchitecture::Aarch64,
        0x01F0 | 0x01F1 => CpuArchitecture::PowerPc,
        _ => CpuArchitecture::Unknown,
    }
}

fn macho_signature(bytes: &[u8]) -> Option<(Endianness, &'static str)> {
    match bytes.get(..4)? {
        [0xFE, 0xED, 0xFA, 0xCE] => Some((Endianness::Big, "Cabeçalho Mach-O 32-bit big-endian.")),
        [0xCE, 0xFA, 0xED, 0xFE] => {
            Some((Endianness::Little, "Cabeçalho Mach-O 32-bit little-endian."))
        }
        [0xFE, 0xED, 0xFA, 0xCF] => Some((Endianness::Big, "Cabeçalho Mach-O 64-bit big-endian.")),
        [0xCF, 0xFA, 0xED, 0xFE] => {
            Some((Endianness::Little, "Cabeçalho Mach-O 64-bit little-endian."))
        }
        _ => None,
    }
}

fn to_hex(bytes: &[u8]) -> String {
    let mut output = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        use std::fmt::Write as _;
        let _ = write!(&mut output, "{byte:02X}");
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_synthetic_ines_header() {
        let result = identify_bytes("sample.nes", b"NES\x1A\x02\x01");
        assert_eq!(result.format, BinaryFormat::NesInes);
        assert_eq!(result.confidence, DetectionConfidence::High);
        assert_eq!(result.architecture, Some(CpuArchitecture::Mos6502));
    }

    #[test]
    fn recognizes_all_n64_byte_orders() {
        for (header, endianness) in [
            (&[0x80, 0x37, 0x12, 0x40][..], Endianness::Big),
            (&[0x37, 0x80, 0x40, 0x12][..], Endianness::ByteSwapped),
            (&[0x40, 0x12, 0x37, 0x80][..], Endianness::Little),
        ] {
            let result = identify_bytes("sample.bin", header);
            assert_eq!(result.format, BinaryFormat::Nintendo64Rom);
            assert_eq!(result.endianness, Some(endianness));
        }
    }

    #[test]
    fn recognizes_cue_sheet_by_structure_with_case_insensitive_extension() {
        let cue = b"FILE \"track.bin\" BINARY\n  TRACK 01 MODE2/2352\n";
        for name in ["disc.cue", "DISC.CUE"] {
            let result = identify_bytes(name, cue);
            assert_eq!(result.format, BinaryFormat::CueSheet);
            assert_eq!(result.family, BinaryFamily::DiskImage);
            assert_eq!(result.method, DetectionMethod::HeaderStructure);
        }
    }

    #[test]
    fn recognizes_psx_executable_header() {
        let result = identify_bytes("program.exe", b"PS-X EXE\x00");
        assert_eq!(result.format, BinaryFormat::PlaystationExecutable);
        assert_eq!(result.family, BinaryFamily::Sony);
        assert_eq!(result.architecture, Some(CpuArchitecture::Mips));
    }

    #[test]
    fn recognizes_elf_and_machine_architecture() {
        let mut header = vec![0u8; 64];
        header[..4].copy_from_slice(b"\x7FELF");
        header[4] = 1;
        header[5] = 1;
        header[18..20].copy_from_slice(&8u16.to_le_bytes());
        let result = identify_bytes("sample.elf", &header);
        assert_eq!(result.format, BinaryFormat::ElfExecutable);
        assert_eq!(result.architecture, Some(CpuArchitecture::Mips));
        assert_eq!(result.endianness, Some(Endianness::Little));
    }

    #[test]
    fn recognizes_pe_machine_without_executing_it() {
        let mut header = vec![0u8; 0x90];
        header[..2].copy_from_slice(b"MZ");
        header[0x3C..0x40].copy_from_slice(&(0x80u32).to_le_bytes());
        header[0x80..0x84].copy_from_slice(b"PE\0\0");
        header[0x84..0x86].copy_from_slice(&0x8664u16.to_le_bytes());
        let result = identify_bytes("sample.exe", &header);
        assert_eq!(result.format, BinaryFormat::PeExecutable);
        assert_eq!(result.architecture, Some(CpuArchitecture::X86_64));
    }

    #[test]
    fn recognizes_genesis_signature_at_cartridge_header_offset() {
        let mut header = vec![0u8; 0x104];
        header[0x100..0x104].copy_from_slice(b"SEGA");
        let result = identify_bytes("sample.bin", &header);
        assert_eq!(result.format, BinaryFormat::MegaDriveRom);
        assert_eq!(result.architecture, Some(CpuArchitecture::M68k));
    }

    #[test]
    fn extension_fallback_is_explicitly_low_confidence() {
        let result = identify_bytes("disc.chd", b"not-a-chd-header");
        assert_eq!(result.format, BinaryFormat::ChdDiskImage);
        assert_eq!(result.method, DetectionMethod::ExtensionOnly);
        assert_eq!(result.confidence, DetectionConfidence::Low);
    }

    #[test]
    fn does_not_guess_platform_for_ambiguous_bin_extension() {
        let result = identify_bytes("game.bin", b"arbitrary data");
        assert_eq!(result.format, BinaryFormat::Unknown);
        assert_eq!(result.family, BinaryFamily::Unknown);
    }

    #[test]
    fn recognizes_gameboy_logo_in_synthetic_header() {
        let mut header = vec![0u8; 0x134];
        header[0x104..0x134].copy_from_slice(&GB_LOGO);
        let result = identify_bytes("game.gb", &header);
        assert_eq!(result.format, BinaryFormat::GameBoyRom);
        assert_eq!(result.confidence, DetectionConfidence::High);
    }

    #[test]
    fn recognizes_chd_magic() {
        let result = identify_bytes("disc.bin", b"MComprHD");
        assert_eq!(result.format, BinaryFormat::ChdDiskImage);
        assert_eq!(result.method, DetectionMethod::MagicBytes);
    }

    #[test]
    fn recognizes_a26_fixed_4k_cartridge_by_reset_vector() {
        let mut rom = vec![0xEA; 4096];
        rom[0] = 0xA9;
        rom[1] = 0x00;
        rom[2] = 0x85;
        rom[3] = 0x80;
        rom[4090..4092].copy_from_slice(&0x1D17u16.to_le_bytes());
        rom[4092..4094].copy_from_slice(&0xF000u16.to_le_bytes());
        rom[4094..4096].copy_from_slice(&0xF000u16.to_le_bytes());
        let result = identify_bytes("Enduro.a26", &rom);
        assert_eq!(result.format, BinaryFormat::Atari2600Rom);
        assert_eq!(result.family, BinaryFamily::Atari);
        assert_eq!(result.architecture, Some(CpuArchitecture::Mos6507));
        assert_eq!(result.confidence, DetectionConfidence::High);
    }

    #[test]
    fn does_not_guess_atari_from_a26_extension_when_reset_vector_is_invalid() {
        let rom = vec![0xEA; 4096];
        let result = identify_bytes("invalid.a26", &rom);
        assert_eq!(result.format, BinaryFormat::Atari2600Rom);
        assert_eq!(result.method, DetectionMethod::ExtensionOnly);
        assert_eq!(result.confidence, DetectionConfidence::Low);
    }

    #[test]
    fn does_not_treat_java_class_magic_as_macho_without_header_validation() {
        let mut class_header = vec![0xCA, 0xFE, 0xBA, 0xBE, 0x00, 0x00, 0x00, 0x3D];
        class_header.extend_from_slice(b"synthetic class payload");
        let result = identify_bytes("Example.class", &class_header);
        assert_eq!(result.format, BinaryFormat::Unknown);
    }
}
