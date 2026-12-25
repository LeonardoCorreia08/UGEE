#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinaryFormat { NesRom, SnesRom, GameBoyRom, Elf, Pe, MachO, Unknown }

impl BinaryFormat {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NesRom => "NES/iNES",
            Self::SnesRom => "SNES (heurística não implementada)",
            Self::GameBoyRom => "Game Boy",
            Self::Elf => "ELF",
            Self::Pe => "PE",
            Self::MachO => "Mach-O",
            Self::Unknown => "desconhecido",
        }
    }
}
impl std::fmt::Display for BinaryFormat {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.write_str(self.as_str()) }
}

pub fn detect_format(data: &[u8]) -> BinaryFormat {
    if data.starts_with(b"NES\x1A") { BinaryFormat::NesRom }
    else if data.starts_with(b"ELF") { BinaryFormat::Elf }
    else if data.starts_with(b"MZ") { BinaryFormat::Pe }
    else if data.starts_with(&[0xFE, 0xED, 0xFA, 0xCE])
        || data.starts_with(&[0xFE, 0xED, 0xFA, 0xCF])
        || data.starts_with(&[0xCE, 0xFA, 0xED, 0xFE])
        || data.starts_with(&[0xCF, 0xFA, 0xED, 0xFE]) { BinaryFormat::MachO }
    else if data.len() > 0x150 && data[0x104..0x134] == [
        0xCE,0xED,0x66,0x66,0xCC,0x0D,0x00,0x0B,0x03,0x73,0x00,0x83,0x00,0x0C,0x00,0x0D,
        0x00,0x08,0x11,0x1F,0x88,0x89,0x00,0x0E,0xDC,0xCC,0x6E,0xE6,0xDD,0xDD,0xD9,0x99,
        0xBB,0xBB,0x67,0x63,0x6E,0x0E,0xEC,0xCC,0xDD,0xDC,0x99,0x9F,0xBB,0xB9,0x33,0x3E
    ] { BinaryFormat::GameBoyRom }
    else { BinaryFormat::Unknown }
}
