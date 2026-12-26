use crate::{
    error::RecompilerError,
    model::{AddressSpace, AddressingMode, BasicBlock, DecodedInstruction, Symbol},
    package::FallbackBlock,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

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

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum BlockLinkKind {
    StaticSuccessor,
    DynamicTransfer,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum BlockLinkResolution {
    NativeBlock,
    FallbackBlock,
    External,
    Dynamic,
}

/// Aresta do CFG resolvida para um bloco nativo, fallback ou destino externo.
/// A ligação executável é feita pelo dispatcher por PC convidado, sem assumir
/// endereços fixos para as páginas de código nativo do host.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BlockLink {
    pub source_block_id: u32,
    pub source_pc: u64,
    pub source_instruction_pc: Option<u64>,
    pub target_pc: Option<u64>,
    pub target_block_id: Option<u32>,
    pub target_symbol: Option<String>,
    pub kind: BlockLinkKind,
    pub resolution: BlockLinkResolution,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LinkReport {
    pub applied: Vec<AppliedRelocation>,
    pub unresolved: Vec<String>,
    pub warnings: Vec<String>,
    #[serde(default)]
    pub block_links: Vec<BlockLink>,
}

/// Identifica desvios, chamadas e retornos cujo destino só é conhecido em
/// tempo de execução. Modos indiretos podem carregar o endereço do ponteiro
/// em `operand`, mas isso não torna o destino estático.
pub(crate) fn is_dynamic_control_transfer(instruction: &DecodedInstruction) -> bool {
    if !(instruction.is_branch || instruction.is_call || instruction.is_return) {
        return false;
    }

    instruction.operand.is_none()
        || matches!(
            instruction.addressing_mode,
            AddressingMode::DirectIndirect
                | AddressingMode::DirectIndirectX
                | AddressingMode::DirectIndirectY
                | AddressingMode::DirectLongIndirect
                | AddressingMode::DirectLongIndirectY
                | AddressingMode::StackRelativeIndirectY
                | AddressingMode::AbsoluteIndirect
                | AddressingMode::AbsoluteIndexedIndirect
                | AddressingMode::AbsoluteIndirectLong
                | AddressingMode::JumpRegister
        )
}

/// Resolve todas as arestas estáticas do CFG contra os blocos que serão
/// empacotados. Destinos sem bloco nativo/fallback permanecem explícitos como
/// externos; transferências indiretas são registradas como dinâmicas.
pub fn resolve_control_flow_links(
    basic_blocks: &[BasicBlock],
    instructions: &[DecodedInstruction],
    symbols: &[Symbol],
    native_entries: &[(u32, u64)],
    fallback_blocks: &[FallbackBlock],
) -> LinkReport {
    let mut destinations: HashMap<u64, (u32, BlockLinkResolution)> = HashMap::new();
    for (block_id, guest_entry) in native_entries {
        destinations.insert(*guest_entry, (*block_id, BlockLinkResolution::NativeBlock));
    }
    for block in fallback_blocks {
        destinations.insert(
            block.guest_entry,
            (block.block_id, BlockLinkResolution::FallbackBlock),
        );
    }

    let mut symbol_by_address = BTreeMap::<u64, String>::new();
    for symbol in symbols
        .iter()
        .filter(|symbol| symbol.address_space != AddressSpace::FileOffset)
    {
        symbol_by_address
            .entry(symbol.address)
            .or_insert_with(|| symbol.name.clone());
    }

    let mut report = LinkReport::default();
    for source in basic_blocks {
        for target_pc in &source.successors {
            let resolved = destinations.get(target_pc).copied();
            let (target_block_id, resolution) = match resolved {
                Some((block_id, resolution)) => (Some(block_id), resolution),
                None => (None, BlockLinkResolution::External),
            };
            let target_symbol = symbol_by_address.get(target_pc).cloned();
            report.block_links.push(BlockLink {
                source_block_id: source.id,
                source_pc: source.start_address,
                source_instruction_pc: None,
                target_pc: Some(*target_pc),
                target_block_id,
                target_symbol,
                kind: BlockLinkKind::StaticSuccessor,
                resolution,
            });
            if resolution == BlockLinkResolution::External {
                report.unresolved.push(format!(
                    "bloco {} em 0x{:X} aponta para destino externo 0x{:X}",
                    source.id, source.start_address, target_pc
                ));
            }
        }

        let instruction_addresses: HashSet<u64> =
            source.instruction_addresses.iter().copied().collect();
        for instruction in instructions.iter().filter(|instruction| {
            instruction_addresses.contains(&instruction.address)
                && is_dynamic_control_transfer(instruction)
        }) {
            report.block_links.push(BlockLink {
                source_block_id: source.id,
                source_pc: source.start_address,
                source_instruction_pc: Some(instruction.address),
                target_pc: None,
                target_block_id: None,
                target_symbol: None,
                kind: BlockLinkKind::DynamicTransfer,
                resolution: BlockLinkResolution::Dynamic,
            });
            report.unresolved.push(format!(
                "transferência dinâmica em 0x{:X} no bloco {} não possui destino estático",
                instruction.address, source.id
            ));
        }
    }

    report.block_links.sort_by_key(|link| {
        (
            link.source_block_id,
            link.target_pc.unwrap_or(u64::MAX),
            link.kind,
        )
    });
    report.unresolved.sort();
    report.unresolved.dedup();
    report.warnings.push(format!(
        "{} aresta(s) estática(s) do CFG resolvida(s) para o dispatcher/fallback/externo; transferências indiretas e retornos foram preservados como dinâmicos.",
        report
            .block_links
            .iter()
            .filter(|link| link.kind == BlockLinkKind::StaticSuccessor)
            .count()
    ));
    report.warnings.push(
        "A ligação entre blocos nativos usa o PC convidado e a tabela do dispatcher; os blobs x86-64 não dependem de endereços fixos de outros blocos.".into(),
    );
    report
}

fn checked_range(image: &[u8], offset: u64, width: usize) -> Result<usize, RecompilerError> {
    let start = usize::try_from(offset).map_err(|_| {
        RecompilerError::Relocation("offset excede o espaço de endereçamento do host".into())
    })?;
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
                "endereço calculado fora de 64 bits para {}",
                relocation.symbol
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
                    "relocações sobrepostas no intervalo iniciado em 0x{:X}",
                    relocation.offset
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
                    .ok_or_else(|| {
                        RecompilerError::Relocation("overflow ao calcular endereço relativo".into())
                    })?;
                let delta = address as i128 - place as i128;
                let value = i32::try_from(delta).map_err(|_| {
                    RecompilerError::Relocation(format!(
                        "deslocamento REL32 não cabe em 32 bits: {delta}"
                    ))
                })?;
                staged[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
            }
            RelocationKind::Mips26 => {
                let target = u32::try_from(address).map_err(|_| {
                    RecompilerError::Relocation(format!(
                        "destino MIPS26 excede 32 bits: 0x{address:X}"
                    ))
                })?;
                if relocation.offset & 3 != 0 {
                    return Err(RecompilerError::Relocation(format!(
                        "offset MIPS26 desalinhado: 0x{:X}",
                        relocation.offset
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
                    .ok_or_else(|| {
                        RecompilerError::Relocation("overflow ao calcular região MIPS26".into())
                    })?;
                let place_32 = u32::try_from(place).map_err(|_| {
                    RecompilerError::Relocation(format!(
                        "endereço da instrução MIPS26 excede 32 bits: 0x{place:X}"
                    ))
                })?;
                if (address & 0xF000_0000) != (u64::from(place_32) & 0xF000_0000) {
                    return Err(RecompilerError::Relocation(format!(
                        "destino MIPS26 fora da mesma região de 256 MiB: 0x{address:X}"
                    )));
                }
                let mut word = u32::from_le_bytes(staged[offset..offset + 4].try_into().unwrap());
                let opcode = word >> 26;
                if !matches!(opcode, 0x02 | 0x03) {
                    return Err(RecompilerError::Relocation(format!(
                        "MIPS26 exige instrução J/JAL no offset 0x{:X}",
                        relocation.offset
                    )));
                }
                word = (word & 0xFC00_0000) | ((target >> 2) & 0x03FF_FFFF);
                staged[offset..offset + 4].copy_from_slice(&word.to_le_bytes());
            }
            RelocationKind::MipsHi16 => {
                let value = u32::try_from(address).map_err(|_| {
                    RecompilerError::Relocation(format!(
                        "endereço MIPS HI16 excede 32 bits: 0x{address:X}"
                    ))
                })?;
                if relocation.offset & 3 != 0 {
                    return Err(RecompilerError::Relocation(format!(
                        "offset MIPS HI16 desalinhado: 0x{:X}",
                        relocation.offset
                    )));
                }
                let word = u32::from_le_bytes(staged[offset..offset + 4].try_into().unwrap());
                if word >> 26 != 0x0F {
                    return Err(RecompilerError::Relocation(format!(
                        "MIPS HI16 exige instrução LUI no offset 0x{:X}",
                        relocation.offset
                    )));
                }
                let adjusted = value.wrapping_add(0x8000);
                patch_word(&mut staged, offset, (adjusted >> 16) as u16);
            }
            RelocationKind::MipsLo16 => {
                let value = u32::try_from(address).map_err(|_| {
                    RecompilerError::Relocation(format!(
                        "endereço MIPS LO16 excede 32 bits: 0x{address:X}"
                    ))
                })?;
                if relocation.offset & 3 != 0 {
                    return Err(RecompilerError::Relocation(format!(
                        "offset MIPS LO16 desalinhado: 0x{:X}",
                        relocation.offset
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
    fn resolves_cfg_edges_to_native_fallback_and_external_destinations() {
        use crate::model::{BasicBlock, DecodedInstruction, Symbol};

        let blocks = vec![
            BasicBlock {
                id: 1,
                start_address: 0x1000,
                end_address: 0x1003,
                instruction_addresses: vec![0x1000],
                successors: vec![0x2000, 0x3000, 0x4000],
                predecessors: vec![],
            },
            BasicBlock {
                id: 2,
                start_address: 0x2000,
                end_address: 0x2000,
                instruction_addresses: vec![0x2000],
                successors: vec![],
                predecessors: vec![0x1000],
            },
        ];
        let instructions = vec![DecodedInstruction {
            address: 0x1000,
            bytes: vec![0x10],
            mnemonic: "BRA".into(),
            addressing_mode: crate::model::AddressingMode::Relative8,
            operand: Some(0x2000),
            length: 1,
            is_branch: true,
            is_conditional_branch: true,
            is_call: false,
            is_return: false,
            is_terminator: true,
            delay_slot: false,
            supported_for_lifting: true,
            notes: vec![],
        }];
        let symbols = vec![Symbol {
            name: "external_entry".into(),
            address: 0x4000,
            address_space: AddressSpace::Cpu,
            file_offset: None,
            kind: "function".into(),
            source: "fixture".into(),
            references: vec![0x1000],
        }];
        let fallback = vec![FallbackBlock {
            guest_entry: 0x3000,
            block_id: 3,
            reason: "instrução sintética".into(),
            ir: None,
        }];
        let report =
            resolve_control_flow_links(&blocks, &instructions, &symbols, &[(2, 0x2000)], &fallback);

        assert_eq!(report.block_links.len(), 3);
        assert!(report.block_links.iter().any(|link| {
            link.target_pc == Some(0x2000)
                && link.target_block_id == Some(2)
                && link.resolution == BlockLinkResolution::NativeBlock
        }));
        assert!(report.block_links.iter().any(|link| {
            link.target_pc == Some(0x3000)
                && link.target_block_id == Some(3)
                && link.resolution == BlockLinkResolution::FallbackBlock
        }));
        assert!(report.block_links.iter().any(|link| {
            link.target_pc == Some(0x4000)
                && link.target_symbol.as_deref() == Some("external_entry")
                && link.resolution == BlockLinkResolution::External
        }));
        assert_eq!(report.unresolved.len(), 1);
    }

    #[test]
    fn records_indirect_transfers_without_inventing_a_static_destination() {
        use crate::model::{BasicBlock, DecodedInstruction};
        let block = BasicBlock {
            id: 7,
            start_address: 0x8001_0000,
            end_address: 0x8001_0000,
            instruction_addresses: vec![0x8001_0000],
            successors: vec![],
            predecessors: vec![],
        };
        let instruction = DecodedInstruction {
            address: 0x8001_0000,
            bytes: vec![0x08, 0x00, 0xE0, 0x03],
            mnemonic: "JR".into(),
            addressing_mode: crate::model::AddressingMode::JumpRegister,
            operand: None,
            length: 4,
            is_branch: true,
            is_conditional_branch: false,
            is_call: false,
            is_return: true,
            is_terminator: true,
            delay_slot: true,
            supported_for_lifting: true,
            notes: vec![],
        };
        let report = resolve_control_flow_links(&[block], &[instruction], &[], &[], &[]);
        assert_eq!(report.block_links.len(), 1);
        assert_eq!(report.block_links[0].kind, BlockLinkKind::DynamicTransfer);
        assert_eq!(
            report.block_links[0].resolution,
            BlockLinkResolution::Dynamic
        );
        assert_eq!(
            report.block_links[0].source_instruction_pc,
            Some(0x8001_0000)
        );
        assert_eq!(report.block_links[0].target_pc, None);
    }

    #[test]
    fn detects_indirect_transfers_even_when_operand_contains_pointer_address() {
        use crate::model::{AddressingMode, BasicBlock, DecodedInstruction};

        let block = BasicBlock {
            id: 8,
            start_address: 0xF000,
            end_address: 0xF002,
            instruction_addresses: vec![0xF000],
            successors: vec![],
            predecessors: vec![],
        };
        let instruction = DecodedInstruction {
            address: 0xF000,
            bytes: vec![0x6C, 0x00, 0xF1],
            mnemonic: "JMP".into(),
            addressing_mode: AddressingMode::AbsoluteIndirect,
            operand: Some(0xF100),
            length: 3,
            is_branch: true,
            is_conditional_branch: false,
            is_call: false,
            is_return: false,
            is_terminator: true,
            delay_slot: false,
            supported_for_lifting: true,
            notes: vec![],
        };

        let report = resolve_control_flow_links(&[block], &[instruction], &[], &[], &[]);
        assert_eq!(report.block_links.len(), 1);
        assert_eq!(report.block_links[0].kind, BlockLinkKind::DynamicTransfer);
        assert_eq!(
            report.block_links[0].resolution,
            BlockLinkResolution::Dynamic
        );
        assert_eq!(report.block_links[0].target_pc, None);
    }

    #[test]
    fn records_stack_returns_as_dynamic_transfers() {
        use crate::model::{AddressingMode, BasicBlock, DecodedInstruction};

        let block = BasicBlock {
            id: 9,
            start_address: 0xF100,
            end_address: 0xF100,
            instruction_addresses: vec![0xF100],
            successors: vec![],
            predecessors: vec![],
        };
        let instruction = DecodedInstruction {
            address: 0xF100,
            bytes: vec![0x60],
            mnemonic: "RTS".into(),
            addressing_mode: AddressingMode::Implied,
            operand: None,
            length: 1,
            is_branch: false,
            is_conditional_branch: false,
            is_call: false,
            is_return: true,
            is_terminator: true,
            delay_slot: false,
            supported_for_lifting: true,
            notes: vec![],
        };

        let report = resolve_control_flow_links(&[block], &[instruction], &[], &[], &[]);
        assert_eq!(report.block_links.len(), 1);
        assert_eq!(report.block_links[0].kind, BlockLinkKind::DynamicTransfer);
        assert_eq!(report.block_links[0].source_instruction_pc, Some(0xF100));
    }

    #[test]
    fn applies_absolute_relative_and_mips_relocations() {
        let mut image = vec![0u8; 32];
        image[16..20].copy_from_slice(&0x0C00_0000u32.to_le_bytes());
        image[20..24].copy_from_slice(&0x3C08_0000u32.to_le_bytes());
        image[24..28].copy_from_slice(&0x2508_0000u32.to_le_bytes());
        let symbols = BTreeMap::from([("entry".to_owned(), 0x1234_5678u64)]);
        let relocations = [
            Relocation {
                offset: 0,
                symbol: "entry".into(),
                addend: 0,
                kind: RelocationKind::Absolute32,
            },
            Relocation {
                offset: 4,
                symbol: "entry".into(),
                addend: 0,
                kind: RelocationKind::Absolute64,
            },
            Relocation {
                offset: 12,
                symbol: "entry".into(),
                addend: 0,
                kind: RelocationKind::Relative32,
            },
            Relocation {
                offset: 16,
                symbol: "entry".into(),
                addend: 0,
                kind: RelocationKind::Mips26,
            },
            Relocation {
                offset: 20,
                symbol: "entry".into(),
                addend: 0,
                kind: RelocationKind::MipsHi16,
            },
            Relocation {
                offset: 24,
                symbol: "entry".into(),
                addend: 0,
                kind: RelocationKind::MipsLo16,
            },
        ];
        let report = apply_relocations(&mut image, 0x1234_5674, &relocations, &symbols).unwrap();
        assert_eq!(&image[..4], &0x1234_5678u32.to_le_bytes());
        assert_eq!(&image[4..12], &0x1234_5678u64.to_le_bytes());
        assert_eq!(&image[12..16], &(-12i32).to_le_bytes());
        assert_eq!(
            u32::from_le_bytes(image[16..20].try_into().unwrap()) & 0x03FF_FFFF,
            0x008D_159E
        );
        assert_eq!(
            u32::from_le_bytes(image[20..24].try_into().unwrap()) as u16,
            0x1234
        );
        assert_eq!(
            u32::from_le_bytes(image[24..28].try_into().unwrap()) as u16,
            0x5678
        );
        assert_eq!(report.applied.len(), 6);
    }

    #[test]
    fn does_not_modify_image_when_any_relocation_fails() {
        let mut image = vec![0xAA; 8];
        let before = image.clone();
        let symbols = BTreeMap::from([("known".to_owned(), 0x1234u64)]);
        let relocations = [
            Relocation {
                offset: 0,
                symbol: "known".into(),
                addend: 0,
                kind: RelocationKind::Absolute32,
            },
            Relocation {
                offset: 4,
                symbol: "missing".into(),
                addend: 0,
                kind: RelocationKind::Absolute32,
            },
        ];
        assert!(apply_relocations(&mut image, 0, &relocations, &symbols).is_err());
        assert_eq!(image, before);
    }

    #[test]
    fn rejects_unresolved_symbols_out_of_range_offsets_and_overlaps() {
        let mut image = vec![0u8; 8];
        assert!(
            apply_relocations(
                &mut image,
                0,
                &[Relocation {
                    offset: 0,
                    symbol: "missing".into(),
                    addend: 0,
                    kind: RelocationKind::Absolute32
                }],
                &BTreeMap::new()
            )
            .is_err()
        );
        let symbols = BTreeMap::from([("x".to_owned(), 1u64)]);
        assert!(
            apply_relocations(
                &mut image,
                0,
                &[Relocation {
                    offset: 6,
                    symbol: "x".into(),
                    addend: 0,
                    kind: RelocationKind::Absolute32
                }],
                &symbols
            )
            .is_err()
        );
        assert!(
            apply_relocations(
                &mut image,
                0,
                &[
                    Relocation {
                        offset: 0,
                        symbol: "x".into(),
                        addend: 0,
                        kind: RelocationKind::Absolute32
                    },
                    Relocation {
                        offset: 2,
                        symbol: "x".into(),
                        addend: 0,
                        kind: RelocationKind::Absolute32
                    },
                ],
                &symbols
            )
            .is_err()
        );

        let mut jump = 0x0800_0000u32.to_le_bytes().to_vec();
        let before = jump.clone();
        let target = BTreeMap::from([("jump".to_owned(), 0x1234_5678u64)]);
        assert!(
            apply_relocations(
                &mut jump,
                0x1_1234_5670,
                &[Relocation {
                    offset: 0,
                    symbol: "jump".into(),
                    addend: 0,
                    kind: RelocationKind::Mips26
                }],
                &target,
            )
            .is_err()
        );
        assert_eq!(
            jump, before,
            "falha MIPS26 não pode alterar a imagem original"
        );
    }
}
