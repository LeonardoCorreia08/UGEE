use crate::{
    ir_builder::Builder,
    model::{AddressingMode as A, DecodedInstruction, IrFunction, IrOp, IrType},
};

fn reg65816(name: &str) -> &'static str {
    match name {
        "LDA" | "STA" | "ADC" | "SBC" | "AND" | "ORA" | "EOR" | "CMP" | "INC" | "DEC" => "A",
        "LDX" | "STX" | "CPX" => "X",
        "LDY" | "STY" | "CPY" => "Y",
        _ => "A",
    }
}
fn width65816(ins: &DecodedInstruction, cfg_acc8: bool, cfg_idx8: bool) -> u8 {
    match ins.mnemonic.as_str() {
        "LDX" | "LDY" | "STX" | "STY" | "CPX" | "CPY" => {
            if cfg_idx8 {
                8
            } else {
                16
            }
        }
        _ => {
            if cfg_acc8 {
                8
            } else {
                16
            }
        }
    }
}
fn is_simple_mem(mode: A) -> bool {
    matches!(
        mode,
        A::Direct
            | A::DirectX
            | A::DirectY
            | A::Absolute
            | A::AbsoluteX
            | A::AbsoluteY
            | A::AbsoluteLong
            | A::AbsoluteLongX
    )
}
fn is_immediate(mode: A) -> bool {
    matches!(
        mode,
        A::Immediate8 | A::ImmediateM | A::ImmediateX | A::Immediate16
    )
}

fn memory_address65816(b: &mut Builder, ins: &DecodedInstruction, index_8bit: bool) -> Option<u32> {
    let operand = ins.operand.unwrap_or(0) as u32;
    match ins.addressing_mode {
        A::Direct | A::DirectX | A::DirectY => {
            let direct = b.read("D", IrType::I16);
            let offset = b.constant((operand & 0xFF) as i64, IrType::I16);
            let mut low = b.emit(
                IrType::I16,
                IrOp::Add {
                    lhs: direct,
                    rhs: offset,
                },
            );
            let index = match ins.addressing_mode {
                A::DirectX => Some("X"),
                A::DirectY => Some("Y"),
                _ => None,
            };
            if let Some(register) = index {
                let value = b.read(register, if index_8bit { IrType::I8 } else { IrType::I16 });
                low = b.emit(
                    IrType::I16,
                    IrOp::Add {
                        lhs: low,
                        rhs: value,
                    },
                );
            }
            Some(low)
        }
        A::Absolute | A::AbsoluteX | A::AbsoluteY => {
            let mut low = b.constant((operand & 0xFFFF) as i64, IrType::I16);
            let index = match ins.addressing_mode {
                A::AbsoluteX => Some("X"),
                A::AbsoluteY => Some("Y"),
                _ => None,
            };
            if let Some(register) = index {
                let value = b.read(register, if index_8bit { IrType::I8 } else { IrType::I16 });
                low = b.emit(
                    IrType::I16,
                    IrOp::Add {
                        lhs: low,
                        rhs: value,
                    },
                );
            }
            let bank = b.read("DBR", IrType::I8);
            let shift = b.constant(16, IrType::I8);
            let high = b.emit(
                IrType::I32,
                IrOp::Shl {
                    value: bank,
                    amount: shift,
                },
            );
            Some(b.emit(
                IrType::I32,
                IrOp::Or {
                    lhs: high,
                    rhs: low,
                },
            ))
        }
        A::AbsoluteLong => Some(b.constant((operand & 0xFF_FFFF) as i64, IrType::I32)),
        A::AbsoluteLongX => {
            let base = b.constant((operand & 0xFF_FFFF) as i64, IrType::I32);
            let index = b.read("X", if index_8bit { IrType::I8 } else { IrType::I16 });
            let sum = b.emit(
                IrType::I32,
                IrOp::Add {
                    lhs: base,
                    rhs: index,
                },
            );
            let mask = b.constant(0xFF_FFFF, IrType::I32);
            Some(b.emit(
                IrType::I32,
                IrOp::And {
                    lhs: sum,
                    rhs: mask,
                },
            ))
        }
        _ => None,
    }
}

pub fn lift_65816(
    instructions: &[DecodedInstruction],
    block_ids: Vec<u32>,
    accumulator_8bit: bool,
    index_8bit: bool,
) -> IrFunction {
    lift_65816_with_mode(instructions, block_ids, accumulator_8bit, index_8bit, false)
}

pub fn lift_65816_with_mode(
    instructions: &[DecodedInstruction],
    block_ids: Vec<u32>,
    accumulator_8bit: bool,
    index_8bit: bool,
    emulation_mode: bool,
) -> IrFunction {
    let mut b = Builder::new();
    let mut warnings = Vec::new();
    let mut accumulator_8bit = accumulator_8bit || emulation_mode;
    let mut index_8bit = index_8bit || emulation_mode;
    for ins in instructions {
        let mnemonic = ins.mnemonic.as_str();
        let width = width65816(ins, accumulator_8bit, index_8bit);
        match mnemonic {
            "NOP" => {
                b.emit(IrType::I1, IrOp::Nop);
            }
            "TXS" | "TCS" if emulation_mode => {
                b.unsupported(ins);
                warnings.push(format!("{mnemonic} em modo de emulação depende da regra de pilha na página 1; encaminhada ao runtime de referência."));
            }
            "TAX" | "TAY" | "TXA" | "TYA" | "TSX" | "TXS" | "TXY" | "TYX" | "TCS" | "TSC"
            | "TCD" | "TDC" => {
                let (source, destination, destination_bits, sets_nz) = match mnemonic {
                    "TAX" => ("A", "X", if index_8bit { 8 } else { 16 }, true),
                    "TAY" => ("A", "Y", if index_8bit { 8 } else { 16 }, true),
                    "TXA" => ("X", "A", if accumulator_8bit { 8 } else { 16 }, true),
                    "TYA" => ("Y", "A", if accumulator_8bit { 8 } else { 16 }, true),
                    "TSX" => ("S", "X", if index_8bit { 8 } else { 16 }, true),
                    "TXS" => ("X", "S", 16, false),
                    "TXY" => ("X", "Y", if index_8bit { 8 } else { 16 }, true),
                    "TYX" => ("Y", "X", if index_8bit { 8 } else { 16 }, true),
                    "TCS" => ("A", "S", 16, false),
                    "TSC" => ("S", "A", 16, true),
                    "TCD" => ("A", "D", 16, true),
                    _ => ("D", "A", 16, true),
                };
                let destination_type = if destination_bits == 8 {
                    IrType::I8
                } else {
                    IrType::I16
                };
                // A leitura é tipada pela largura do destino: isso trunca
                // TAX/TAY quando X=1 e preserva a extensão zero de TXA/TYA.
                let source_type = destination_type;
                let value = b.read(source, source_type);
                b.write(destination, value);
                if sets_nz {
                    b.emit(
                        IrType::I1,
                        IrOp::SetNzFlags {
                            value,
                            bits: destination_bits,
                        },
                    );
                }
            }
            "INX" | "DEX" | "INY" | "DEY" => {
                let register = if matches!(mnemonic, "INX" | "DEX") {
                    "X"
                } else {
                    "Y"
                };
                let bits = if index_8bit { 8 } else { 16 };
                let ty = if bits == 8 { IrType::I8 } else { IrType::I16 };
                let current = b.read(register, ty);
                let one = b.constant(1, ty);
                let result = b.emit(
                    ty,
                    if matches!(mnemonic, "INX" | "INY") {
                        IrOp::Add {
                            lhs: current,
                            rhs: one,
                        }
                    } else {
                        IrOp::Sub {
                            lhs: current,
                            rhs: one,
                        }
                    },
                );
                b.write(register, result);
                b.emit(
                    IrType::I1,
                    IrOp::SetNzFlags {
                        value: result,
                        bits,
                    },
                );
            }
            "CLC" | "SEC" | "CLI" | "SEI" | "CLD" | "SED" | "CLV" => {
                let (flag, set) = match mnemonic {
                    "CLC" => ("C", false),
                    "SEC" => ("C", true),
                    "CLI" => ("I", false),
                    "SEI" => ("I", true),
                    "CLD" => ("D", false),
                    "SED" => ("D", true),
                    _ => ("V", false),
                };
                let value = b.constant(set as i64, IrType::I1);
                b.emit(
                    IrType::I1,
                    IrOp::WriteFlag {
                        flag: flag.into(),
                        value,
                    },
                );
            }
            "LDA" | "LDX" | "LDY" => {
                let reg = reg65816(mnemonic);
                let value = if is_immediate(ins.addressing_mode) {
                    b.constant(
                        ins.operand.unwrap_or(0),
                        if width == 8 { IrType::I8 } else { IrType::I16 },
                    )
                } else if is_simple_mem(ins.addressing_mode) {
                    let Some(addr) = memory_address65816(&mut b, ins, index_8bit) else {
                        b.unsupported(ins);
                        continue;
                    };
                    b.emit(
                        if width == 8 { IrType::I8 } else { IrType::I16 },
                        IrOp::Load {
                            address: addr,
                            bits: width,
                        },
                    )
                } else {
                    b.unsupported(ins);
                    warnings.push(format!("{} em {:?} não foi elevado: endereçamento indexado/indireto requer estado adicional",mnemonic,ins.addressing_mode));
                    continue;
                };
                b.write(reg, value);
                b.emit(IrType::I1, IrOp::SetNzFlags { value, bits: width });
            }
            "STA" | "STX" | "STY" | "STZ" => {
                if !is_simple_mem(ins.addressing_mode) {
                    b.unsupported(ins);
                    warnings.push(format!(
                        "{} em {:?} não foi elevado",
                        mnemonic, ins.addressing_mode
                    ));
                    continue;
                }
                let Some(addr) = memory_address65816(&mut b, ins, index_8bit) else {
                    b.unsupported(ins);
                    continue;
                };
                let value = if mnemonic == "STZ" {
                    b.constant(0, if width == 8 { IrType::I8 } else { IrType::I16 })
                } else {
                    b.read(
                        reg65816(mnemonic),
                        if width == 8 { IrType::I8 } else { IrType::I16 },
                    )
                };
                b.emit(
                    IrType::I1,
                    IrOp::Store {
                        address: addr,
                        value,
                        bits: width,
                    },
                );
            }
            "ADC" | "SBC" => {
                if !is_immediate(ins.addressing_mode) && !is_simple_mem(ins.addressing_mode) {
                    b.unsupported(ins);
                    warnings.push(format!(
                        "{} em {:?} não foi elevado",
                        mnemonic, ins.addressing_mode
                    ));
                    continue;
                }
                let lhs = b.read("A", if width == 8 { IrType::I8 } else { IrType::I16 });
                let rhs = if is_immediate(ins.addressing_mode) {
                    b.constant(
                        ins.operand.unwrap_or(0),
                        if width == 8 { IrType::I8 } else { IrType::I16 },
                    )
                } else {
                    let Some(a) = memory_address65816(&mut b, ins, index_8bit) else {
                        b.unsupported(ins);
                        continue;
                    };
                    b.emit(
                        if width == 8 { IrType::I8 } else { IrType::I16 },
                        IrOp::Load {
                            address: a,
                            bits: width,
                        },
                    )
                };
                let carry = b.emit(IrType::I1, IrOp::ReadFlag { flag: "C".into() });
                let result = b.emit(
                    if width == 8 { IrType::I8 } else { IrType::I16 },
                    IrOp::Alu {
                        operation: mnemonic.into(),
                        lhs,
                        rhs,
                        width,
                        carry_in: Some(carry),
                        decimal: false,
                    },
                );
                b.write("A", result);
                b.emit(
                    IrType::I1,
                    IrOp::SetNzFlags {
                        value: result,
                        bits: width,
                    },
                );
                warnings.push("ADC/SBC são compiladas no modo binário; se a flag D estiver ativa em runtime, o bloco retorna para o dispatcher executar a implementação de referência.".into());
            }
            "AND" | "ORA" | "EOR" => {
                if !is_immediate(ins.addressing_mode) && !is_simple_mem(ins.addressing_mode) {
                    b.unsupported(ins);
                    continue;
                }
                let lhs = b.read("A", if width == 8 { IrType::I8 } else { IrType::I16 });
                let rhs = if is_immediate(ins.addressing_mode) {
                    b.constant(
                        ins.operand.unwrap_or(0),
                        if width == 8 { IrType::I8 } else { IrType::I16 },
                    )
                } else {
                    let Some(a) = memory_address65816(&mut b, ins, index_8bit) else {
                        b.unsupported(ins);
                        continue;
                    };
                    b.emit(
                        if width == 8 { IrType::I8 } else { IrType::I16 },
                        IrOp::Load {
                            address: a,
                            bits: width,
                        },
                    )
                };
                let result = b.emit(
                    if width == 8 { IrType::I8 } else { IrType::I16 },
                    match mnemonic {
                        "AND" => IrOp::And { lhs, rhs },
                        "ORA" => IrOp::Or { lhs, rhs },
                        _ => IrOp::Xor { lhs, rhs },
                    },
                );
                b.write("A", result);
                b.emit(
                    IrType::I1,
                    IrOp::SetNzFlags {
                        value: result,
                        bits: width,
                    },
                );
            }
            "CMP" | "CPX" | "CPY" => {
                if !is_immediate(ins.addressing_mode) && !is_simple_mem(ins.addressing_mode) {
                    b.unsupported(ins);
                    continue;
                }
                let reg = reg65816(mnemonic);
                let lhs = b.read(reg, if width == 8 { IrType::I8 } else { IrType::I16 });
                let rhs = if is_immediate(ins.addressing_mode) {
                    b.constant(
                        ins.operand.unwrap_or(0),
                        if width == 8 { IrType::I8 } else { IrType::I16 },
                    )
                } else {
                    let Some(a) = memory_address65816(&mut b, ins, index_8bit) else {
                        b.unsupported(ins);
                        continue;
                    };
                    b.emit(
                        if width == 8 { IrType::I8 } else { IrType::I16 },
                        IrOp::Load {
                            address: a,
                            bits: width,
                        },
                    )
                };
                let difference = b.emit(
                    if width == 8 { IrType::I8 } else { IrType::I16 },
                    IrOp::Alu {
                        operation: "CMP".into(),
                        lhs,
                        rhs,
                        width,
                        carry_in: None,
                        decimal: false,
                    },
                );
                b.emit(
                    IrType::I1,
                    IrOp::SetNzFlags {
                        value: difference,
                        bits: width,
                    },
                );
            }
            "BEQ" | "BNE" | "BCC" | "BCS" | "BPL" | "BMI" | "BVC" | "BVS" => {
                let flag = match mnemonic {
                    "BEQ" | "BNE" => "Z",
                    "BCC" | "BCS" => "C",
                    "BPL" | "BMI" => "N",
                    _ => "V",
                };
                let mut condition = b.emit(IrType::I1, IrOp::ReadFlag { flag: flag.into() });
                if matches!(mnemonic, "BNE" | "BCC" | "BPL" | "BVC") {
                    condition = b.emit(
                        IrType::I1,
                        IrOp::Unary {
                            operation: "not".into(),
                            value: condition,
                        },
                    );
                }
                b.emit(
                    IrType::I1,
                    IrOp::BranchIf {
                        condition,
                        target: ins.operand.unwrap_or(0) as u64,
                        fallthrough: ins.address + ins.length as u64,
                    },
                );
            }
            "BRA" | "BRL" | "JMP" | "JML" => {
                if matches!(
                    ins.addressing_mode,
                    A::AbsoluteIndirect | A::AbsoluteIndexedIndirect | A::AbsoluteIndirectLong
                ) {
                    b.unsupported(ins);
                    warnings.push(format!(
                        "{} indireto requer leitura de ponteiro e permanece fora do backend nativo",
                        mnemonic
                    ));
                } else {
                    b.emit(
                        IrType::I1,
                        IrOp::Branch {
                            target: ins.operand.unwrap_or(0) as u64,
                        },
                    );
                }
            }
            "JSR" | "JSL" => {
                if ins.addressing_mode != A::Absolute && ins.addressing_mode != A::AbsoluteLong {
                    b.unsupported(ins);
                    warnings.push(format!("{} indireto não foi elevado", mnemonic));
                } else {
                    b.emit(
                        IrType::I1,
                        IrOp::Call {
                            target: ins.operand.unwrap_or(0) as u64,
                        },
                    );
                }
            }
            "RTS" | "RTL" | "RTI" => {
                b.unsupported(ins);
                warnings.push(format!(
                    "{} depende da pilha/status do 65816; lifting nativo bloqueado",
                    mnemonic
                ));
            }
            "REP" | "SEP" if ins.bytes.len() >= 2 => {
                let mask = ins.bytes[1];
                let effective_mask = if emulation_mode && mnemonic == "REP" {
                    mask & !0x30
                } else {
                    mask
                };
                if effective_mask & 0x20 != 0 {
                    accumulator_8bit = mnemonic == "SEP";
                }
                if effective_mask & 0x10 != 0 {
                    index_8bit = mnemonic == "SEP";
                }
                let status = b.read("P", IrType::I8);
                let mask_value = b.constant(effective_mask as i64, IrType::I8);
                let updated = if mnemonic == "REP" {
                    let inverse = b.constant((!effective_mask & 0xFF) as i64, IrType::I8);
                    b.emit(
                        IrType::I8,
                        IrOp::And {
                            lhs: status,
                            rhs: inverse,
                        },
                    )
                } else {
                    b.emit(
                        IrType::I8,
                        IrOp::Or {
                            lhs: status,
                            rhs: mask_value,
                        },
                    )
                };
                b.write("P", updated);
                if mnemonic == "SEP" && effective_mask & 0x10 != 0 {
                    let x = b.read("X", IrType::I8);
                    b.write("X", x);
                    let y = b.read("Y", IrType::I8);
                    b.write("Y", y);
                }
            }
            "XCE" => {
                b.unsupported(ins);
                warnings.push("XCE altera o modo de emulação e pode modificar a largura das instruções seguintes; recompilação nativa bloqueada após esta instrução".into());
            }
            "INC" | "DEC" if ins.addressing_mode == A::Accumulator => {
                let value = b.read("A", if width == 8 { IrType::I8 } else { IrType::I16 });
                let one = b.constant(1, if width == 8 { IrType::I8 } else { IrType::I16 });
                let result = b.emit(
                    if width == 8 { IrType::I8 } else { IrType::I16 },
                    if mnemonic == "INC" {
                        IrOp::Add {
                            lhs: value,
                            rhs: one,
                        }
                    } else {
                        IrOp::Sub {
                            lhs: value,
                            rhs: one,
                        }
                    },
                );
                b.write("A", result);
                b.emit(
                    IrType::I1,
                    IrOp::SetNzFlags {
                        value: result,
                        bits: width,
                    },
                );
            }
            _ => {
                b.unsupported(ins);
                warnings.push(format!(
                    "{} em {:?} permanece explícito como não suportado",
                    mnemonic, ins.addressing_mode
                ));
            }
        }
    }
    warnings.sort();
    warnings.dedup();
    IrFunction {
        name: "snes_entry".into(),
        entry: instructions.first().map(|i| i.address).unwrap_or(0),
        fallthrough_pc: instructions
            .last()
            .map(|i| i.address + i.length as u64)
            .unwrap_or(0),
        values: b.values,
        block_ids,
        warnings,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platforms::snes::decoder::{Decode65816Config, decode_65816};
    #[test]
    fn lifts_basic_snes_immediate_load_and_branch() {
        let decoded = decode_65816(
            &[0xA9, 0x42, 0xD0, 0xFC],
            0x8000,
            Decode65816Config::default(),
            2,
        )
        .unwrap();
        let ir = lift_65816(&decoded, vec![0], true, true);
        assert!(
            ir.values
                .iter()
                .any(|v| matches!(v.op,IrOp::WriteRegister{ref register,..} if register=="A"))
        );
        assert!(
            ir.values
                .iter()
                .any(|v| matches!(v.op, IrOp::BranchIf { .. }))
        );
    }
    #[test]
    fn lifts_index_transfers_and_index_increment_decrement() {
        let code = [0xAA, 0xE8, 0x8A, 0xCA, 0xEA]; // TAX, INX, TXA, DEX, NOP
        let decoded = decode_65816(&code, 0x8000, Decode65816Config::default(), 5).unwrap();
        let ir = lift_65816(&decoded, vec![0], true, true);
        assert!(
            ir.values
                .iter()
                .any(|value| matches!(&value.op,IrOp::WriteRegister{register,..} if register=="X"))
        );
        assert!(
            ir.values
                .iter()
                .any(|value| matches!(&value.op, IrOp::SetNzFlags { bits: 8, .. }))
        );
        crate::optimize::validate_ir(&ir).expect("IR de transferências SNES");
    }

    #[test]
    fn keeps_emulation_mode_stack_transfers_on_reference_path() {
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
        let ir = lift_65816_with_mode(&decoded, vec![0], false, false, true);
        assert_eq!(
            ir.values
                .iter()
                .filter(|value| matches!(value.op, IrOp::Unsupported { .. }))
                .count(),
            2
        );
        crate::optimize::validate_ir(&ir).expect("IR mantém stack transfers em fallback");
    }

    #[test]
    fn lifts_processor_flag_clear_and_set_operations() {
        let decoded = decode_65816(
            &[0x18, 0x38, 0xD8, 0xF8, 0xEA],
            0x8000,
            Decode65816Config::default(),
            5,
        )
        .unwrap();
        let ir = lift_65816(&decoded, vec![0], true, true);
        assert!(
            ir.values
                .iter()
                .any(|value| matches!(&value.op,IrOp::WriteFlag{flag,..} if flag=="C"))
        );
        assert!(
            ir.values
                .iter()
                .any(|value| matches!(&value.op,IrOp::WriteFlag{flag,..} if flag=="D"))
        );
        crate::optimize::validate_ir(&ir).expect("IR de flags SNES");
    }
}
