use crate::error::RecompilerError;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RelocationKind {
    Absolute32,
    Absolute64,
    Relative32,
    Mips26,
    MipsHi16,
    MipsLo16,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Relocation {
    pub offset: u64,
    pub symbol: String,
    pub addend: i64,
    pub kind: RelocationKind,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AppliedRelocation {
    pub offset: u64,
    pub symbol: String,
    pub resolved_address: u64,
    pub kind: RelocationKind,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LinkReport {
    pub applied: Vec<AppliedRelocation>,
    pub unresolved: Vec<String>,
    pub warnings: Vec<String>,
}

fn checked_range(image: &[u8], offset: u64, width: usize) -> Result<usize, RecompilerError> {
    let start = usize::try_from(offset)
        .map_err(|_| RecompilerError::Relocation("offset excede o espaço de endereçamento do host".into()))?;
    if start.checked_add(width).is_none_or(|end| end > image.len()) {
        return Err(RecompilerError::Relocation(format!(
            "relocação de {width} bytes fora do artefato no offset 0x{offset:X}"
        )));
    }
    Ok(start)
}

fn patch_word(image: &mut [u8], offset: usize, immediate: u16) {
    let mut word = u32::from_le_bytes(image[offset..offset + 4].try_into().unwrap());
    word = (word & 0xFFFF_0000) | u32::from(immediate);
    image[offset..offset + 4].copy_from_slice(&word.to_le_bytes());
}

/// Aplica todas as relocações de forma transacional: em caso de falha, a
/// imagem original permanece intocada.
pub fn apply_relocations(
    image: &mut [u8],
    base_address: u64,
    relocations: &[Relocation],
    symbols: &BTreeMap<String, u64>,
) -> Result<LinkReport, RecompilerError> {
    let mut staged = image.to_vec();
    let mut report = LinkReport::default();
    let mut occupied_bytes = HashSet::new();

    for relocation in relocations {
        let symbol = symbols.get(&relocation.symbol).ok_or_else(|| {
            RecompilerError::Relocation(format!("símbolo não resolvido: {}", relocation.symbol))
        })?;
        let resolved = (*symbol as i128) + (relocation.addend as i128);
        if resolved < 0 || resolved > u64::MAX as i128 {
            return Err(RecompilerError::Relocation(format!(
                "endereço calculado fora de 64 bits para {}", relocation.symbol
            )));
        }
        let address = resolved as u64;
        let width = match relocation.kind {
            RelocationKind::Absolute64 => 8,
            RelocationKind::Absolute32
            | RelocationKind::Relative32
            | RelocationKind::Mips26
            | RelocationKind::MipsHi16
            | RelocationKind::MipsLo16 => 4,
        };
        let offset = checked_range(&staged, relocation.offset, width)?;
        for byte in offset..offset + width {
            if !occupied_bytes.insert(byte) {
                return Err(RecompilerError::Relocation(format!(
                    "relocações sobrepostas no intervalo iniciado em 0x{:X}", relocation.offset
                )));
            }
        }

        match relocation.kind {
            RelocationKind::Absolute32 => {
                let value = u32::try_from(address).map_err(|_| {
                    RecompilerError::Relocation(format!(
                        "endereço ABS32 excede 32 bits: 0x{address:X}"
                    ))
                })?;
                staged[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
            }
            RelocationKind::Absolute64 => {
                staged[offset..offset + 8].copy_from_slice(&address.to_le_bytes());
            }
            RelocationKind::Relative32 => {
                let place = base_address
                    .checked_add(relocation.offset)
                    .and_then(|value| value.checked_add(4))
                    .ok_or_else(|| RecompilerError::Relocation(
                        "overflow ao calcular endereço relativo".into()
                    ))?;
                let delta = address as i128 - place as i128;
                let value = i32::try_from(delta).map_err(|_| {
                    RecompilerError::Relocation(format!(
                        "deslocamento REL32 não cabe em 32 bits: {delta}"
                    ))
                })?;
                staged[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
            }
            RelocationKind::Mips26 => {
                let target = u32::try_from(address).map_err(|_| RecompilerError::Relocation(
                    format!("destino MIPS26 excede 32 bits: 0x{address:X}")
                ))?;
                if relocation.offset & 3 != 0 {
                    return Err(RecompilerError::Relocation(format!(
                        "offset MIPS26 desalinhado: 0x{:X}", relocation.offset
                    )));
                }
                if address & 3 != 0 {
                    return Err(RecompilerError::Relocation(format!(
                        "destino MIPS26 desalinhado: 0x{address:X}"
                    )));
                }
                let place = base_address
                    .checked_add(relocation.offset)
                    .and_then(|value| value.checked_add(4))
                    .ok_or_else(|| RecompilerError::Relocation(
                        "overflow ao calcular região MIPS26".into()
                    ))?;
                let place_32 = u32::try_from(place).map_err(|_| RecompilerError::Relocation(
                    format!("endereço da instrução MIPS26 excede 32 bits: 0x{place:X}")
                ))?;
                if (address & 0xF000_0000) != (u64::from(place_32) & 0xF000_0000) {
                    return Err(RecompilerError::Relocation(format!(
                        "destino MIPS26 fora da mesma região de 256 MiB: 0x{address:X}"
                    )));
                }
                let mut word = u32::from_le_bytes(staged[offset..offset + 4].try_into().unwrap());
                let opcode = word >> 26;
                if !matches!(opcode, 0x02 | 0x03) {
                    return Err(RecompilerError::Relocation(format!(
                        "MIPS26 exige instrução J/JAL no offset 0x{:X}", relocation.offset
                    )));
                }
                word = (word & 0xFC00_0000) | ((target >> 2) & 0x03FF_FFFF);
                staged[offset..offset + 4].copy_from_slice(&word.to_le_bytes());
            }
            RelocationKind::MipsHi16 => {
                let value = u32::try_from(address).map_err(|_| RecompilerError::Relocation(
                    format!("endereço MIPS HI16 excede 32 bits: 0x{address:X}")
                ))?;
                if relocation.offset & 3 != 0 {
                    return Err(RecompilerError::Relocation(format!(
                        "offset MIPS HI16 desalinhado: 0x{:X}", relocation.offset
                    )));
                }
                let word = u32::from_le_bytes(staged[offset..offset + 4].try_into().unwrap());
                if word >> 26 != 0x0F {
                    return Err(RecompilerError::Relocation(format!(
                        "MIPS HI16 exige instrução LUI no offset 0x{:X}", relocation.offset
                    )));
                }
                let adjusted = value.wrapping_add(0x8000);
                patch_word(&mut staged, offset, (adjusted >> 16) as u16);
            }
            RelocationKind::MipsLo16 => {
                let value = u32::try_from(address).map_err(|_| RecompilerError::Relocation(
                    format!("endereço MIPS LO16 excede 32 bits: 0x{address:X}")
                ))?;
                if relocation.offset & 3 != 0 {
                    return Err(RecompilerError::Relocation(format!(
                        "offset MIPS LO16 desalinhado: 0x{:X}", relocation.offset
                    )));
                }
                patch_word(&mut staged, offset, value as u16);
            }
        }

        report.applied.push(AppliedRelocation {
            offset: relocation.offset,
            symbol: relocation.symbol.clone(),
            resolved_address: address,
            kind: relocation.kind,
        });
    }

    image.copy_from_slice(&staged);
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn applies_absolute_relative_and_mips_relocations() {
        let mut image = vec![0u8; 32];
        image[16..20].copy_from_slice(&0x0C00_0000u32.to_le_bytes());
        image[20..24].copy_from_slice(&0x3C08_0000u32.to_le_bytes());
        image[24..28].copy_from_slice(&0x2508_0000u32.to_le_bytes());
        let symbols = BTreeMap::from([("entry".to_owned(), 0x1234_5678u64)]);
        let relocations = [
            Relocation { offset: 0, symbol: "entry".into(), addend: 0, kind: RelocationKind::Absolute32 },
            Relocation { offset: 4, symbol: "entry".into(), addend: 0, kind: RelocationKind::Absolute64 },
            Relocation { offset: 12, symbol: "entry".into(), addend: 0, kind: RelocationKind::Relative32 },
            Relocation { offset: 16, symbol: "entry".into(), addend: 0, kind: RelocationKind::Mips26 },
            Relocation { offset: 20, symbol: "entry".into(), addend: 0, kind: RelocationKind::MipsHi16 },
            Relocation { offset: 24, symbol: "entry".into(), addend: 0, kind: RelocationKind::MipsLo16 },
        ];
        let report = apply_relocations(&mut image, 0x1234_5674, &relocations, &symbols).unwrap();
        assert_eq!(&image[..4], &0x1234_5678u32.to_le_bytes());
        assert_eq!(&image[4..12], &0x1234_5678u64.to_le_bytes());
        assert_eq!(&image[12..16], &(-12i32).to_le_bytes());
        assert_eq!(u32::from_le_bytes(image[16..20].try_into().unwrap()) & 0x03FF_FFFF, 0x008D_159E);
        assert_eq!(u32::from_le_bytes(image[20..24].try_into().unwrap()) as u16, 0x1234);
        assert_eq!(u32::from_le_bytes(image[24..28].try_into().unwrap()) as u16, 0x5678);
        assert_eq!(report.applied.len(), 6);
    }

    #[test]
    fn does_not_modify_image_when_any_relocation_fails() {
        let mut image = vec![0xAA; 8];
        let before = image.clone();
        let symbols = BTreeMap::from([("known".to_owned(), 0x1234u64)]);
        let relocations = [
            Relocation { offset: 0, symbol: "known".into(), addend: 0, kind: RelocationKind::Absolute32 },
            Relocation { offset: 4, symbol: "missing".into(), addend: 0, kind: RelocationKind::Absolute32 },
        ];
        assert!(apply_relocations(&mut image, 0, &relocations, &symbols).is_err());
        assert_eq!(image, before);
    }

    #[test]
    fn rejects_unresolved_symbols_out_of_range_offsets_and_overlaps() {
        let mut image = vec![0u8; 8];
        assert!(apply_relocations(
            &mut image, 0,
            &[Relocation { offset: 0, symbol: "missing".into(), addend: 0, kind: RelocationKind::Absolute32 }],
            &BTreeMap::new()
        ).is_err());
        let symbols = BTreeMap::from([("x".to_owned(), 1u64)]);
        assert!(apply_relocations(
            &mut image, 0,
            &[Relocation { offset: 6, symbol: "x".into(), addend: 0, kind: RelocationKind::Absolute32 }],
            &symbols
        ).is_err());
        assert!(apply_relocations(
            &mut image, 0,
            &[
                Relocation { offset: 0, symbol: "x".into(), addend: 0, kind: RelocationKind::Absolute32 },
                Relocation { offset: 2, symbol: "x".into(), addend: 0, kind: RelocationKind::Absolute32 },
            ],
            &symbols
        ).is_err());

        let mut jump = 0x0800_0000u32.to_le_bytes().to_vec();
        let before = jump.clone();
        let target = BTreeMap::from([("jump".to_owned(), 0x1234_5678u64)]);
        assert!(apply_relocations(
            &mut jump, 0x1_1234_5670,
            &[Relocation { offset: 0, symbol: "jump".into(), addend: 0, kind: RelocationKind::Mips26 }],
            &target,
        ).is_err());
        assert_eq!(jump, before, "falha MIPS26 não pode alterar a imagem original");
    }
}
