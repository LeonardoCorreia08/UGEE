use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum BinaryFormat {
    Unknown,
    NesInes,
    NesUnif,
    Nintendo64Rom,
    MegaDriveRom,
    SuperNintendoRom,
    Atari2600Rom,
    GameBoyRom,
    GameBoyColorRom,
    GameBoyAdvanceRom,
    NintendoDsRom,
    PlaystationExecutable,
    PbpPackage,
    ChdDiskImage,
    CueSheet,
    GenericDiskImage,
    ElfExecutable,
    PeExecutable,
    DosMzExecutable,
    MachOExecutable,
}

impl BinaryFormat {
    pub fn label(self) -> &'static str {
        match self {
            Self::Unknown => "Desconhecido",
            Self::NesInes => "Nintendo Entertainment System (iNES)",
            Self::NesUnif => "Nintendo Entertainment System (UNIF)",
            Self::Nintendo64Rom => "Nintendo 64 ROM",
            Self::MegaDriveRom => "Sega Mega Drive / Genesis ROM",
            Self::SuperNintendoRom => "Super Nintendo / Super Famicom ROM",
            Self::Atari2600Rom => "Atari 2600 cartridge ROM",
            Self::GameBoyRom => "Game Boy ROM",
            Self::GameBoyColorRom => "Game Boy Color ROM",
            Self::GameBoyAdvanceRom => "Game Boy Advance ROM",
            Self::NintendoDsRom => "Nintendo DS ROM",
            Self::PlaystationExecutable => "PlayStation PS-X EXE",
            Self::PbpPackage => "Pacote PBP (PlayStation Portable)",
            Self::ChdDiskImage => "Imagem de disco CHD",
            Self::CueSheet => "Folha de pistas CUE",
            Self::GenericDiskImage => "Imagem de disco (formato genérico)",
            Self::ElfExecutable => "Executável ELF",
            Self::PeExecutable => "Executável PE/COFF (Windows)",
            Self::DosMzExecutable => "Executável DOS MZ",
            Self::MachOExecutable => "Executável Mach-O",
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum BinaryFamily {
    Nintendo,
    Sega,
    Atari,
    Sony,
    GenericExecutable,
    DiskImage,
    Unknown,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CpuArchitecture {
    Mos6502,
    Mos6507,
    Wdc65816,
    Mips,
    M68k,
    Arm,
    Aarch64,
    X86,
    X86_64,
    PowerPc,
    SuperH,
    RiscV,
    Unknown,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Endianness {
    Little,
    Big,
    ByteSwapped,
    Unknown,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DetectionMethod {
    MagicBytes,
    HeaderStructure,
    ExtensionOnly,
    Unknown,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DetectionConfidence {
    High,
    Medium,
    Low,
    None,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DetectionEvidence {
    pub method: DetectionMethod,
    pub offset: Option<u64>,
    pub matched_bytes_hex: Option<String>,
    pub description: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BinaryIdentification {
    pub format: BinaryFormat,
    pub family: BinaryFamily,
    pub confidence: DetectionConfidence,
    pub method: DetectionMethod,
    pub architecture: Option<CpuArchitecture>,
    pub endianness: Option<Endianness>,
    pub evidence: Vec<DetectionEvidence>,
    pub notes: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BinaryInspectionReport {
    pub path: String,
    pub file_name: String,
    pub extension: Option<String>,
    pub file_size_bytes: u64,
    pub bytes_hashed: u64,
    pub sha256: String,
    pub identification: BinaryIdentification,
    pub warnings: Vec<String>,
}
