use crate::{
    error::RecompilerError,
    model::{AddressingMode as A, DecodedInstruction},
};
use std::collections::{BTreeMap, VecDeque};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Implied,
    Accumulator,
    Immediate,
    ZeroPage,
    ZeroPageX,
    ZeroPageY,
    Absolute,
    AbsoluteX,
    AbsoluteY,
    Indirect,
    IndexedIndirect,
    IndirectIndexed,
    Relative,
}

#[derive(Clone, Copy)]
struct OpcodeInfo {
    mnemonic: &'static str,
    mode: Mode,
    length: u8,
}

const fn op(mnemonic: &'static str, mode: Mode, length: u8) -> OpcodeInfo {
    OpcodeInfo {
        mnemonic,
        mode,
        length,
    }
}

fn opcode_info(code: u8) -> Option<OpcodeInfo> {
    use Mode::*;
    Some(match code {
        0x00 => op("BRK", Implied, 2),
        0x01 => op("ORA", IndexedIndirect, 2),
        0x05 => op("ORA", ZeroPage, 2),
        0x06 => op("ASL", ZeroPage, 2),
        0x08 => op("PHP", Implied, 1),
        0x09 => op("ORA", Immediate, 2),
        0x0A => op("ASL", Accumulator, 1),
        0x0D => op("ORA", Absolute, 3),
        0x0E => op("ASL", Absolute, 3),

        0x10 => op("BPL", Relative, 2),
        0x11 => op("ORA", IndirectIndexed, 2),
        0x15 => op("ORA", ZeroPageX, 2),
        0x16 => op("ASL", ZeroPageX, 2),
        0x18 => op("CLC", Implied, 1),
        0x19 => op("ORA", AbsoluteY, 3),
        0x1D => op("ORA", AbsoluteX, 3),
        0x1E => op("ASL", AbsoluteX, 3),

        0x20 => op("JSR", Absolute, 3),
        0x21 => op("AND", IndexedIndirect, 2),
        0x24 => op("BIT", ZeroPage, 2),
        0x25 => op("AND", ZeroPage, 2),
        0x26 => op("ROL", ZeroPage, 2),
        0x28 => op("PLP", Implied, 1),
        0x29 => op("AND", Immediate, 2),
        0x2A => op("ROL", Accumulator, 1),
        0x2C => op("BIT", Absolute, 3),
        0x2D => op("AND", Absolute, 3),
        0x2E => op("ROL", Absolute, 3),

        0x30 => op("BMI", Relative, 2),
        0x31 => op("AND", IndirectIndexed, 2),
        0x35 => op("AND", ZeroPageX, 2),
        0x36 => op("ROL", ZeroPageX, 2),
        0x38 => op("SEC", Implied, 1),
        0x39 => op("AND", AbsoluteY, 3),
        0x3D => op("AND", AbsoluteX, 3),
        0x3E => op("ROL", AbsoluteX, 3),

        0x40 => op("RTI", Implied, 1),
        0x41 => op("EOR", IndexedIndirect, 2),
        0x45 => op("EOR", ZeroPage, 2),
        0x46 => op("LSR", ZeroPage, 2),
        0x48 => op("PHA", Implied, 1),
        0x49 => op("EOR", Immediate, 2),
        0x4A => op("LSR", Accumulator, 1),
        0x4C => op("JMP", Absolute, 3),
        0x4D => op("EOR", Absolute, 3),
        0x4E => op("LSR", Absolute, 3),

        0x50 => op("BVC", Relative, 2),
        0x51 => op("EOR", IndirectIndexed, 2),
        0x55 => op("EOR", ZeroPageX, 2),
        0x56 => op("LSR", ZeroPageX, 2),
        0x58 => op("CLI", Implied, 1),
        0x59 => op("EOR", AbsoluteY, 3),
        0x5D => op("EOR", AbsoluteX, 3),
        0x5E => op("LSR", AbsoluteX, 3),

        0x60 => op("RTS", Implied, 1),
        0x61 => op("ADC", IndexedIndirect, 2),
        0x65 => op("ADC", ZeroPage, 2),
        0x66 => op("ROR", ZeroPage, 2),
        0x68 => op("PLA", Implied, 1),
        0x69 => op("ADC", Immediate, 2),
        0x6A => op("ROR", Accumulator, 1),
        0x6C => op("JMP", Indirect, 3),
        0x6D => op("ADC", Absolute, 3),
        0x6E => op("ROR", Absolute, 3),

        0x70 => op("BVS", Relative, 2),
        0x71 => op("ADC", IndirectIndexed, 2),
        0x75 => op("ADC", ZeroPageX, 2),
        0x76 => op("ROR", ZeroPageX, 2),
        0x78 => op("SEI", Implied, 1),
        0x79 => op("ADC", AbsoluteY, 3),
        0x7D => op("ADC", AbsoluteX, 3),
        0x7E => op("ROR", AbsoluteX, 3),

        0x81 => op("STA", IndexedIndirect, 2),
        0x84 => op("STY", ZeroPage, 2),
        0x85 => op("STA", ZeroPage, 2),
        0x86 => op("STX", ZeroPage, 2),
        0x88 => op("DEY", Implied, 1),
        0x8A => op("TXA", Implied, 1),
        0x8C => op("STY", Absolute, 3),
        0x8D => op("STA", Absolute, 3),
        0x8E => op("STX", Absolute, 3),

        0x90 => op("BCC", Relative, 2),
        0x91 => op("STA", IndirectIndexed, 2),
        0x94 => op("STY", ZeroPageX, 2),
        0x95 => op("STA", ZeroPageX, 2),
        0x96 => op("STX", ZeroPageY, 2),
        0x98 => op("TYA", Implied, 1),
        0x99 => op("STA", AbsoluteY, 3),
        0x9A => op("TXS", Implied, 1),
        0x9D => op("STA", AbsoluteX, 3),

        0xA0 => op("LDY", Immediate, 2),
        0xA1 => op("LDA", IndexedIndirect, 2),
        0xA2 => op("LDX", Immediate, 2),
        0xA4 => op("LDY", ZeroPage, 2),
        0xA5 => op("LDA", ZeroPage, 2),
        0xA6 => op("LDX", ZeroPage, 2),
        0xA8 => op("TAY", Implied, 1),
        0xA9 => op("LDA", Immediate, 2),
        0xAA => op("TAX", Implied, 1),
        0xAC => op("LDY", Absolute, 3),
        0xAD => op("LDA", Absolute, 3),
        0xAE => op("LDX", Absolute, 3),

        0xB0 => op("BCS", Relative, 2),
        0xB1 => op("LDA", IndirectIndexed, 2),
        0xB4 => op("LDY", ZeroPageX, 2),
        0xB5 => op("LDA", ZeroPageX, 2),
        0xB6 => op("LDX", ZeroPageY, 2),
        0xB8 => op("CLV", Implied, 1),
        0xB9 => op("LDA", AbsoluteY, 3),
        0xBA => op("TSX", Implied, 1),
        0xBC => op("LDY", AbsoluteX, 3),
        0xBD => op("LDA", AbsoluteX, 3),
        0xBE => op("LDX", AbsoluteY, 3),

        0xC0 => op("CPY", Immediate, 2),
        0xC1 => op("CMP", IndexedIndirect, 2),
        0xC4 => op("CPY", ZeroPage, 2),
        0xC5 => op("CMP", ZeroPage, 2),
        0xC6 => op("DEC", ZeroPage, 2),
        0xC8 => op("INY", Implied, 1),
        0xC9 => op("CMP", Immediate, 2),
        0xCA => op("DEX", Implied, 1),
        0xCC => op("CPY", Absolute, 3),
        0xCD => op("CMP", Absolute, 3),
        0xCE => op("DEC", Absolute, 3),

        0xD0 => op("BNE", Relative, 2),
        0xD1 => op("CMP", IndirectIndexed, 2),
        0xD5 => op("CMP", ZeroPageX, 2),
        0xD6 => op("DEC", ZeroPageX, 2),
        0xD8 => op("CLD", Implied, 1),
        0xD9 => op("CMP", AbsoluteY, 3),
        0xDD => op("CMP", AbsoluteX, 3),
        0xDE => op("DEC", AbsoluteX, 3),

        0xE0 => op("CPX", Immediate, 2),
        0xE1 => op("SBC", IndexedIndirect, 2),
        0xE4 => op("CPX", ZeroPage, 2),
        0xE5 => op("SBC", ZeroPage, 2),
        0xE6 => op("INC", ZeroPage, 2),
        0xE8 => op("INX", Implied, 1),
        0xE9 => op("SBC", Immediate, 2),
        0xEA => op("NOP", Implied, 1),
        0xEC => op("CPX", Absolute, 3),
        0xED => op("SBC", Absolute, 3),
        0xEE => op("INC", Absolute, 3),

        0xF0 => op("BEQ", Relative, 2),
        0xF1 => op("SBC", IndirectIndexed, 2),
        0xF5 => op("SBC", ZeroPageX, 2),
        0xF6 => op("INC", ZeroPageX, 2),
        0xF8 => op("SED", Implied, 1),
        0xF9 => op("SBC", AbsoluteY, 3),
        0xFD => op("SBC", AbsoluteX, 3),
        0xFE => op("INC", AbsoluteX, 3),
        _ => return None,
    })
}

fn supports_6507_lifting(mnemonic: &str, mode: A) -> bool {
    let memory = matches!(
        mode,
        A::Direct | A::DirectX | A::DirectY | A::Absolute | A::AbsoluteX | A::AbsoluteY
    );
    match mnemonic {
        "NOP" | "TAX" | "TAY" | "TXA" | "TYA" | "TSX" | "TXS" | "INX" | "DEX" | "INY" | "DEY"
        | "CLC" | "SEC" | "CLI" | "SEI" | "CLD" | "SED" | "CLV" | "PHA" | "PLA" | "PHP" | "PLP" => {
            mode == A::Implied
        }
        "JMP" => matches!(mode, A::Absolute | A::AbsoluteIndirect),
        "JSR" => mode == A::Absolute,
        "RTS" => mode == A::Implied,
        "LDA" | "LDX" | "LDY" | "AND" | "ORA" | "EOR" | "ADC" | "SBC" | "CMP" | "CPX" | "CPY" => {
            mode == A::Immediate8
                || memory
                || matches!(mode, A::DirectIndirectX | A::DirectIndirectY)
        }
        "BIT" => mode == A::Direct || mode == A::Absolute,
        "ASL" | "LSR" | "ROL" | "ROR" => mode == A::Accumulator || memory,
        "INC" | "DEC" => matches!(mode, A::Direct | A::DirectX | A::Absolute | A::AbsoluteX),
        "STA" | "STX" | "STY" => memory || matches!(mode, A::DirectIndirectX | A::DirectIndirectY),
        "BCC" | "BCS" | "BEQ" | "BMI" | "BNE" | "BPL" | "BVC" | "BVS" => mode == A::Relative8,
        _ => false,
    }
}

fn model_mode(mode: Mode) -> A {
    match mode {
        Mode::Implied => A::Implied,
        Mode::Accumulator => A::Accumulator,
        Mode::Immediate => A::Immediate8,
        Mode::ZeroPage => A::Direct,
        Mode::ZeroPageX => A::DirectX,
        Mode::ZeroPageY => A::DirectY,
        Mode::Absolute => A::Absolute,
        Mode::AbsoluteX => A::AbsoluteX,
        Mode::AbsoluteY => A::AbsoluteY,
        Mode::Indirect => A::AbsoluteIndirect,
        Mode::IndexedIndirect => A::DirectIndirectX,
        Mode::IndirectIndexed => A::DirectIndirectY,
        Mode::Relative => A::Relative8,
    }
}

pub fn decode_6507_instruction(
    bytes: &[u8],
    address: u16,
) -> Result<DecodedInstruction, RecompilerError> {
    let opcode = *bytes
        .first()
        .ok_or_else(|| RecompilerError::InvalidInstruction {
            address: address as u64,
            reason: "nenhum byte disponível para decodificar o MOS 6507".into(),
        })?;
    let Some(info) = opcode_info(opcode) else {
        return Ok(DecodedInstruction {
            address: address as u64,
            bytes: vec![opcode],
            mnemonic: "ILL".into(),
            addressing_mode: A::Unknown,
            operand: None,
            length: 1,
            is_branch: false,
            is_conditional_branch: false,
            is_call: false,
            is_return: false,
            is_terminator: false,
            delay_slot: false,
            supported_for_lifting: false,
            notes: vec![format!(
                "Opcode não documentado no conjunto oficial NMOS 6502: 0x{opcode:02X}."
            )],
        });
    };
    if bytes.len() < info.length as usize {
        return Err(RecompilerError::InvalidInstruction {
            address: address as u64,
            reason: format!(
                "{} exige {} byte(s), mas apenas {} estão disponíveis",
                info.mnemonic,
                info.length,
                bytes.len()
            ),
        });
    }

    let raw = &bytes[..info.length as usize];
    let raw16 = if info.length == 3 {
        Some(u16::from_le_bytes([raw[1], raw[2]]))
    } else if info.length == 2 {
        Some(raw[1] as u16)
    } else {
        None
    };
    let operand = match info.mode {
        Mode::Relative => {
            let displacement = raw[1] as i8 as i16;
            Some(
                (address
                    .wrapping_add(info.length as u16)
                    .wrapping_add(displacement as u16)) as i64,
            )
        }
        Mode::Indirect => raw16.map(i64::from),
        _ => raw16.map(i64::from),
    };
    let is_conditional_branch = matches!(
        info.mnemonic,
        "BCC" | "BCS" | "BEQ" | "BMI" | "BNE" | "BPL" | "BVC" | "BVS"
    );
    let is_call = info.mnemonic == "JSR";
    let is_branch = is_conditional_branch || is_call || info.mnemonic == "JMP";
    let is_return = matches!(info.mnemonic, "RTS" | "RTI");
    let is_terminator = is_branch || is_return || info.mnemonic == "BRK";
    // Marca apenas operações cujo lifting parcial possui semântica explícita.
    // Instruções reconhecidas mas ainda não elevadas permanecem no caminho de referência.
    let supported_for_lifting = supports_6507_lifting(info.mnemonic, model_mode(info.mode));

    Ok(DecodedInstruction {
        address: address as u64,
        bytes: raw.to_vec(),
        mnemonic: info.mnemonic.into(),
        addressing_mode: model_mode(info.mode),
        operand,
        length: info.length,
        is_branch,
        is_conditional_branch,
        is_call,
        is_return,
        is_terminator,
        delay_slot: false,
        supported_for_lifting,
        notes: if supported_for_lifting {
            Vec::new()
        } else {
            vec!["Opcode reconhecido, mas esta forma de endereçamento ainda segue no caminho de referência.".into()]
        },
    })
}

/// Decodifica os opcodes oficiais em sequência, útil para diagnóstico de trechos.
pub fn decode_6507(
    bytes: &[u8],
    start_address: u64,
    max_instructions: usize,
) -> Result<Vec<DecodedInstruction>, RecompilerError> {
    let mut result = Vec::new();
    let mut offset = 0usize;
    while offset < bytes.len() && result.len() < max_instructions {
        let address = (start_address as u16).wrapping_add(offset as u16);
        let instruction = decode_6507_instruction(&bytes[offset..], address)?;
        offset = offset.saturating_add(instruction.length as usize);
        result.push(instruction);
    }
    Ok(result)
}

/// Percorre apenas instruções alcançáveis a partir do vetor RESET do cartucho.
pub fn decode_6507_reachable(
    rom: &[u8],
    entry: u16,
    max_code_bytes: usize,
    max_instructions: usize,
) -> Result<(Vec<DecodedInstruction>, Vec<String>), RecompilerError> {
    if max_code_bytes == 0 || max_instructions == 0 {
        return Err(RecompilerError::InvalidConfiguration(
            "limites de descoberta Atari 2600 precisam ser maiores que zero".into(),
        ));
    }
    if !matches!(rom.len(), 2048 | 4096) {
        return Err(RecompilerError::Unsupported(
            "descoberta alcançável 6507 exige cartucho fixo de 2 KiB ou 4 KiB".into(),
        ));
    }

    let mut queue = VecDeque::from([entry]);
    let mut decoded = BTreeMap::<u16, DecodedInstruction>::new();
    let mut warnings = Vec::new();
    let mut consumed = 0usize;

    'discovery: while let Some(mut pc) = queue.pop_front() {
        loop {
            if decoded.contains_key(&pc) {
                break;
            }
            if decoded.len() >= max_instructions {
                warnings.push(format!(
                    "Descoberta Atari 2600 interrompida pelo limite max_instructions={max_instructions}; resultado parcial."
                ));
                break 'discovery;
            }
            if consumed >= max_code_bytes {
                warnings.push(format!(
                    "Descoberta Atari 2600 interrompida pelo limite max_code_bytes={max_code_bytes}; resultado parcial."
                ));
                break 'discovery;
            }

            let Some(offset) =
                crate::platforms::atari2600::memory::cartridge_rom_offset(pc, rom.len())
            else {
                warnings.push(format!(
                    "Fluxo chegou a 0x{pc:04X}, fora da janela do cartucho; código em RAM/TIA/RIOT exige runtime."
                ));
                break;
            };
            let first = rom[offset];
            let Some(info) = opcode_info(first) else {
                let instruction = decode_6507_instruction(&[first], pc)?;
                decoded.insert(pc, instruction);
                consumed += 1;
                warnings.push(format!(
                    "Opcode não oficial 0x{first:02X} encontrado em 0x{pc:04X}; instrução preservada como ILL."
                ));
                // O comprimento de opcodes não oficiais varia; não avance um byte
                // e invente uma nova instrução a partir do operando seguinte.
                break;
            };

            let mut bytes = Vec::with_capacity(info.length as usize);
            for index in 0..info.length as u16 {
                let fetch_pc = pc.wrapping_add(index);
                let Some(fetch_offset) =
                    crate::platforms::atari2600::memory::cartridge_rom_offset(fetch_pc, rom.len())
                else {
                    break;
                };
                bytes.push(rom[fetch_offset]);
            }
            if bytes.len() < info.length as usize {
                warnings.push(format!(
                    "Instrução em 0x{pc:04X} cruza para uma região não-cartucho; decodificação interrompida."
                ));
                break;
            }
            let instruction = decode_6507_instruction(&bytes, pc)?;
            consumed = consumed.saturating_add(instruction.length as usize);
            let next = pc.wrapping_add(instruction.length as u16);
            decoded.insert(pc, instruction.clone());

            if instruction.is_return || instruction.mnemonic == "BRK" {
                break;
            }
            if instruction.is_branch {
                if instruction.mnemonic == "JMP"
                    && instruction.addressing_mode == crate::model::AddressingMode::AbsoluteIndirect
                {
                    warnings.push(format!(
                        "JMP indireto em 0x{pc:04X} depende de ponteiro em memória; alvo não presumido."
                    ));
                    break;
                }
                match instruction.operand {
                    Some(target) => {
                        queue.push_back(target as u16);
                        if instruction.is_conditional_branch || instruction.is_call {
                            queue.push_back(next);
                        }
                    }
                    None => warnings.push(format!(
                        "JMP indireto em 0x{pc:04X} depende de ponteiro em memória; alvo não presumido."
                    )),
                }
                break;
            }
            pc = next;
        }
    }

    let instructions = decoded.into_values().collect::<Vec<_>>();
    if instructions.is_empty() {
        return Err(RecompilerError::InvalidFormat(
            "nenhuma instrução Atari 2600 alcançável foi encontrada a partir do vetor RESET".into(),
        ));
    }
    warnings.sort();
    warnings.dedup();
    Ok((instructions, warnings))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_enduro_entry_sequence_from_reset_vector() {
        // SEI; CLD; LDX #$FF; TXS; LDA #$00
        let code = [0x78, 0xD8, 0xA2, 0xFF, 0x9A, 0xA9, 0x00];
        let decoded = decode_6507(&code, 0xF000, 5).unwrap();
        assert_eq!(
            decoded
                .iter()
                .map(|i| i.mnemonic.as_str())
                .collect::<Vec<_>>(),
            vec!["SEI", "CLD", "LDX", "TXS", "LDA"]
        );
        assert_eq!(decoded[2].operand, Some(0xFF));
        assert_eq!(decoded[4].operand, Some(0));
    }

    #[test]
    fn computes_relative_branch_target_using_6502_pc_plus_length() {
        let decoded = decode_6507(&[0xD0, 0xFC], 0xF000, 1).unwrap();
        assert_eq!(decoded[0].operand, Some(0xEFFE));
        assert!(decoded[0].is_conditional_branch);
    }

    #[test]
    fn decodes_absolute_and_indirect_jumps_distinctly() {
        let direct = decode_6507(&[0x4C, 0x00, 0xF0], 0xF000, 1).unwrap();
        let indirect = decode_6507(&[0x6C, 0xFC, 0xFF], 0xF000, 1).unwrap();
        assert_eq!(direct[0].operand, Some(0xF000));
        assert_eq!(indirect[0].operand, Some(0xFFFC));
    }

    #[test]
    fn reachable_decoder_does_not_treat_indirect_pointer_slot_as_jump_target() {
        let mut rom = vec![0xEA; 4096];
        rom[0..3].copy_from_slice(&[0x6C, 0x9B, 0xF1]); // JMP ($F19B)
        rom[0x19B..0x19D].copy_from_slice(&0xF100u16.to_le_bytes());
        rom[4090..4092].copy_from_slice(&0xF000u16.to_le_bytes());
        rom[4092..4094].copy_from_slice(&0xF000u16.to_le_bytes());
        rom[4094..4096].copy_from_slice(&0xF000u16.to_le_bytes());
        let (instructions, warnings) = decode_6507_reachable(&rom, 0xF000, 64, 64).unwrap();
        assert_eq!(instructions.len(), 1);
        assert_eq!(instructions[0].operand, Some(0xF19B));
        assert!(
            warnings
                .iter()
                .any(|warning| warning.contains("JMP indireto")
                    && warning.contains("alvo não presumido"))
        );
    }

    #[test]
    fn flags_unofficial_opcodes_instead_of_inventing_length_or_semantics() {
        let decoded = decode_6507(&[0x02, 0xEA], 0xF000, 2).unwrap();
        assert_eq!(decoded[0].mnemonic, "ILL");
        assert!(!decoded[0].supported_for_lifting);
    }

    #[test]
    fn reachable_walk_stops_instead_of_guessing_length_for_undocumented_opcode() {
        let mut rom = vec![0xEA; 4096];
        // RESET=$F000; opcode $02 é não oficial. O byte seguinte não deve ser
        // interpretado como uma nova instrução por não conhecermos seu tamanho.
        rom[0] = 0x02;
        rom[1] = 0xA9;
        rom[2] = 0x44;
        rom[4090..4092].copy_from_slice(&0xF000u16.to_le_bytes());
        rom[4092..4094].copy_from_slice(&0xF000u16.to_le_bytes());
        rom[4094..4096].copy_from_slice(&0xF000u16.to_le_bytes());
        let (instructions, warnings) = decode_6507_reachable(&rom, 0xF000, 32, 32).unwrap();
        assert_eq!(instructions.len(), 1);
        assert_eq!(instructions[0].mnemonic, "ILL");
        assert!(
            warnings
                .iter()
                .any(|warning| warning.contains("Opcode não oficial"))
        );
    }

    #[test]
    fn marks_only_the_explicitly_lifted_subset() {
        let lda = decode_6507(&[0xA9, 0x2A], 0xF000, 1).unwrap();
        let sta = decode_6507(&[0x85, 0x80], 0xF000, 1).unwrap();
        let asl = decode_6507(&[0x0A], 0xF000, 1).unwrap();
        let lsr = decode_6507(&[0x4A], 0xF000, 1).unwrap();
        let bit = decode_6507(&[0x24, 0x10], 0xF000, 1).unwrap();
        let indirect_jmp = decode_6507(&[0x6C, 0xFC, 0xFF], 0xF000, 1).unwrap();
        assert!(lda[0].supported_for_lifting);
        assert!(sta[0].supported_for_lifting);
        assert!(asl[0].supported_for_lifting);
        assert!(lsr[0].supported_for_lifting);
        assert!(bit[0].supported_for_lifting);
        // JMP ($addr) é elevado para BranchIndirect; o alvo continua dinâmico.
        assert!(indirect_jmp[0].supported_for_lifting);
    }

    #[test]
    fn metadata_exists_for_all_256_opcode_bytes() {
        for opcode in 0u8..=255 {
            assert!(decode_6507_instruction(&[opcode, 0, 0], 0xF000).is_ok());
        }
    }
}
