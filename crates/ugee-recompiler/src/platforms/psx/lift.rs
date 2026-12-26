use crate::{
    ir_builder::Builder,
    model::{DecodedInstruction, IrFunction, IrOp, IrType},
};

pub fn lift_mips_r3000a(instructions: &[DecodedInstruction], block_ids: Vec<u32>) -> IrFunction {
    let mut b = Builder::new();
    let mut warnings = Vec::new();
    let mut pending_control: Option<IrOp> = None;
    for ins in instructions {
        let prior_pending = pending_control.take();
        let word = u32::from_le_bytes(ins.bytes.as_slice().try_into().unwrap_or([0; 4]));
        let op = (word >> 26) as u8;
        let rs = ((word >> 21) & 31) as u8;
        let rt = ((word >> 16) & 31) as u8;
        let rd = ((word >> 11) & 31) as u8;
        let shamt = ((word >> 6) & 31) as u8;
        let funct = (word & 63) as u8;
        let imm = word as u16;
        let width = IrType::I32;
        match ins.mnemonic.as_str() {
            "NOP" => {
                b.emit(IrType::I1, IrOp::Nop);
            }
            "ADDIU" | "SLTI" | "SLTIU" | "ANDI" | "ORI" | "XORI" => {
                let lhs = b.read(&format!("r{rs}"), width);
                let rhs = b.constant(ins.operand.unwrap_or(0), width);
                let (opname, ir) = match ins.mnemonic.as_str() {
                    "ADDIU" => ("ADDU", IrOp::Add { lhs, rhs }),
                    "ANDI" => ("AND", IrOp::And { lhs, rhs }),
                    "ORI" => ("OR", IrOp::Or { lhs, rhs }),
                    "XORI" => ("XOR", IrOp::Xor { lhs, rhs }),
                    "SLTI" => (
                        "SLT",
                        IrOp::CompareCondition {
                            condition: "signed_lt".into(),
                            lhs,
                            rhs,
                        },
                    ),
                    _ => (
                        "SLTU",
                        IrOp::CompareCondition {
                            condition: "unsigned_lt".into(),
                            lhs,
                            rhs,
                        },
                    ),
                };
                if opname.starts_with("SLT") {
                    let condition = b.emit(IrType::I1, ir);
                    let result = b.emit(
                        IrType::I32,
                        IrOp::Unary {
                            operation: "zext32".into(),
                            value: condition,
                        },
                    );
                    b.write(&format!("r{rt}"), result);
                } else {
                    let result = b.emit(width, ir);
                    b.write(&format!("r{rt}"), result);
                }
            }
            "ADDI" => {
                b.unsupported(ins);
                warnings.push(
                    "ADDI exige exceção de overflow MIPS; não foi convertido em ADDU.".into(),
                );
            }
            "LUI" => {
                let value = (((imm as u32) << 16) as i32) as i64;
                let c = b.constant(value, width);
                b.write(&format!("r{rt}"), c);
            }
            "ADDU" | "SUBU" | "AND" | "OR" | "XOR" | "NOR" | "SLT" | "SLTU" | "SLL" | "SRL"
            | "SRA" | "SLLV" | "SRLV" | "SRAV" => {
                let (lhs, rhs) = if matches!(ins.mnemonic.as_str(), "SLL" | "SRL" | "SRA") {
                    (
                        b.read(&format!("r{rt}"), width),
                        b.constant(shamt as i64, width),
                    )
                } else if matches!(ins.mnemonic.as_str(), "SLLV" | "SRLV" | "SRAV") {
                    let source = b.read(&format!("r{rs}"), width);
                    let mask = b.constant(31, width);
                    (
                        b.read(&format!("r{rt}"), width),
                        b.emit(
                            width,
                            IrOp::And {
                                lhs: source,
                                rhs: mask,
                            },
                        ),
                    )
                } else {
                    (
                        b.read(&format!("r{rs}"), width),
                        b.read(&format!("r{rt}"), width),
                    )
                };
                let ir = match ins.mnemonic.as_str() {
                    "ADDU" => IrOp::Add { lhs, rhs },
                    "SUBU" => IrOp::Sub { lhs, rhs },
                    "AND" => IrOp::And { lhs, rhs },
                    "OR" => IrOp::Or { lhs, rhs },
                    "XOR" => IrOp::Xor { lhs, rhs },
                    "NOR" => IrOp::Unary {
                        operation: "not".into(),
                        value: b.emit(width, IrOp::Or { lhs, rhs }),
                    },
                    "SLT" => IrOp::CompareCondition {
                        condition: "signed_lt".into(),
                        lhs,
                        rhs,
                    },
                    "SLTU" => IrOp::CompareCondition {
                        condition: "unsigned_lt".into(),
                        lhs,
                        rhs,
                    },
                    "SLL" | "SLLV" => IrOp::Shl {
                        value: lhs,
                        amount: rhs,
                    },
                    "SRL" | "SRLV" => IrOp::Shr {
                        value: lhs,
                        amount: rhs,
                    },
                    _ => IrOp::Sar {
                        value: lhs,
                        amount: rhs,
                    },
                };
                if matches!(ins.mnemonic.as_str(), "SLT" | "SLTU") {
                    let condition = b.emit(IrType::I1, ir);
                    let result = b.emit(
                        IrType::I32,
                        IrOp::Unary {
                            operation: "zext32".into(),
                            value: condition,
                        },
                    );
                    b.write(&format!("r{rd}"), result);
                } else {
                    let result = b.emit(width, ir);
                    b.write(&format!("r{rd}"), result);
                }
            }
            "LW" | "LBU" | "LHU" | "LB" | "LH" => {
                let base = b.read(&format!("r{rs}"), width);
                let offset = b.constant(ins.operand.unwrap_or(0), width);
                let addr = b.emit(
                    width,
                    IrOp::Add {
                        lhs: base,
                        rhs: offset,
                    },
                );
                let bits = match ins.mnemonic.as_str() {
                    "LBU" | "LB" => 8,
                    "LHU" | "LH" => 16,
                    _ => 32,
                };
                let loaded = b.emit(
                    width,
                    IrOp::Load {
                        address: addr,
                        bits,
                    },
                );
                let value = match ins.mnemonic.as_str() {
                    "LB" => b.emit(
                        width,
                        IrOp::Unary {
                            operation: "sext8".into(),
                            value: loaded,
                        },
                    ),
                    "LH" => b.emit(
                        width,
                        IrOp::Unary {
                            operation: "sext16".into(),
                            value: loaded,
                        },
                    ),
                    _ => loaded,
                };
                b.write(&format!("r{rt}"), value);
            }
            "SB" | "SH" | "SW" => {
                let base = b.read(&format!("r{rs}"), width);
                let offset = b.constant(ins.operand.unwrap_or(0), width);
                let addr = b.emit(
                    width,
                    IrOp::Add {
                        lhs: base,
                        rhs: offset,
                    },
                );
                let value = b.read(&format!("r{rt}"), width);
                let bits = match ins.mnemonic.as_str() {
                    "SB" => 8,
                    "SH" => 16,
                    _ => 32,
                };
                b.emit(
                    IrType::I1,
                    IrOp::Store {
                        address: addr,
                        value,
                        bits,
                    },
                );
            }
            "BEQ" | "BNE" | "BLEZ" | "BGTZ" | "BLTZ" | "BGEZ" | "BLTZAL" | "BGEZAL" => {
                let lhs = b.read(&format!("r{rs}"), width);
                let (condition, rhs) = if matches!(
                    ins.mnemonic.as_str(),
                    "BLEZ" | "BGTZ" | "BLTZ" | "BGEZ" | "BLTZAL" | "BGEZAL"
                ) {
                    (
                        match ins.mnemonic.as_str() {
                            "BLEZ" => "signed_le",
                            "BGTZ" => "signed_gt",
                            "BLTZ" | "BLTZAL" => "signed_lt",
                            _ => "signed_ge",
                        },
                        b.constant(0, width),
                    )
                } else {
                    (
                        if ins.mnemonic == "BEQ" { "eq" } else { "ne" },
                        b.read(&format!("r{rt}"), width),
                    )
                };
                let cond = b.emit(
                    IrType::I1,
                    IrOp::CompareCondition {
                        condition: condition.into(),
                        lhs,
                        rhs,
                    },
                );
                if ins.is_call {
                    b.unsupported(ins);
                    warnings.push(format!(
                        "{} requer escrita condicional de RA; não foi aproximado",
                        ins.mnemonic
                    ));
                } else {
                    pending_control = Some(IrOp::BranchIf {
                        condition: cond,
                        target: ins.operand.unwrap_or(0) as u64,
                        fallthrough: ins.address + 8,
                    });
                }
            }
            "J" | "JAL" => {
                if ins.is_call {
                    let ret = b.constant(ins.address as i64 + 8, width);
                    b.write("r31", ret);
                }
                pending_control = Some(if ins.is_call {
                    IrOp::Call {
                        target: ins.operand.unwrap_or(0) as u64,
                    }
                } else {
                    IrOp::Branch {
                        target: ins.operand.unwrap_or(0) as u64,
                    }
                });
            }
            "JR" | "JALR" => {
                let target = b.read(&format!("r{rs}"), width);
                if ins.mnemonic == "JALR" {
                    let ret = b.constant(ins.address as i64 + 8, width);
                    b.write(&format!("r{rd}"), ret);
                    pending_control = Some(IrOp::CallIndirect { target });
                } else {
                    pending_control = Some(IrOp::BranchIndirect { target });
                }
            }
            "MULT" | "MULTU" => {
                let lhs32 = b.read(&format!("r{rs}"), IrType::I32);
                let rhs32 = b.read(&format!("r{rt}"), IrType::I32);
                let extension = if ins.mnemonic == "MULT" {
                    "sext32"
                } else {
                    "zext32"
                };
                let lhs64 = b.emit(
                    IrType::I64,
                    IrOp::Unary {
                        operation: extension.into(),
                        value: lhs32,
                    },
                );
                let rhs64 = b.emit(
                    IrType::I64,
                    IrOp::Unary {
                        operation: extension.into(),
                        value: rhs32,
                    },
                );
                let product = b.emit(
                    IrType::I64,
                    IrOp::Mul {
                        lhs: lhs64,
                        rhs: rhs64,
                    },
                );
                let shift = b.constant(32, IrType::I64);
                let high64 = b.emit(
                    IrType::I64,
                    IrOp::Shr {
                        value: product,
                        amount: shift,
                    },
                );
                let high32 = b.emit(
                    IrType::I32,
                    IrOp::Unary {
                        operation: "trunc32".into(),
                        value: high64,
                    },
                );
                let low32 = b.emit(
                    IrType::I32,
                    IrOp::Unary {
                        operation: "trunc32".into(),
                        value: product,
                    },
                );
                b.write("HI", high32);
                b.write("LO", low32);
            }
            "MFHI" | "MFLO" => {
                let val = b.read(if ins.mnemonic == "MFHI" { "HI" } else { "LO" }, width);
                b.write(&format!("r{rd}"), val);
            }
            "MTHI" | "MTLO" => {
                let val = b.read(&format!("r{rs}"), width);
                b.write(if ins.mnemonic == "MTHI" { "HI" } else { "LO" }, val);
            }
            _ => {
                b.unsupported(ins);
                warnings.push(format!("{} não foi elevado para IR", ins.mnemonic));
            }
        }
        if let Some(control) = prior_pending {
            b.emit(IrType::I1, control);
        }
        let _ = (op, funct);
    }
    if let Some(control) = pending_control {
        warnings.push(
            "Transferência de controle sem delay slot disponível no recorte de código.".into(),
        );
        b.emit(IrType::I1, control);
    }
    warnings.sort();
    warnings.dedup();
    IrFunction {
        name: "psx_entry".into(),
        entry: instructions.first().map(|i| i.address).unwrap_or(0),
        fallthrough_pc: instructions.last().map(|i| i.address + 4).unwrap_or(0),
        values: b.values,
        block_ids,
        warnings,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platforms::psx::decoder::decode_mips_r3000a;
    #[test]
    fn lifts_mips_addiu_and_load_store() {
        let code = [0x01, 0x00, 0x08, 0x24, 0x00, 0x00, 0x09, 0xAD];
        let decoded = decode_mips_r3000a(&code, 0x80010000, 2).unwrap();
        let ir = lift_mips_r3000a(&decoded, vec![0]);
        assert!(ir.values.iter().any(|v| matches!(v.op, IrOp::Store { .. })));
        assert!(ir.values.iter().any(|v| matches!(v.op, IrOp::Add { .. })));
    }

    #[test]
    fn lifts_lui_as_a_32_bit_guest_value() {
        let word = (0x0Fu32 << 26) | (8u32 << 16) | 0xFFFF;
        let code = word.to_le_bytes();
        let decoded = decode_mips_r3000a(&code, 0x80010000, 1).unwrap();
        let ir = lift_mips_r3000a(&decoded, vec![0]);
        assert!(
            ir.values
                .iter()
                .any(|value| matches!(value.op, IrOp::Const { value: -65536 }))
        );
    }
    #[test]
    fn lifts_signed_byte_and_halfword_loads_explicitly() {
        let lb = (0x20u32 << 26) | (4u32 << 21) | (2u32 << 16) | 0xFF;
        let lh = (0x21u32 << 26) | (4u32 << 21) | (3u32 << 16) | 0xFE;
        let code = [lb.to_le_bytes(), lh.to_le_bytes()].concat();
        let decoded = decode_mips_r3000a(&code, 0x8001_0000, 2).unwrap();
        let ir = lift_mips_r3000a(&decoded, vec![0]);
        assert!(
            ir.values
                .iter()
                .any(|value| matches!(&value.op,IrOp::Unary{operation,..} if operation=="sext8"))
        );
        assert!(
            ir.values
                .iter()
                .any(|value| matches!(&value.op,IrOp::Unary{operation,..} if operation=="sext16"))
        );
        assert!(
            !ir.values
                .iter()
                .any(|value| matches!(value.op, IrOp::Unsupported { .. }))
        );
        crate::optimize::validate_ir(&ir).expect("IR de cargas com extensão de sinal");
    }

    #[test]
    fn lifts_slt_and_slti_results_as_zero_extended_gpr_values() {
        let sltiu = (0x0Bu32 << 26) | (4u32 << 21) | (8u32 << 16) | 0xFFFF;
        let sltu = (9u32 << 21) | (10u32 << 16) | (11u32 << 11) | 0x2B;
        let code = [sltiu.to_le_bytes(), sltu.to_le_bytes()].concat();
        let decoded = decode_mips_r3000a(&code, 0x8001_0000, 2).unwrap();
        let ir = lift_mips_r3000a(&decoded, vec![0]);
        let widened: Vec<_> = ir
            .values
            .iter()
            .filter_map(|value| match &value.op {
                IrOp::Unary {
                    operation,
                    value: source,
                } if operation == "zext32" => Some((*source, value.id)),
                _ => None,
            })
            .collect();
        assert_eq!(widened.len(), 2);
        for (source, result) in widened {
            let source_value = ir.values.iter().find(|value| value.id == source).unwrap();
            let result_value = ir.values.iter().find(|value| value.id == result).unwrap();
            assert_eq!(source_value.ty, IrType::I1);
            assert_eq!(result_value.ty, IrType::I32);
        }
        crate::optimize::validate_ir(&ir).expect("IR de SLT/SLTI com resultado inteiro");
    }

    #[test]
    fn lifts_hi_and_lo_register_transfers() {
        let mthi = (0x00u32 << 26) | (8u32 << 21) | 0x11;
        let mtlo = (0x00u32 << 26) | (9u32 << 21) | 0x13;
        let mfhi = (0x00u32 << 26) | (10u32 << 11) | 0x10;
        let code = [mthi.to_le_bytes(), mtlo.to_le_bytes(), mfhi.to_le_bytes()].concat();
        let decoded = decode_mips_r3000a(&code, 0x8001_0000, 3).unwrap();
        let ir = lift_mips_r3000a(&decoded, vec![0]);
        assert!(
            ir.values.iter().any(
                |value| matches!(&value.op,IrOp::WriteRegister{register,..} if register=="HI")
            )
        );
        assert!(
            ir.values.iter().any(
                |value| matches!(&value.op,IrOp::WriteRegister{register,..} if register=="LO")
            )
        );
        assert!(
            ir.values
                .iter()
                .any(|value| matches!(&value.op,IrOp::ReadRegister{register} if register=="HI"))
        );
        crate::optimize::validate_ir(&ir).expect("IR dos registradores HI/LO");
    }
    #[test]
    fn lifts_signed_and_unsigned_multiply_into_hi_lo_pair() {
        let mult = (8u32 << 21) | (9u32 << 16) | 0x18;
        let multu = (10u32 << 21) | (11u32 << 16) | 0x19;
        let div = (8u32 << 21) | (9u32 << 16) | 0x1A;
        let code = [mult.to_le_bytes(), multu.to_le_bytes(), div.to_le_bytes()].concat();
        let decoded = decode_mips_r3000a(&code, 0x8001_0000, 3).unwrap();
        assert!(decoded[0].supported_for_lifting);
        assert!(decoded[1].supported_for_lifting);
        assert!(!decoded[2].supported_for_lifting);

        let ir = lift_mips_r3000a(&decoded[..2], vec![0]);
        assert!(ir.values.iter().any(|value| matches!(
            &value.op,
            IrOp::WriteRegister { register, .. } if register == "HI"
        )));
        assert!(ir.values.iter().any(|value| matches!(
            &value.op,
            IrOp::WriteRegister { register, .. } if register == "LO"
        )));
        assert!(ir.values.iter().any(|value| matches!(
            &value.op,
            IrOp::Unary { operation, .. } if operation == "sext32"
        )));
        crate::optimize::validate_ir(&ir).expect("IR de MULT/MULTU válida");

        let div_ir = lift_mips_r3000a(&decoded[2..], vec![1]);
        assert!(div_ir.values.iter().any(|value| matches!(
            &value.op,
            IrOp::Unsupported { mnemonic, .. } if mnemonic == "DIV"
        )));
    }
}
