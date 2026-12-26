use crate::model::{
    AddressSpace, ConsoleTarget, DecodedInstruction, ExecutableSection, ProgramImage, Symbol,
};
use std::collections::BTreeMap;

/// API histórica: assume que o endereço virtual das seções pertence ao espaço
/// de endereçamento do PSX. Novos chamadores devem informar a imagem completa.
pub fn discover_symbols(
    instructions: &[DecodedInstruction],
    bytes: &[u8],
    sections: &[ExecutableSection],
) -> Vec<Symbol> {
    discover_symbols_inner(instructions, bytes, sections, ConsoleTarget::Psx, None)
}

pub fn discover_symbols_for_image(
    instructions: &[DecodedInstruction],
    bytes: &[u8],
    image: &ProgramImage,
) -> Vec<Symbol> {
    discover_symbols_inner(
        instructions,
        bytes,
        &image.sections,
        image.target,
        Some(image.entry_point),
    )
}

fn discover_symbols_inner(
    instructions: &[DecodedInstruction],
    bytes: &[u8],
    sections: &[ExecutableSection],
    target: ConsoleTarget,
    entry_point: Option<u64>,
) -> Vec<Symbol> {
    let mut references: BTreeMap<u64, (Vec<u64>, bool)> = BTreeMap::new();
    for instruction in instructions {
        if !instruction.is_branch || instruction.operand.is_none() {
            continue;
        }
        if target == ConsoleTarget::Atari2600
            && instruction.mnemonic == "JMP"
            && instruction.addressing_mode == crate::model::AddressingMode::AbsoluteIndirect
        {
            // O operando é a localização do ponteiro em memória, não o destino.
            continue;
        }
        let destination = instruction.operand.unwrap() as u64;
        // Mantém referências estáticas mesmo quando o destino ainda não foi
        // decodificado: isso identifica funções fora do recorte de descoberta.
        let item = references.entry(destination).or_default();
        item.0.push(instruction.address);
        item.1 |= instruction.is_call;
    }

    let mut symbols = Vec::new();
    if let Some(entry) = entry_point.filter(|address| *address != 0) {
        symbols.push(Symbol {
            name: format!("entry_{entry:08X}"),
            address: entry,
            address_space: AddressSpace::Cpu,
            file_offset: None,
            kind: "function".into(),
            source: "ponto de entrada declarado pelo executável".into(),
            references: Vec::new(),
        });
    }

    for (address, (mut callers, called_as_function)) in references {
        callers.sort_unstable();
        callers.dedup();
        let kind = if called_as_function {
            "function"
        } else {
            "label"
        };
        let prefix = if called_as_function { "sub" } else { "loc" };
        symbols.push(Symbol {
            name: format!("{prefix}_{address:08X}"),
            address,
            address_space: AddressSpace::Cpu,
            file_offset: None,
            kind: kind.into(),
            source: if called_as_function {
                "destino de chamada direta"
            } else {
                "destino de fluxo de controle"
            }
            .into(),
            references: callers,
        });
    }

    for section in sections {
        let section_address_space = if target == ConsoleTarget::Snes {
            AddressSpace::FileOffset
        } else {
            AddressSpace::Cpu
        };
        let section_address = if target == ConsoleTarget::Snes {
            section.file_offset
        } else {
            section.virtual_address
        };
        if section.memory_size > 0 {
            symbols.push(Symbol {
                name: format!("section_{}", sanitize_symbol_name(&section.name)),
                address: section_address,
                address_space: section_address_space,
                file_offset: (section.file_size > 0).then_some(section.file_offset),
                kind: "section".into(),
                source: format!("seção '{}' declarada no formato", section.name),
                references: Vec::new(),
            });
        }

        let Ok(start) = usize::try_from(section.file_offset) else {
            continue;
        };
        if start >= bytes.len() || section.file_size == 0 {
            continue;
        }
        let available = bytes.len().saturating_sub(start) as u64;
        let len = section.file_size.min(available).min(usize::MAX as u64) as usize;
        let data = &bytes[start..start + len];
        let mut cursor = 0usize;
        while cursor < data.len() {
            if data[cursor].is_ascii_graphic() || data[cursor] == b' ' {
                let begin = cursor;
                while cursor < data.len()
                    && (data[cursor].is_ascii_graphic() || data[cursor] == b' ')
                {
                    cursor += 1;
                }
                if cursor - begin >= 4 && cursor < data.len() && data[cursor] == 0 {
                    if let Ok(value) = std::str::from_utf8(&data[begin..cursor]) {
                        let file_offset = section.file_offset.saturating_add(begin as u64);
                        let address = if target == ConsoleTarget::Snes {
                            file_offset
                        } else {
                            section.virtual_address.saturating_add(begin as u64)
                        };
                        symbols.push(Symbol {
                            name: value.chars().take(48).collect(),
                            address,
                            address_space: section_address_space,
                            file_offset: Some(file_offset),
                            kind: "string".into(),
                            source: "sequência ASCII terminada em NUL".into(),
                            references: Vec::new(),
                        });
                    }
                }
            }
            cursor += 1;
        }
    }

    symbols.sort_by(|left, right| {
        (
            left.address_space,
            left.address,
            left.kind.as_str(),
            left.name.as_str(),
        )
            .cmp(&(
                right.address_space,
                right.address,
                right.kind.as_str(),
                right.name.as_str(),
            ))
    });
    let mut merged: Vec<Symbol> = Vec::with_capacity(symbols.len());
    for mut symbol in symbols {
        if let Some(existing) = merged.last_mut() {
            if existing.address_space == symbol.address_space
                && existing.address == symbol.address
                && existing.kind == symbol.kind
            {
                existing.references.append(&mut symbol.references);
                existing.references.sort_unstable();
                existing.references.dedup();
                if existing.file_offset.is_none() {
                    existing.file_offset = symbol.file_offset;
                }
                continue;
            }
        }
        symbol.references.sort_unstable();
        symbol.references.dedup();
        merged.push(symbol);
    }
    merged
}

fn sanitize_symbol_name(value: &str) -> String {
    let mut result = String::new();
    for character in value.chars() {
        if character.is_ascii_alphanumeric() || character == '_' {
            result.push(character);
        } else if !result.ends_with('_') {
            result.push('_');
        }
        if result.len() >= 40 {
            break;
        }
    }
    let trimmed = result.trim_matches('_');
    if trimmed.is_empty() {
        "unnamed".into()
    } else {
        trimmed.to_ascii_lowercase()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{AddressingMode, DecodedInstruction};

    #[test]
    fn extracts_strings_only_when_terminated_and_long_enough() {
        let bytes = b"\0HELLO WORLD\0abc\0NO NULL";
        let section = ExecutableSection {
            name: "data".into(),
            file_offset: 0,
            file_size: bytes.len() as u64,
            virtual_address: 0x1000,
            memory_size: bytes.len() as u64,
            executable: false,
            writable: true,
            notes: vec![],
        };
        let symbols = discover_symbols(&[], bytes, &[section]);
        assert!(
            symbols
                .iter()
                .any(|symbol| symbol.name == "HELLO WORLD" && symbol.address == 0x1001)
        );
        assert!(!symbols.iter().any(|symbol| symbol.name == "abc"));
        assert!(!symbols.iter().any(|symbol| symbol.name == "NO NULL"));
        assert_eq!(
            symbols
                .iter()
                .find(|symbol| symbol.name == "HELLO WORLD")
                .unwrap()
                .file_offset,
            Some(1)
        );
    }

    #[test]
    fn direct_calls_become_function_symbols_and_branches_become_labels() {
        let instructions = vec![
            DecodedInstruction {
                address: 0x1000,
                bytes: vec![0],
                mnemonic: "JAL".into(),
                addressing_mode: AddressingMode::JumpRegister,
                operand: Some(0x2000),
                length: 4,
                is_branch: true,
                is_conditional_branch: false,
                is_call: true,
                is_return: false,
                is_terminator: true,
                delay_slot: true,
                supported_for_lifting: true,
                notes: vec![],
            },
            DecodedInstruction {
                address: 0x1004,
                bytes: vec![0],
                mnemonic: "BEQ".into(),
                addressing_mode: AddressingMode::Relative16,
                operand: Some(0x3000),
                length: 4,
                is_branch: true,
                is_conditional_branch: true,
                is_call: false,
                is_return: false,
                is_terminator: true,
                delay_slot: true,
                supported_for_lifting: true,
                notes: vec![],
            },
        ];
        let symbols = discover_symbols(&instructions, &[], &[]);
        assert!(
            symbols
                .iter()
                .any(|symbol| symbol.address == 0x2000 && symbol.kind == "function")
        );
        assert!(
            symbols
                .iter()
                .any(|symbol| symbol.address == 0x3000 && symbol.kind == "label")
        );
    }

    #[test]
    fn atari_indirect_jump_pointer_slot_is_not_a_function_or_label_symbol() {
        let instruction = DecodedInstruction {
            address: 0xF000,
            bytes: vec![0x6C, 0xFC, 0xFF],
            mnemonic: "JMP".into(),
            addressing_mode: AddressingMode::AbsoluteIndirect,
            operand: Some(0xFFFC),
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
        let image = ProgramImage {
            target: ConsoleTarget::Atari2600,
            entry_point: 0xF000,
            sections: vec![],
            warnings: vec![],
            source_sha256: String::new(),
        };
        let symbols = discover_symbols_for_image(&[instruction], &[], &image);
        assert!(!symbols.iter().any(|symbol| symbol.address == 0xFFFC));
    }

    #[test]
    fn merges_call_references_into_the_declared_entry_symbol() {
        let instruction = DecodedInstruction {
            address: 0x1000,
            bytes: vec![0; 4],
            mnemonic: "JAL".into(),
            addressing_mode: AddressingMode::JumpRegister,
            operand: Some(0x2000),
            length: 4,
            is_branch: true,
            is_conditional_branch: false,
            is_call: true,
            is_return: false,
            is_terminator: true,
            delay_slot: true,
            supported_for_lifting: true,
            notes: vec![],
        };
        let image = ProgramImage {
            target: ConsoleTarget::Psx,
            entry_point: 0x2000,
            sections: vec![],
            warnings: vec![],
            source_sha256: String::new(),
        };
        let symbols = discover_symbols_for_image(&[instruction], &[], &image);
        let entry = symbols
            .iter()
            .find(|symbol| symbol.name == "entry_00002000")
            .unwrap();
        assert_eq!(entry.references, vec![0x1000]);
    }

    #[test]
    fn snes_strings_keep_file_offsets_instead_of_fake_linear_cpu_addresses() {
        let mut bytes = vec![0u8; 0x200];
        bytes.extend_from_slice(b"HELLO\0");
        let image = ProgramImage {
            target: ConsoleTarget::Snes,
            entry_point: 0x008000,
            sections: vec![ExecutableSection {
                name: "rom".into(),
                file_offset: 0x200,
                file_size: 6,
                virtual_address: 0,
                memory_size: 0x8000,
                executable: true,
                writable: false,
                notes: vec![],
            }],
            warnings: vec![],
            source_sha256: String::new(),
        };
        let symbols = discover_symbols_for_image(&[], &bytes, &image);
        assert!(symbols.iter().any(|symbol| symbol.name == "HELLO"
            && symbol.address == 0x200
            && symbol.address_space == AddressSpace::FileOffset
            && symbol.file_offset == Some(0x200)));
    }

    #[test]
    fn entry_point_is_a_function_symbol() {
        let image = ProgramImage {
            target: ConsoleTarget::Psx,
            entry_point: 0x8001_0000,
            sections: vec![],
            warnings: vec![],
            source_sha256: String::new(),
        };
        let symbols = discover_symbols_for_image(&[], &[], &image);
        assert!(
            symbols
                .iter()
                .any(|symbol| symbol.name == "entry_80010000" && symbol.kind == "function")
        );
    }
}
