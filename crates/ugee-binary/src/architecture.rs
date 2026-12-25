use crate::binary::Endianness;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Isa { Unknown, Mos6502, Wdc65816, Sm83, X86, X86_64, Arm, Aarch64 }

pub fn detect_endianness(data: &[u8]) -> Endianness {
    if data.starts_with(b"\x7fELF") && data.len() > 5 {
        match data[5] { 1 => Endianness::Little, 2 => Endianness::Big, _ => Endianness::Unknown }
    } else { Endianness::Unknown }
}
