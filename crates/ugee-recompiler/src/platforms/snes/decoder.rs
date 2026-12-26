use crate::{
    error::RecompilerError,
    model::{AddressingMode as A, DecodedInstruction},
};

#[derive(Clone, Copy, Debug)]
pub struct Decode65816Config {
    pub accumulator_8bit: bool,
    pub index_8bit: bool,
    pub emulation_mode: bool,
}
impl Default for Decode65816Config {
    fn default() -> Self {
        Self {
            accumulator_8bit: true,
            index_8bit: true,
            emulation_mode: true,
        }
    }
}

const ROWS: [[(&str, A); 16]; 16] = [
    [
        ("BRK", A::Immediate8),
        ("ORA", A::DirectIndirectX),
        ("COP", A::Immediate8),
        ("ORA", A::StackRelative),
        ("TSB", A::Direct),
        ("ORA", A::Direct),
        ("ASL", A::Direct),
        ("ORA", A::DirectLongIndirect),
        ("PHP", A::Implied),
        ("ORA", A::ImmediateM),
        ("ASL", A::Accumulator),
        ("PHD", A::Implied),
        ("TSB", A::Absolute),
        ("ORA", A::Absolute),
        ("ASL", A::Absolute),
        ("ORA", A::AbsoluteLong),
    ],
    [
        ("BPL", A::Relative8),
        ("ORA", A::DirectIndirectY),
        ("ORA", A::DirectIndirect),
        ("ORA", A::StackRelativeIndirectY),
        ("TRB", A::Direct),
        ("ORA", A::DirectX),
        ("ASL", A::DirectX),
        ("ORA", A::DirectLongIndirectY),
        ("CLC", A::Implied),
        ("ORA", A::AbsoluteY),
        ("INC", A::Accumulator),
        ("TCS", A::Implied),
        ("TRB", A::Absolute),
        ("ORA", A::AbsoluteX),
        ("ASL", A::AbsoluteX),
        ("ORA", A::AbsoluteLongX),
    ],
    [
        ("JSR", A::Absolute),
        ("AND", A::DirectIndirectX),
        ("JSL", A::AbsoluteLong),
        ("AND", A::StackRelative),
        ("BIT", A::Direct),
        ("AND", A::Direct),
        ("ROL", A::Direct),
        ("AND", A::DirectLongIndirect),
        ("PLP", A::Implied),
        ("AND", A::ImmediateM),
        ("ROL", A::Accumulator),
        ("PLD", A::Implied),
        ("BIT", A::Absolute),
        ("AND", A::Absolute),
        ("ROL", A::Absolute),
        ("AND", A::AbsoluteLong),
    ],
    [
        ("BMI", A::Relative8),
        ("AND", A::DirectIndirectY),
        ("AND", A::DirectIndirect),
        ("AND", A::StackRelativeIndirectY),
        ("BIT", A::DirectX),
        ("AND", A::DirectX),
        ("ROL", A::DirectX),
        ("AND", A::DirectLongIndirectY),
        ("SEC", A::Implied),
        ("AND", A::AbsoluteY),
        ("DEC", A::Accumulator),
        ("TSC", A::Implied),
        ("BIT", A::AbsoluteX),
        ("AND", A::AbsoluteX),
        ("ROL", A::AbsoluteX),
        ("AND", A::AbsoluteLongX),
    ],
    [
        ("RTI", A::Implied),
        ("EOR", A::DirectIndirectX),
        ("WDM", A::Immediate8),
        ("EOR", A::StackRelative),
        ("MVP", A::BlockMove),
        ("EOR", A::Direct),
        ("LSR", A::Direct),
        ("EOR", A::DirectLongIndirect),
        ("PHA", A::Implied),
        ("EOR", A::ImmediateM),
        ("LSR", A::Accumulator),
        ("PHK", A::Implied),
        ("JMP", A::Absolute),
        ("EOR", A::Absolute),
        ("LSR", A::Absolute),
        ("EOR", A::AbsoluteLong),
    ],
    [
        ("BVC", A::Relative8),
        ("EOR", A::DirectIndirectY),
        ("EOR", A::DirectIndirect),
        ("EOR", A::StackRelativeIndirectY),
        ("MVN", A::BlockMove),
        ("EOR", A::DirectX),
        ("LSR", A::DirectX),
        ("EOR", A::DirectLongIndirectY),
        ("CLI", A::Implied),
        ("EOR", A::AbsoluteY),
        ("PHY", A::Implied),
        ("TCD", A::Implied),
        ("JML", A::AbsoluteLong),
        ("EOR", A::AbsoluteX),
        ("LSR", A::AbsoluteX),
        ("EOR", A::AbsoluteLongX),
    ],
    [
        ("RTS", A::Implied),
        ("ADC", A::DirectIndirectX),
        ("PER", A::Relative16),
        ("ADC", A::StackRelative),
        ("STZ", A::Direct),
        ("ADC", A::Direct),
        ("ROR", A::Direct),
        ("ADC", A::DirectLongIndirect),
        ("PLA", A::Implied),
        ("ADC", A::ImmediateM),
        ("ROR", A::Accumulator),
        ("RTL", A::Implied),
        ("JMP", A::AbsoluteIndirect),
        ("ADC", A::Absolute),
        ("ROR", A::Absolute),
        ("ADC", A::AbsoluteLong),
    ],
    [
        ("BVS", A::Relative8),
        ("ADC", A::DirectIndirectY),
        ("ADC", A::DirectIndirect),
        ("ADC", A::StackRelativeIndirectY),
        ("STZ", A::DirectX),
        ("ADC", A::DirectX),
        ("ROR", A::DirectX),
        ("ADC", A::DirectLongIndirectY),
        ("SEI", A::Implied),
        ("ADC", A::AbsoluteY),
        ("PLY", A::Implied),
        ("TDC", A::Implied),
        ("JMP", A::AbsoluteIndexedIndirect),
        ("ADC", A::AbsoluteX),
        ("ROR", A::AbsoluteX),
        ("ADC", A::AbsoluteLongX),
    ],
    [
        ("BRA", A::Relative8),
        ("STA", A::DirectIndirectX),
        ("BRL", A::Relative16),
        ("STA", A::StackRelative),
        ("STY", A::Direct),
        ("STA", A::Direct),
        ("STX", A::Direct),
        ("STA", A::DirectLongIndirect),
        ("DEY", A::Implied),
        ("BIT", A::ImmediateM),
        ("TXA", A::Implied),
        ("PHB", A::Implied),
        ("STY", A::Absolute),
        ("STA", A::Absolute),
        ("STX", A::Absolute),
        ("STA", A::AbsoluteLong),
    ],
    [
        ("BCC", A::Relative8),
        ("STA", A::DirectIndirectY),
        ("STA", A::DirectIndirect),
        ("STA", A::StackRelativeIndirectY),
        ("STY", A::DirectX),
        ("STA", A::DirectX),
        ("STX", A::DirectY),
        ("STA", A::DirectLongIndirectY),
        ("TYA", A::Implied),
        ("STA", A::AbsoluteY),
        ("TXS", A::Implied),
        ("TXY", A::Implied),
        ("STZ", A::Absolute),
        ("STA", A::AbsoluteX),
        ("STZ", A::AbsoluteX),
        ("STA", A::AbsoluteLongX),
    ],
    [
        ("LDY", A::ImmediateX),
        ("LDA", A::DirectIndirectX),
        ("LDX", A::ImmediateX),
        ("LDA", A::StackRelative),
        ("LDY", A::Direct),
        ("LDA", A::Direct),
        ("LDX", A::Direct),
        ("LDA", A::DirectLongIndirect),
        ("TAY", A::Implied),
        ("LDA", A::ImmediateM),
        ("TAX", A::Implied),
        ("PLB", A::Implied),
        ("LDY", A::Absolute),
        ("LDA", A::Absolute),
        ("LDX", A::Absolute),
        ("LDA", A::AbsoluteLong),
    ],
    [
        ("BCS", A::Relative8),
        ("LDA", A::DirectIndirectY),
        ("LDA", A::DirectIndirect),
        ("LDA", A::StackRelativeIndirectY),
        ("LDY", A::DirectX),
        ("LDA", A::DirectX),
        ("LDX", A::DirectY),
        ("LDA", A::DirectLongIndirectY),
        ("CLV", A::Implied),
        ("LDA", A::AbsoluteY),
        ("TSX", A::Implied),
        ("TYX", A::Implied),
        ("LDY", A::AbsoluteX),
        ("LDA", A::AbsoluteX),
        ("LDX", A::AbsoluteY),
        ("LDA", A::AbsoluteLongX),
    ],
    [
        ("CPY", A::ImmediateX),
        ("CMP", A::DirectIndirectX),
        ("REP", A::Immediate8),
        ("CMP", A::StackRelative),
        ("CPY", A::Direct),
        ("CMP", A::Direct),
        ("DEC", A::Direct),
        ("CMP", A::DirectLongIndirect),
        ("INY", A::Implied),
        ("CMP", A::ImmediateM),
        ("DEX", A::Implied),
        ("WAI", A::Implied),
        ("CPY", A::Absolute),
        ("CMP", A::Absolute),
        ("DEC", A::Absolute),
        ("CMP", A::AbsoluteLong),
    ],
    [
        ("BNE", A::Relative8),
        ("CMP", A::DirectIndirectY),
        ("CMP", A::DirectIndirect),
        ("CMP", A::StackRelativeIndirectY),
        ("PEI", A::Direct),
        ("CMP", A::DirectX),
        ("DEC", A::DirectX),
        ("CMP", A::DirectLongIndirectY),
        ("CLD", A::Implied),
        ("CMP", A::AbsoluteY),
        ("PHX", A::Implied),
        ("STP", A::Implied),
        ("JMP", A::AbsoluteIndirectLong),
        ("CMP", A::AbsoluteX),
        ("DEC", A::AbsoluteX),
        ("CMP", A::AbsoluteLongX),
    ],
    [
        ("CPX", A::ImmediateX),
        ("SBC", A::DirectIndirectX),
        ("SEP", A::Immediate8),
        ("SBC", A::StackRelative),
        ("CPX", A::Direct),
        ("SBC", A::Direct),
        ("INC", A::Direct),
        ("SBC", A::DirectLongIndirect),
        ("INX", A::Implied),
        ("SBC", A::ImmediateM),
        ("NOP", A::Implied),
        ("XBA", A::Implied),
        ("CPX", A::Absolute),
        ("SBC", A::Absolute),
        ("INC", A::Absolute),
        ("SBC", A::AbsoluteLong),
    ],
    [
        ("BEQ", A::Relative8),
        ("SBC", A::DirectIndirectY),
        ("SBC", A::DirectIndirect),
        ("SBC", A::StackRelativeIndirectY),
        ("PEA", A::Immediate16),
        ("SBC", A::DirectX),
        ("INC", A::DirectX),
        ("SBC", A::DirectLongIndirectY),
        ("SED", A::Implied),
        ("SBC", A::AbsoluteY),
        ("PLX", A::Implied),
        ("XCE", A::Implied),
        ("JSR", A::AbsoluteIndexedIndirect),
        ("SBC", A::AbsoluteX),
        ("INC", A::AbsoluteX),
        ("SBC", A::AbsoluteLongX),
    ],
];

fn instruction_length(mode: A, cfg: Decode65816Config) -> usize {
    match mode {
        A::Implied | A::Accumulator => 1,
        A::Immediate8
        | A::Direct
        | A::DirectX
        | A::DirectY
        | A::DirectIndirect
        | A::DirectIndirectX
        | A::DirectIndirectY
        | A::DirectLongIndirect
        | A::DirectLongIndirectY
        | A::StackRelative
        | A::StackRelativeIndirectY
        | A::Relative8 => 2,
        A::ImmediateM => {
            if cfg.emulation_mode || cfg.accumulator_8bit {
                2
            } else {
                3
            }
        }
        A::ImmediateX => {
            if cfg.emulation_mode || cfg.index_8bit {
                2
            } else {
                3
            }
        }
        A::Absolute
        | A::AbsoluteX
        | A::AbsoluteY
        | A::AbsoluteIndirect
        | A::AbsoluteIndexedIndirect
        | A::AbsoluteIndirectLong
        | A::Relative16
        | A::Immediate16
        | A::BlockMove => 3,
        A::AbsoluteLong | A::AbsoluteLongX => 4,
        _ => 1,
    }
}

pub fn decode_65816(
    bytes: &[u8],
    start_address: u64,
    cfg: Decode65816Config,
    max_instructions: usize,
) -> Result<Vec<DecodedInstruction>, RecompilerError> {
    let mut cfg = cfg;
    // No modo de emulação E=1, M e X são sempre 1 independentemente
    // dos valores solicitados pelo chamador.
    if cfg.emulation_mode {
        cfg.accumulator_8bit = true;
        cfg.index_8bit = true;
    }
    let mut out = Vec::new();
    let mut offset = 0usize;
    while offset < bytes.len() && out.len() < max_instructions {
        let opcode = bytes[offset] as usize;
        let (mnemonic, mode) = ROWS[opcode >> 4][opcode & 0x0F];
        let len = instruction_length(mode, cfg);
        if offset + len > bytes.len() {
            return Err(RecompilerError::InvalidInstruction {
                address: start_address + offset as u64,
                reason: format!(
                    "{} exige {len} bytes, restam {}",
                    mnemonic,
                    bytes.len() - offset
                ),
            });
        }
        let raw = &bytes[offset..offset + len];
        let raw_value = match len {
            2 => Some(raw[1] as u16 as i64),
            3 => Some(u16::from_le_bytes([raw[1], raw[2]]) as i64),
            4 => Some((raw[1] as u32 | ((raw[2] as u32) << 8) | ((raw[3] as u32) << 16)) as i64),
            _ => None,
        };
        let address = start_address + offset as u64;
        let is_call = matches!(mnemonic, "JSR" | "JSL");
        let is_branch = is_call
            || matches!(
                mnemonic,
                "BPL"
                    | "BMI"
                    | "BVC"
                    | "BVS"
                    | "BRA"
                    | "BRL"
                    | "BCC"
                    | "BCS"
                    | "BNE"
                    | "BEQ"
                    | "JMP"
                    | "JML"
            );
        let is_conditional_branch = matches!(
            mnemonic,
            "BPL" | "BMI" | "BVC" | "BVS" | "BCC" | "BCS" | "BNE" | "BEQ"
        );
        let is_return = matches!(mnemonic, "RTS" | "RTL" | "RTI");
        let is_terminator =
            is_branch || is_return || matches!(mnemonic, "STP" | "WAI" | "BRK" | "COP" | "XCE");
        let operand = match mode {
            A::Relative8 => {
                let low = ((address as u16)
                    .wrapping_add(len as u16)
                    .wrapping_add(raw[1] as i8 as i16 as u16)) as u32;
                Some(((address & 0xFF0000) | low as u64) as i64)
            }
            A::Relative16 => {
                let low = ((address as u16)
                    .wrapping_add(len as u16)
                    .wrapping_add(i16::from_le_bytes([raw[1], raw[2]]) as u16))
                    as u32;
                Some(((address & 0xFF0000) | low as u64) as i64)
            }
            A::Absolute | A::AbsoluteX | A::AbsoluteY => raw_value.map(|v| {
                if matches!(mnemonic, "JMP" | "JSR") {
                    ((address & 0xFF0000) | (v as u64 & 0xFFFF)) as i64
                } else {
                    v & 0xFFFF
                }
            }),
            A::AbsoluteIndirect | A::AbsoluteIndexedIndirect | A::AbsoluteIndirectLong => None,
            A::AbsoluteLong | A::AbsoluteLongX => raw_value,
            A::BlockMove => Some(raw[1] as i64 | ((raw[2] as i64) << 8)),
            _ => raw_value,
        };
        let supported = match mnemonic {
            "LDA" | "LDX" | "LDY" => matches!(
                mode,
                A::Immediate8
                    | A::ImmediateM
                    | A::ImmediateX
                    | A::Immediate16
                    | A::Direct
                    | A::DirectX
                    | A::DirectY
                    | A::Absolute
                    | A::AbsoluteX
                    | A::AbsoluteY
                    | A::AbsoluteLong
                    | A::AbsoluteLongX
            ),
            "STA" | "STX" | "STY" | "STZ" => matches!(
                mode,
                A::Direct
                    | A::DirectX
                    | A::DirectY
                    | A::Absolute
                    | A::AbsoluteX
                    | A::AbsoluteY
                    | A::AbsoluteLong
                    | A::AbsoluteLongX
            ),
            "ADC" | "SBC" | "AND" | "ORA" | "EOR" | "CMP" | "CPX" | "CPY" => matches!(
                mode,
                A::Immediate8
                    | A::ImmediateM
                    | A::ImmediateX
                    | A::Immediate16
                    | A::Direct
                    | A::DirectX
                    | A::DirectY
                    | A::Absolute
                    | A::AbsoluteX
                    | A::AbsoluteY
                    | A::AbsoluteLong
                    | A::AbsoluteLongX
            ),
            "INC" | "DEC" => mode == A::Accumulator,
            "TAX" | "TAY" | "TXA" | "TYA" | "TSX" | "TXS" | "TXY" | "TYX" | "TCS" | "TSC"
            | "TCD" | "TDC" | "INX" | "DEX" | "INY" | "DEY" | "CLC" | "SEC" | "CLI" | "SEI"
            | "CLD" | "SED" | "CLV" => {
                mode == A::Implied && (!cfg.emulation_mode || !matches!(mnemonic, "TXS" | "TCS"))
            }
            "BRA" | "BRL" | "BEQ" | "BNE" | "BCC" | "BCS" | "BPL" | "BMI" | "BVC" | "BVS"
            | "NOP" | "REP" | "SEP" => true,
            "JMP" => mode == A::Absolute,
            "JML" => mode == A::AbsoluteLong,
            _ => false,
        };
        let notes = if matches!(mnemonic, "REP" | "SEP" | "XCE") {
            vec!["Esta instrução altera o estado do processador e pode mudar a largura das próximas instruções.".into()]
        } else if !supported {
            vec!["Opcode decodificado, mas ainda não suportado pelo lifting para IR.".into()]
        } else {
            Vec::new()
        };
        out.push(DecodedInstruction {
            address,
            bytes: raw.to_vec(),
            mnemonic: mnemonic.into(),
            addressing_mode: mode,
            operand,
            length: len as u8,
            is_branch,
            is_conditional_branch,
            is_call,
            is_return,
            is_terminator,
            delay_slot: false,
            supported_for_lifting: supported,
            notes,
        });
        if !cfg.emulation_mode && (mnemonic == "REP" || mnemonic == "SEP") {
            let mask = raw.get(1).copied().unwrap_or(0);
            if mask & 0x20 != 0 {
                cfg.accumulator_8bit = mnemonic == "SEP";
            }
            if mask & 0x10 != 0 {
                cfg.index_8bit = mnemonic == "SEP";
            }
        }
        offset += len;
        if mnemonic == "XCE" {
            break;
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn decodes_immediate_width_from_m_flag() {
        let code = [0xA9, 0x34, 0x12, 0xEA];
        let wide = decode_65816(
            &code,
            0x8000,
            Decode65816Config {
                accumulator_8bit: false,
                index_8bit: true,
                emulation_mode: false,
            },
            2,
        )
        .expect("decode");
        assert_eq!(wide[0].length, 3);
        assert_eq!(wide[0].operand, Some(0x1234));
        let narrow = decode_65816(&code, 0x8000, Decode65816Config::default(), 2).expect("decode");
        assert_eq!(narrow[0].length, 2);
        assert_eq!(narrow[1].mnemonic, "ORA");
    }
    #[test]
    fn decodes_relative_branch_to_absolute_cpu_address() {
        let got =
            decode_65816(&[0xD0, 0xFC], 0x8000, Decode65816Config::default(), 1).expect("decode");
        assert_eq!(got[0].operand, Some(0x7FFE));
        assert!(got[0].is_conditional_branch);
    }
    #[test]
    fn keeps_stack_transfers_on_reference_path_in_emulation_mode() {
        let decoded = decode_65816(
            &[0x9A, 0x1B],
            0x8000,
            Decode65816Config {
                accumulator_8bit: false,
                index_8bit: false,
                emulation_mode: true,
            },
            2,
        )
        .unwrap();
        assert!(
            decoded
                .iter()
                .all(|instruction| !instruction.supported_for_lifting)
        );
    }

    #[test]
    fn emulation_mode_forces_accumulator_and_index_widths_to_eight_bits() {
        let code = [0xA9, 0x42, 0xA2, 0x34, 0x12];
        let decoded = decode_65816(
            &code,
            0x8000,
            Decode65816Config {
                accumulator_8bit: false,
                index_8bit: false,
                emulation_mode: true,
            },
            2,
        )
        .unwrap();
        assert_eq!(decoded[0].length, 2);
        assert_eq!(decoded[1].mnemonic, "LDX");
        assert_eq!(decoded[1].length, 2);
        assert_eq!(decoded[1].operand, Some(0x34));
    }
    #[test]
    fn all_opcode_bytes_have_decode_metadata() {
        for op in 0u8..=255 {
            let result = decode_65816(
                &[op, 0, 0, 0],
                0x8000,
                Decode65816Config {
                    accumulator_8bit: false,
                    index_8bit: false,
                    emulation_mode: false,
                },
                1,
            );
            assert!(result.is_ok(), "opcode {op:02X}");
        }
    }

    #[test]
    fn rep_and_sep_update_immediate_accumulator_width_during_linear_decode() {
        // REP #$20 (M=0), LDA #$1234 (16-bit), SEP #$20 (M=1), LDA #$56 (8-bit), NOP.
        let code = [0xC2, 0x20, 0xA9, 0x34, 0x12, 0xE2, 0x20, 0xA9, 0x56, 0xEA];
        let decoded = decode_65816(
            &code,
            0x008000,
            Decode65816Config {
                accumulator_8bit: true,
                index_8bit: true,
                emulation_mode: false,
            },
            5,
        )
        .expect("decode com mudança de largura");

        assert_eq!(
            decoded
                .iter()
                .map(|instruction| instruction.length)
                .collect::<Vec<_>>(),
            vec![2, 3, 2, 2, 1]
        );
        assert_eq!(decoded[1].operand, Some(0x1234));
        assert_eq!(decoded[3].operand, Some(0x56));
        assert_eq!(decoded[4].mnemonic, "NOP");
    }
}
