use crate::{
    ir_builder::Builder,
    model::{AddressingMode as A, DecodedInstruction, IrFunction, IrOp, IrType},
};

fn zext8_to_i16(builder: &mut Builder, value: u32) -> u32 {
    builder.emit(
        IrType::I16,
        IrOp::Unary {
            operation: "zext16".into(),
            value,
        },
    )
}

fn mask_bus_address(builder: &mut Builder, address: u32) -> u32 {
    let mask = builder.constant(0x1FFF, IrType::I16);
    builder.emit(
        IrType::I16,
        IrOp::And {
            lhs: address,
            rhs: mask,
        },
    )
}

fn zero_page_pointer(
    builder: &mut Builder,
    instruction: &DecodedInstruction,
    indexed_x: bool,
) -> u32 {
    let base = builder.constant((instruction.operand.unwrap_or(0) as u8) as i64, IrType::I8);
    let slot = if indexed_x {
        let index = builder.read("X", IrType::I8);
        builder.emit(
            IrType::I8,
            IrOp::Add {
                lhs: base,
                rhs: index,
            },
        )
    } else {
        base
    };
    let next = builder.constant(1, IrType::I8);
    let next_slot = builder.emit(
        IrType::I8,
        IrOp::Add {
            lhs: slot,
            rhs: next,
        },
    );
    let slot_address = zext8_to_i16(builder, slot);
    let next_address = zext8_to_i16(builder, next_slot);
    let low = builder.emit(
        IrType::I8,
        IrOp::Load {
            address: slot_address,
            bits: 8,
        },
    );
    let high = builder.emit(
        IrType::I8,
        IrOp::Load {
            address: next_address,
            bits: 8,
        },
    );
    let low = zext8_to_i16(builder, low);
    let high = zext8_to_i16(builder, high);
    let eight = builder.constant(8, IrType::I16);
    let high = builder.emit(
        IrType::I16,
        IrOp::Shl {
            value: high,
            amount: eight,
        },
    );
    builder.emit(
        IrType::I16,
        IrOp::Or {
            lhs: low,
            rhs: high,
        },
    )
}

fn indirect_jump_target(builder: &mut Builder, instruction: &DecodedInstruction) -> u32 {
    let pointer = instruction.operand.unwrap_or(0) as u16;
    let low_bus = (pointer & 0x1FFF) as i64;
    // NMOS 6502/6507: JMP ($xxFF) lê o byte alto em $xx00 (bug de página).
    let high_cpu = if pointer & 0x00FF == 0x00FF {
        pointer & 0xFF00
    } else {
        pointer.wrapping_add(1)
    };
    let high_bus = (high_cpu & 0x1FFF) as i64;
    let low_address = builder.constant(low_bus, IrType::I16);
    let high_address = builder.constant(high_bus, IrType::I16);
    let low = builder.emit(
        IrType::I8,
        IrOp::Load {
            address: low_address,
            bits: 8,
        },
    );
    let high = builder.emit(
        IrType::I8,
        IrOp::Load {
            address: high_address,
            bits: 8,
        },
    );
    let low = zext8_to_i16(builder, low);
    let high = zext8_to_i16(builder, high);
    let eight = builder.constant(8, IrType::I16);
    let high = builder.emit(
        IrType::I16,
        IrOp::Shl {
            value: high,
            amount: eight,
        },
    );
    builder.emit(
        IrType::I16,
        IrOp::Or {
            lhs: low,
            rhs: high,
        },
    )
}

fn effective_address(builder: &mut Builder, instruction: &DecodedInstruction) -> Option<u32> {
    let operand = instruction.operand.unwrap_or(0) as u16;
    let mask = builder.constant(0x1FFF, IrType::I16);
    let base = match instruction.addressing_mode {
        A::Direct => builder.constant((operand & 0x00FF) as i64, IrType::I16),
        A::DirectX | A::DirectY => {
            let index_name = if instruction.addressing_mode == A::DirectX {
                "X"
            } else {
                "Y"
            };
            let start = builder.constant((operand & 0x00FF) as i64, IrType::I8);
            let index = builder.read(index_name, IrType::I8);
            let sum = builder.emit(
                IrType::I8,
                IrOp::Add {
                    lhs: start,
                    rhs: index,
                },
            );
            zext8_to_i16(builder, sum)
        }
        A::Absolute => builder.constant((operand & 0x1FFF) as i64, IrType::I16),
        A::AbsoluteX | A::AbsoluteY => {
            let index_name = if instruction.addressing_mode == A::AbsoluteX {
                "X"
            } else {
                "Y"
            };
            let start = builder.constant((operand & 0x1FFF) as i64, IrType::I16);
            let index8 = builder.read(index_name, IrType::I8);
            let index = zext8_to_i16(builder, index8);
            let sum = builder.emit(
                IrType::I16,
                IrOp::Add {
                    lhs: start,
                    rhs: index,
                },
            );
            builder.emit(
                IrType::I16,
                IrOp::And {
                    lhs: sum,
                    rhs: mask,
                },
            )
        }
        A::DirectIndirectX => {
            let pointer = zero_page_pointer(builder, instruction, true);
            mask_bus_address(builder, pointer)
        }
        A::DirectIndirectY => {
            let pointer = zero_page_pointer(builder, instruction, false);
            let index8 = builder.read("Y", IrType::I8);
            let index = zext8_to_i16(builder, index8);
            let sum = builder.emit(
                IrType::I16,
                IrOp::Add {
                    lhs: pointer,
                    rhs: index,
                },
            );
            builder.emit(
                IrType::I16,
                IrOp::And {
                    lhs: sum,
                    rhs: mask,
                },
            )
        }
        _ => return None,
    };
    Some(base)
}

fn load_operand(builder: &mut Builder, instruction: &DecodedInstruction) -> Option<u32> {
    if instruction.addressing_mode == A::Immediate8 {
        return Some(builder.constant(instruction.operand.unwrap_or(0) & 0xFF, IrType::I8));
    }
    let address = effective_address(builder, instruction)?;
    Some(builder.emit(IrType::I8, IrOp::Load { address, bits: 8 }))
}

fn emit_nz(builder: &mut Builder, value: u32) {
    builder.emit(IrType::I1, IrOp::SetNzFlags { value, bits: 8 });
}

fn emit_flag(builder: &mut Builder, name: &str, set: bool) {
    let value = builder.constant(set as i64, IrType::I1);
    builder.emit(
        IrType::I1,
        IrOp::WriteFlag {
            flag: name.into(),
            value,
        },
    );
}

fn emit_condition_flag(builder: &mut Builder, name: &str, condition: &str, lhs: u32, rhs: u32) {
    let value = builder.emit(
        IrType::I1,
        IrOp::CompareCondition {
            condition: condition.into(),
            lhs,
            rhs,
        },
    );
    builder.emit(
        IrType::I1,
        IrOp::WriteFlag {
            flag: name.into(),
            value,
        },
    );
}

fn emit_bit_test(builder: &mut Builder, operand: u32) {
    let accumulator = builder.read("A", IrType::I8);
    let tested = builder.emit(
        IrType::I8,
        IrOp::And {
            lhs: accumulator,
            rhs: operand,
        },
    );
    let zero = builder.constant(0, IrType::I8);
    emit_condition_flag(builder, "Z", "eq", tested, zero);

    for (flag, mask) in [("N", 0x80), ("V", 0x40)] {
        let mask = builder.constant(mask, IrType::I8);
        let bit = builder.emit(
            IrType::I8,
            IrOp::And {
                lhs: operand,
                rhs: mask,
            },
        );
        let zero = builder.constant(0, IrType::I8);
        emit_condition_flag(builder, flag, "ne", bit, zero);
    }
}

fn lift_binary_adc_sbc(
    builder: &mut Builder,
    instruction: &DecodedInstruction,
    mnemonic: &str,
) -> Option<()> {
    let rhs = load_operand(builder, instruction)?;
    let lhs = builder.read("A", IrType::I8);
    let carry_in = builder.emit(IrType::I1, IrOp::ReadFlag { flag: "C".into() });
    let result = builder.emit(
        IrType::I8,
        IrOp::Alu {
            operation: mnemonic.into(),
            lhs,
            rhs,
            width: 8,
            carry_in: Some(carry_in),
            decimal: false,
        },
    );
    builder.write("A", result);

    // Carry-out é calculado em 16 bits: ADC usa A+B+C; SBC usa A+~B+C.
    let rhs_for_carry = if mnemonic == "SBC" {
        builder.emit(
            IrType::I8,
            IrOp::Unary {
                operation: "not".into(),
                value: rhs,
            },
        )
    } else {
        rhs
    };
    let lhs16 = zext8_to_i16(builder, lhs);
    let rhs16 = zext8_to_i16(builder, rhs_for_carry);
    let carry16 = builder.emit(
        IrType::I16,
        IrOp::Unary {
            operation: "zext16".into(),
            value: carry_in,
        },
    );
    let partial = builder.emit(
        IrType::I16,
        IrOp::Add {
            lhs: lhs16,
            rhs: rhs16,
        },
    );
    let complete = builder.emit(
        IrType::I16,
        IrOp::Add {
            lhs: partial,
            rhs: carry16,
        },
    );
    let mask = builder.constant(0x00FF, IrType::I16);
    emit_condition_flag(builder, "C", "unsigned_gt", complete, mask);

    // Overflow signed usa os operandos originais e o resultado binário de 8 bits.
    let xor_operands = builder.emit(IrType::I8, IrOp::Xor { lhs, rhs });
    let same_sign = if mnemonic == "ADC" {
        builder.emit(
            IrType::I8,
            IrOp::Unary {
                operation: "not".into(),
                value: xor_operands,
            },
        )
    } else {
        xor_operands
    };
    let xor_result = builder.emit(IrType::I8, IrOp::Xor { lhs, rhs: result });
    let overflow_bits = builder.emit(
        IrType::I8,
        IrOp::And {
            lhs: same_sign,
            rhs: xor_result,
        },
    );
    let sign_mask = builder.constant(0x80, IrType::I8);
    let overflow_sign = builder.emit(
        IrType::I8,
        IrOp::And {
            lhs: overflow_bits,
            rhs: sign_mask,
        },
    );
    let zero = builder.constant(0, IrType::I8);
    emit_condition_flag(builder, "V", "ne", overflow_sign, zero);
    emit_nz(builder, result);
    Some(())
}

fn zero_extend_flag_to_i8(builder: &mut Builder, flag: &str) -> u32 {
    let source = builder.emit(IrType::I1, IrOp::ReadFlag { flag: flag.into() });
    builder.emit(
        IrType::I8,
        IrOp::Unary {
            operation: "zext8".into(),
            value: source,
        },
    )
}

fn rotate_value(builder: &mut Builder, source: u32, mnemonic: &str) -> u32 {
    // O carry inserido é o carry de entrada, antes de gravar o carry de saída.
    let carry_in = zero_extend_flag_to_i8(builder, "C");
    let one = builder.constant(1, IrType::I8);
    let seven = builder.constant(7, IrType::I8);
    let carry_out = if mnemonic == "ROL" {
        let high = builder.emit(
            IrType::I8,
            IrOp::Shr {
                value: source,
                amount: seven,
            },
        );
        builder.emit(
            IrType::I8,
            IrOp::And {
                lhs: high,
                rhs: one,
            },
        )
    } else {
        builder.emit(
            IrType::I8,
            IrOp::And {
                lhs: source,
                rhs: one,
            },
        )
    };
    let zero = builder.constant(0, IrType::I8);
    emit_condition_flag(builder, "C", "ne", carry_out, zero);

    let shifted = if mnemonic == "ROL" {
        builder.emit(
            IrType::I8,
            IrOp::Shl {
                value: source,
                amount: one,
            },
        )
    } else {
        builder.emit(
            IrType::I8,
            IrOp::Shr {
                value: source,
                amount: one,
            },
        )
    };
    let inserted_carry = if mnemonic == "ROL" {
        carry_in
    } else {
        builder.emit(
            IrType::I8,
            IrOp::Shl {
                value: carry_in,
                amount: seven,
            },
        )
    };
    let result = builder.emit(
        IrType::I8,
        IrOp::Or {
            lhs: shifted,
            rhs: inserted_carry,
        },
    );
    emit_nz(builder, result);
    result
}

fn lift_accumulator_shift(builder: &mut Builder, mnemonic: &str) {
    let source = builder.read("A", IrType::I8);
    if matches!(mnemonic, "ROL" | "ROR") {
        let result = rotate_value(builder, source, mnemonic);
        builder.write("A", result);
        return;
    }

    let one = builder.constant(1, IrType::I8);
    let seven = builder.constant(7, IrType::I8);
    let carry_bit = if mnemonic == "ASL" {
        builder.emit(
            IrType::I8,
            IrOp::Shr {
                value: source,
                amount: seven,
            },
        )
    } else {
        builder.emit(
            IrType::I8,
            IrOp::And {
                lhs: source,
                rhs: one,
            },
        )
    };
    let zero = builder.constant(0, IrType::I8);
    emit_condition_flag(builder, "C", "ne", carry_bit, zero);
    let result = if mnemonic == "ASL" {
        builder.emit(
            IrType::I8,
            IrOp::Shl {
                value: source,
                amount: one,
            },
        )
    } else {
        builder.emit(
            IrType::I8,
            IrOp::Shr {
                value: source,
                amount: one,
            },
        )
    };
    builder.write("A", result);
    emit_nz(builder, result);
}

fn lift_memory_shift(
    builder: &mut Builder,
    instruction: &DecodedInstruction,
    mnemonic: &str,
) -> bool {
    let Some(address) = effective_address(builder, instruction) else {
        return false;
    };
    let source = builder.emit(IrType::I8, IrOp::Load { address, bits: 8 });
    let result = if matches!(mnemonic, "ROL" | "ROR") {
        rotate_value(builder, source, mnemonic)
    } else {
        let one = builder.constant(1, IrType::I8);
        let seven = builder.constant(7, IrType::I8);
        let carry_bit = if mnemonic == "ASL" {
            builder.emit(
                IrType::I8,
                IrOp::Shr {
                    value: source,
                    amount: seven,
                },
            )
        } else {
            builder.emit(
                IrType::I8,
                IrOp::And {
                    lhs: source,
                    rhs: one,
                },
            )
        };
        let zero = builder.constant(0, IrType::I8);
        emit_condition_flag(builder, "C", "ne", carry_bit, zero);
        let shifted = if mnemonic == "ASL" {
            builder.emit(
                IrType::I8,
                IrOp::Shl {
                    value: source,
                    amount: one,
                },
            )
        } else {
            builder.emit(
                IrType::I8,
                IrOp::Shr {
                    value: source,
                    amount: one,
                },
            )
        };
        emit_nz(builder, shifted);
        shifted
    };
    builder.emit(
        IrType::I1,
        IrOp::Store {
            address,
            value: result,
            bits: 8,
        },
    );
    true
}

fn lift_memory_increment(
    builder: &mut Builder,
    instruction: &DecodedInstruction,
    mnemonic: &str,
) -> bool {
    let Some(address) = effective_address(builder, instruction) else {
        return false;
    };
    let source = builder.emit(IrType::I8, IrOp::Load { address, bits: 8 });
    let one = builder.constant(1, IrType::I8);
    let operation = if mnemonic == "INC" {
        IrOp::Add {
            lhs: source,
            rhs: one,
        }
    } else {
        IrOp::Sub {
            lhs: source,
            rhs: one,
        }
    };
    let result = builder.emit(IrType::I8, operation);
    builder.emit(
        IrType::I1,
        IrOp::Store {
            address,
            value: result,
            bits: 8,
        },
    );
    emit_nz(builder, result);
    true
}

fn stack_address(builder: &mut Builder) -> u32 {
    let stack_pointer = builder.read("SP", IrType::I16);
    let page_one = builder.constant(0x0100, IrType::I16);
    let address = builder.emit(
        IrType::I16,
        IrOp::Add {
            lhs: page_one,
            rhs: stack_pointer,
        },
    );
    let bus_mask = builder.constant(0x1FFF, IrType::I16);
    builder.emit(
        IrType::I16,
        IrOp::And {
            lhs: address,
            rhs: bus_mask,
        },
    )
}

fn push_stack_value(builder: &mut Builder, value: u32) {
    let address = stack_address(builder);
    builder.emit(
        IrType::I1,
        IrOp::Store {
            address,
            value,
            bits: 8,
        },
    );
    let stack_pointer = builder.read("SP", IrType::I8);
    let one = builder.constant(1, IrType::I8);
    let decremented = builder.emit(
        IrType::I8,
        IrOp::Sub {
            lhs: stack_pointer,
            rhs: one,
        },
    );
    builder.write("SP", decremented);
}

fn pop_stack_value(builder: &mut Builder) -> u32 {
    let stack_pointer = builder.read("SP", IrType::I8);
    let one = builder.constant(1, IrType::I8);
    let incremented = builder.emit(
        IrType::I8,
        IrOp::Add {
            lhs: stack_pointer,
            rhs: one,
        },
    );
    builder.write("SP", incremented);
    let stack_pointer = builder.read("SP", IrType::I16);
    let page_one = builder.constant(0x0100, IrType::I16);
    let address = builder.emit(
        IrType::I16,
        IrOp::Add {
            lhs: page_one,
            rhs: stack_pointer,
        },
    );
    let bus_mask = builder.constant(0x1FFF, IrType::I16);
    let address = builder.emit(
        IrType::I16,
        IrOp::And {
            lhs: address,
            rhs: bus_mask,
        },
    );
    builder.emit(IrType::I8, IrOp::Load { address, bits: 8 })
}

fn pack_status_register(builder: &mut Builder) -> u32 {
    // PHP empilha bits 5 e 4 como 1, conforme o formato do byte de status.
    let mut packed = builder.constant(0x30, IrType::I32);
    for (flag, bit) in [
        ("N", 7u32),
        ("V", 6),
        ("D", 3),
        ("I", 2),
        ("Z", 1),
        ("C", 0),
    ] {
        let source = builder.emit(IrType::I1, IrOp::ReadFlag { flag: flag.into() });
        let extended = builder.emit(
            IrType::I32,
            IrOp::Unary {
                operation: "zext32".into(),
                value: source,
            },
        );
        let shifted = if bit == 0 {
            extended
        } else {
            let amount = builder.constant(bit as i64, IrType::I32);
            builder.emit(
                IrType::I32,
                IrOp::Shl {
                    value: extended,
                    amount,
                },
            )
        };
        packed = builder.emit(
            IrType::I32,
            IrOp::Or {
                lhs: packed,
                rhs: shifted,
            },
        );
    }
    packed
}

fn unpack_status_register(builder: &mut Builder, status: u32) {
    for (flag, bit) in [
        ("N", 7i64),
        ("V", 6),
        ("D", 3),
        ("I", 2),
        ("Z", 1),
        ("C", 0),
    ] {
        let shifted = if bit == 0 {
            status
        } else {
            let amount = builder.constant(bit, IrType::I8);
            builder.emit(
                IrType::I8,
                IrOp::Shr {
                    value: status,
                    amount,
                },
            )
        };
        let mask = builder.constant(1, IrType::I8);
        let selected = builder.emit(
            IrType::I8,
            IrOp::And {
                lhs: shifted,
                rhs: mask,
            },
        );
        let zero = builder.constant(0, IrType::I8);
        let value = builder.emit(
            IrType::I1,
            IrOp::CompareCondition {
                condition: "ne".into(),
                lhs: selected,
                rhs: zero,
            },
        );
        builder.emit(
            IrType::I1,
            IrOp::WriteFlag {
                flag: flag.into(),
                value,
            },
        );
    }
}

fn unsupported(
    builder: &mut Builder,
    instruction: &DecodedInstruction,
    warnings: &mut Vec<String>,
) {
    builder.unsupported(instruction);
    warnings.push(format!(
        "{} em {:?} não foi elevado para IR 6507; permanece no caminho de referência.",
        instruction.mnemonic, instruction.addressing_mode
    ));
}

/// Eleva um subconjunto seguro do NMOS 6502/6507 para a IR tipada do UGEE.
/// Acesso a TIA/RIOT é representado como Load/Store e exige o barramento de runtime;
/// instruções sem semântica implementada permanecem explicitamente em fallback.
pub fn lift_6507(instructions: &[DecodedInstruction], block_ids: Vec<u32>) -> IrFunction {
    let mut builder = Builder::new();
    let mut warnings = Vec::new();
    let mut decimal_mode_known_clear = false;

    for instruction in instructions {
        match instruction.mnemonic.as_str() {
            "NOP" => {
                builder.emit(IrType::I1, IrOp::Nop);
            }
            "BIT" => {
                let Some(value) = load_operand(&mut builder, instruction) else {
                    unsupported(&mut builder, instruction, &mut warnings);
                    continue;
                };
                emit_bit_test(&mut builder, value);
            }
            "ASL" | "LSR" | "ROL" | "ROR" if instruction.addressing_mode == A::Accumulator => {
                lift_accumulator_shift(&mut builder, instruction.mnemonic.as_str());
            }
            "ASL" | "LSR" | "ROL" | "ROR" => {
                if !lift_memory_shift(&mut builder, instruction, instruction.mnemonic.as_str()) {
                    unsupported(&mut builder, instruction, &mut warnings);
                }
            }
            "INC" | "DEC" => {
                if !lift_memory_increment(&mut builder, instruction, instruction.mnemonic.as_str())
                {
                    unsupported(&mut builder, instruction, &mut warnings);
                }
            }
            "PHA" => {
                let accumulator = builder.read("A", IrType::I8);
                push_stack_value(&mut builder, accumulator);
            }
            "PHP" => {
                let status = pack_status_register(&mut builder);
                push_stack_value(&mut builder, status);
            }
            "PLA" => {
                let accumulator = pop_stack_value(&mut builder);
                builder.write("A", accumulator);
                emit_nz(&mut builder, accumulator);
            }
            "PLP" => {
                let status = pop_stack_value(&mut builder);
                unpack_status_register(&mut builder, status);
                // PLP restaura D dinamicamente; não se pode presumir modo binário depois dela.
                decimal_mode_known_clear = false;
            }
            "LDA" | "LDX" | "LDY" => {
                let Some(value) = load_operand(&mut builder, instruction) else {
                    unsupported(&mut builder, instruction, &mut warnings);
                    continue;
                };
                let register = match instruction.mnemonic.as_str() {
                    "LDA" => "A",
                    "LDX" => "X",
                    _ => "Y",
                };
                builder.write(register, value);
                emit_nz(&mut builder, value);
            }
            "STA" | "STX" | "STY" => {
                let Some(address) = effective_address(&mut builder, instruction) else {
                    unsupported(&mut builder, instruction, &mut warnings);
                    continue;
                };
                let register = match instruction.mnemonic.as_str() {
                    "STA" => "A",
                    "STX" => "X",
                    _ => "Y",
                };
                let value = builder.read(register, IrType::I8);
                builder.emit(
                    IrType::I1,
                    IrOp::Store {
                        address,
                        value,
                        bits: 8,
                    },
                );
            }
            "TAX" | "TAY" | "TXA" | "TYA" | "TSX" | "TXS" => {
                let (source, destination, sets_nz) = match instruction.mnemonic.as_str() {
                    "TAX" => ("A", "X", true),
                    "TAY" => ("A", "Y", true),
                    "TXA" => ("X", "A", true),
                    "TYA" => ("Y", "A", true),
                    "TSX" => ("SP", "X", true),
                    _ => ("X", "SP", false),
                };
                let value = builder.read(source, IrType::I8);
                builder.write(destination, value);
                if sets_nz {
                    emit_nz(&mut builder, value);
                }
            }
            "INX" | "DEX" | "INY" | "DEY" => {
                let register = if matches!(instruction.mnemonic.as_str(), "INX" | "DEX") {
                    "X"
                } else {
                    "Y"
                };
                let source = builder.read(register, IrType::I8);
                let one = builder.constant(1, IrType::I8);
                let operation = if matches!(instruction.mnemonic.as_str(), "INX" | "INY") {
                    IrOp::Add {
                        lhs: source,
                        rhs: one,
                    }
                } else {
                    IrOp::Sub {
                        lhs: source,
                        rhs: one,
                    }
                };
                let result = builder.emit(IrType::I8, operation);
                builder.write(register, result);
                emit_nz(&mut builder, result);
            }
            "CLC" | "SEC" | "CLI" | "SEI" | "CLD" | "SED" | "CLV" => {
                let (flag, set) = match instruction.mnemonic.as_str() {
                    "CLC" => ("C", false),
                    "SEC" => ("C", true),
                    "CLI" => ("I", false),
                    "SEI" => ("I", true),
                    "CLD" => ("D", false),
                    "SED" => ("D", true),
                    _ => ("V", false),
                };
                emit_flag(&mut builder, flag, set);
                if instruction.mnemonic == "CLD" {
                    decimal_mode_known_clear = true;
                }
                if instruction.mnemonic == "SED" {
                    decimal_mode_known_clear = false;
                }
            }
            "AND" | "ORA" | "EOR" => {
                let Some(rhs) = load_operand(&mut builder, instruction) else {
                    unsupported(&mut builder, instruction, &mut warnings);
                    continue;
                };
                let lhs = builder.read("A", IrType::I8);
                let operation = match instruction.mnemonic.as_str() {
                    "AND" => IrOp::And { lhs, rhs },
                    "ORA" => IrOp::Or { lhs, rhs },
                    _ => IrOp::Xor { lhs, rhs },
                };
                let result = builder.emit(IrType::I8, operation);
                builder.write("A", result);
                emit_nz(&mut builder, result);
            }
            "CMP" | "CPX" | "CPY" => {
                let Some(rhs) = load_operand(&mut builder, instruction) else {
                    unsupported(&mut builder, instruction, &mut warnings);
                    continue;
                };
                let register = match instruction.mnemonic.as_str() {
                    "CMP" => "A",
                    "CPX" => "X",
                    _ => "Y",
                };
                let lhs = builder.read(register, IrType::I8);
                let carry = builder.emit(
                    IrType::I1,
                    IrOp::CompareCondition {
                        condition: "unsigned_ge".into(),
                        lhs,
                        rhs,
                    },
                );
                builder.emit(
                    IrType::I1,
                    IrOp::WriteFlag {
                        flag: "C".into(),
                        value: carry,
                    },
                );
                let difference = builder.emit(IrType::I8, IrOp::Sub { lhs, rhs });
                emit_nz(&mut builder, difference);
            }
            "BCC" | "BCS" | "BEQ" | "BMI" | "BNE" | "BPL" | "BVC" | "BVS" => {
                let (flag, invert) = match instruction.mnemonic.as_str() {
                    "BCC" => ("C", true),
                    "BCS" => ("C", false),
                    "BEQ" => ("Z", false),
                    "BNE" => ("Z", true),
                    "BMI" => ("N", false),
                    "BPL" => ("N", true),
                    "BVC" => ("V", true),
                    _ => ("V", false),
                };
                let mut condition = builder.emit(IrType::I1, IrOp::ReadFlag { flag: flag.into() });
                if invert {
                    condition = builder.emit(
                        IrType::I1,
                        IrOp::Unary {
                            operation: "not".into(),
                            value: condition,
                        },
                    );
                }
                let target = instruction.operand.unwrap_or(0) as u64;
                let fallthrough =
                    (instruction.address as u16).wrapping_add(instruction.length as u16) as u64;
                builder.emit(
                    IrType::I1,
                    IrOp::BranchIf {
                        condition,
                        target,
                        fallthrough,
                    },
                );
            }
            "JSR" if instruction.addressing_mode == A::Absolute => {
                let return_address = (instruction.address as u16).wrapping_add(2);
                let high = builder.constant((return_address >> 8) as i64, IrType::I8);
                let low = builder.constant((return_address & 0x00FF) as i64, IrType::I8);
                // JSR empilha primeiro o byte alto e depois o baixo do PC+2.
                push_stack_value(&mut builder, high);
                push_stack_value(&mut builder, low);
                builder.emit(
                    IrType::I1,
                    IrOp::Call {
                        target: instruction.operand.unwrap_or(0) as u64,
                    },
                );
            }
            "RTS" => {
                let low = pop_stack_value(&mut builder);
                let high = pop_stack_value(&mut builder);
                let low = zext8_to_i16(&mut builder, low);
                let high = zext8_to_i16(&mut builder, high);
                let eight = builder.constant(8, IrType::I16);
                let high = builder.emit(
                    IrType::I16,
                    IrOp::Shl {
                        value: high,
                        amount: eight,
                    },
                );
                let address = builder.emit(
                    IrType::I16,
                    IrOp::Or {
                        lhs: low,
                        rhs: high,
                    },
                );
                let one = builder.constant(1, IrType::I16);
                let target = builder.emit(
                    IrType::I16,
                    IrOp::Add {
                        lhs: address,
                        rhs: one,
                    },
                );
                builder.emit(IrType::I1, IrOp::BranchIndirect { target });
            }
            "JMP" if instruction.addressing_mode == A::Absolute => {
                builder.emit(
                    IrType::I1,
                    IrOp::Branch {
                        target: instruction.operand.unwrap_or(0) as u64,
                    },
                );
            }
            "JMP" if instruction.addressing_mode == A::AbsoluteIndirect => {
                let target = indirect_jump_target(&mut builder, instruction);
                builder.emit(IrType::I1, IrOp::BranchIndirect { target });
            }
            "ADC" | "SBC" if decimal_mode_known_clear => {
                if lift_binary_adc_sbc(&mut builder, instruction, instruction.mnemonic.as_str())
                    .is_none()
                {
                    unsupported(&mut builder, instruction, &mut warnings);
                    continue;
                }
                warnings.push("ADC/SBC foram elevadas em modo binário após CLD no mesmo bloco; o modo decimal continua no caminho de referência.".into());
            }
            "ADC" | "SBC" => {
                unsupported(&mut builder, instruction, &mut warnings);
                warnings.push("ADC/SBC dependem da flag decimal D; sem CLD comprovado no bloco, a execução permanece no runtime de referência.".into());
            }
            _ => unsupported(&mut builder, instruction, &mut warnings),
        }
    }

    warnings.sort();
    warnings.dedup();
    IrFunction {
        name: "atari2600_6507_entry".into(),
        entry: instructions
            .first()
            .map(|instruction| instruction.address)
            .unwrap_or(0),
        fallthrough_pc: instructions
            .last()
            .map(|instruction| {
                (instruction.address as u16).wrapping_add(instruction.length as u16) as u64
            })
            .unwrap_or(0),
        values: builder.values,
        block_ids,
        warnings,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        optimize::{optimize_ir, validate_ir},
        platforms::atari2600::decoder::decode_6507,
    };

    #[test]
    fn lifts_enduro_entry_register_setup_and_memory_write() {
        // SEI; CLD; LDX #$FF; TXS; LDA #$00; STA $80.
        let instructions = decode_6507(
            &[0x78, 0xD8, 0xA2, 0xFF, 0x9A, 0xA9, 0x00, 0x85, 0x80],
            0xF000,
            6,
        )
        .unwrap();
        let ir = lift_6507(&instructions, vec![0]);
        assert!(ir.values.iter().any(
            |value| matches!(&value.op, IrOp::WriteRegister { register, .. } if register == "SP")
        ));
        assert!(
            ir.values
                .iter()
                .any(|value| matches!(value.op, IrOp::Store { bits: 8, .. }))
        );
        validate_ir(&ir).expect("IR inicial do Enduro válida");
    }

    #[test]
    fn lifts_conditional_branch_from_status_flag() {
        let instructions = decode_6507(&[0xD0, 0xFC], 0xF000, 1).unwrap();
        let ir = lift_6507(&instructions, vec![1]);
        assert!(
            ir.values
                .iter()
                .any(|value| matches!(value.op, IrOp::BranchIf { target: 0xEFFE, .. }))
        );
        validate_ir(&ir).expect("IR de branch 6507 válida");
    }

    #[test]
    fn lifts_bit_and_updates_zero_negative_and_overflow_flags() {
        let instructions = decode_6507(&[0x24, 0x10], 0xF000, 1).unwrap();
        let ir = lift_6507(&instructions, vec![0]);
        let flags: Vec<_> = ir
            .values
            .iter()
            .filter_map(|value| match &value.op {
                IrOp::WriteFlag { flag, .. } => Some(flag.as_str()),
                _ => None,
            })
            .collect();
        assert!(flags.contains(&"Z"));
        assert!(flags.contains(&"N"));
        assert!(flags.contains(&"V"));
        let mut ir = ir;
        optimize_ir(&mut ir).expect("otimização da IR de BIT");
        validate_ir(&ir).expect("IR de BIT válida");
    }

    #[test]
    fn lifts_accumulator_asl_and_lsr_with_carry_and_nz_flags() {
        for opcode in [0x0A, 0x4A] {
            let instructions = decode_6507(&[opcode], 0xF000, 1).unwrap();
            let mut ir = lift_6507(&instructions, vec![0]);
            assert!(
                ir.values
                    .iter()
                    .any(|value| matches!(value.op, IrOp::Shl { .. } | IrOp::Shr { .. }))
            );
            assert!(
                ir.values
                    .iter()
                    .any(|value| matches!(&value.op, IrOp::WriteFlag { flag, .. } if flag == "C"))
            );
            assert!(
                ir.values
                    .iter()
                    .any(|value| matches!(value.op, IrOp::SetNzFlags { bits: 8, .. }))
            );
            optimize_ir(&mut ir).expect("otimização da IR de deslocamento");
            validate_ir(&ir).expect("IR de deslocamento do acumulador válida");
        }
    }

    #[test]
    fn lifts_memory_inc_dec_and_rotates_with_bus_effects() {
        // INC $80; DEC $81; ROL $82; ROR $83.
        let instructions =
            decode_6507(&[0xE6, 0x80, 0xC6, 0x81, 0x26, 0x82, 0x66, 0x83], 0xF000, 4).unwrap();
        assert!(
            instructions
                .iter()
                .all(|instruction| instruction.supported_for_lifting)
        );
        let mut ir = lift_6507(&instructions, vec![0]);
        assert_eq!(
            ir.values
                .iter()
                .filter(|value| matches!(value.op, IrOp::Load { bits: 8, .. }))
                .count(),
            4
        );
        assert_eq!(
            ir.values
                .iter()
                .filter(|value| matches!(value.op, IrOp::Store { bits: 8, .. }))
                .count(),
            4
        );
        assert!(
            ir.values
                .iter()
                .any(|value| matches!(&value.op, IrOp::WriteFlag { flag, .. } if flag == "C"))
        );
        optimize_ir(&mut ir).expect("otimização de RMW 6507");
        validate_ir(&ir).expect("IR de RMW 6507 válida");
    }

    #[test]
    fn lifts_accumulator_rotates_and_stack_status_operations() {
        // SEC; ROL A; PHA; PHP; PLA; PLP; ROR A.
        let instructions =
            decode_6507(&[0x38, 0x2A, 0x48, 0x08, 0x68, 0x28, 0x6A], 0xF000, 7).unwrap();
        assert!(
            instructions
                .iter()
                .all(|instruction| instruction.supported_for_lifting)
        );
        let mut ir = lift_6507(&instructions, vec![0]);
        assert!(
            ir.values
                .iter()
                .any(|value| matches!(value.op, IrOp::ReadFlag { .. }))
        );
        assert!(
            ir.values
                .iter()
                .any(|value| matches!(value.op, IrOp::Load { bits: 8, .. }))
        );
        assert!(
            ir.values
                .iter()
                .any(|value| matches!(value.op, IrOp::Store { bits: 8, .. }))
        );
        assert!(
            ir.values
                .iter()
                .any(|value| matches!(&value.op, IrOp::WriteFlag { flag, .. } if flag == "N"))
        );
        optimize_ir(&mut ir).expect("otimização de stack/flags 6507");
        validate_ir(&ir).expect("IR de stack/flags 6507 válida");
    }

    #[test]
    fn lifts_jsr_and_rts_with_real_6502_return_stack_order() {
        // JSR $F123; RTS. O JSR empilha PC+2 (F002), alto antes do baixo.
        let instructions = decode_6507(&[0x20, 0x23, 0xF1, 0x60], 0xF000, 2).unwrap();
        assert!(
            instructions
                .iter()
                .all(|instruction| instruction.supported_for_lifting)
        );
        let mut ir = lift_6507(&instructions, vec![0]);
        let constants: std::collections::HashMap<u32, i64> = ir
            .values
            .iter()
            .filter_map(|value| match value.op {
                IrOp::Const { value: constant } => Some((value.id, constant)),
                _ => None,
            })
            .collect();
        let pushed_bytes: Vec<i64> = ir
            .values
            .iter()
            .filter_map(|value| match value.op {
                IrOp::Store {
                    value: stored,
                    bits: 8,
                    ..
                } => constants.get(&stored).copied(),
                _ => None,
            })
            .collect();
        assert_eq!(pushed_bytes, vec![0xF0, 0x02]);
        assert!(
            ir.values
                .iter()
                .any(|value| matches!(value.op, IrOp::Call { target: 0xF123 }))
        );
        assert!(
            ir.values
                .iter()
                .any(|value| matches!(value.op, IrOp::BranchIndirect { .. }))
        );
        optimize_ir(&mut ir).expect("otimização de JSR/RTS");
        validate_ir(&ir).expect("IR de JSR/RTS válida");
    }

    #[test]
    fn lifts_jmp_indirect_with_nmos_page_boundary_wrap() {
        let instructions = decode_6507(&[0x6C, 0xFF, 0x12], 0xF000, 1).unwrap();
        assert!(instructions[0].supported_for_lifting);
        let mut ir = lift_6507(&instructions, vec![0]);
        let constants: Vec<i64> = ir
            .values
            .iter()
            .filter_map(|value| match value.op {
                IrOp::Const { value } => Some(value),
                _ => None,
            })
            .collect();
        assert!(constants.contains(&0x12FF));
        assert!(constants.contains(&0x1200));
        assert!(
            ir.values
                .iter()
                .any(|value| matches!(value.op, IrOp::BranchIndirect { .. }))
        );
        optimize_ir(&mut ir).expect("otimização de JMP indireto");
        validate_ir(&ir).expect("IR de JMP indireto válida");
    }

    #[test]
    fn lifts_zero_page_indirect_indexed_load_and_store() {
        // LDA ($80),Y; STA ($80),Y; ORA ($80,X).
        let instructions = decode_6507(&[0xB1, 0x80, 0x91, 0x80, 0x01, 0x80], 0xF000, 3).unwrap();
        assert!(
            instructions
                .iter()
                .all(|instruction| instruction.supported_for_lifting)
        );
        let mut ir = lift_6507(&instructions, vec![0]);
        assert!(
            ir.values
                .iter()
                .filter(|value| matches!(value.op, IrOp::Load { bits: 8, .. }))
                .count()
                >= 4
        );
        assert!(
            ir.values
                .iter()
                .any(|value| matches!(value.op, IrOp::Store { bits: 8, .. }))
        );
        assert!(
            !ir.values
                .iter()
                .any(|value| matches!(value.op, IrOp::Unsupported { .. }))
        );
        optimize_ir(&mut ir).expect("otimização indireta indexada");
        validate_ir(&ir).expect("IR indireta indexada válida");
    }

    #[test]
    fn lifts_adc_after_cld_with_carry_and_overflow_flags() {
        // CLD; SEC; LDA #$7F; ADC #$01.
        let instructions = decode_6507(&[0xD8, 0x38, 0xA9, 0x7F, 0x69, 0x01], 0xF000, 4).unwrap();
        let mut ir = lift_6507(&instructions, vec![0]);
        assert!(
            ir.values
                .iter()
                .any(|value| matches!(&value.op, IrOp::WriteFlag { flag, .. } if flag == "C"))
        );
        assert!(
            ir.values
                .iter()
                .any(|value| matches!(&value.op, IrOp::WriteFlag { flag, .. } if flag == "V"))
        );
        assert!(ir.values.iter().any(|value| matches!(&value.op, IrOp::Alu { operation, decimal: false, .. } if operation == "ADC")));
        optimize_ir(&mut ir).expect("otimização ADC binário");
        validate_ir(&ir).expect("IR ADC binário válida");
    }

    #[test]
    fn plp_invalidates_the_static_decimal_clear_proof() {
        // CLD; PLP; ADC #$01. PLP pode restaurar D=1, então ADC precisa ficar em fallback.
        let instructions = decode_6507(&[0xD8, 0x28, 0x69, 0x01], 0xF000, 3).unwrap();
        let ir = lift_6507(&instructions, vec![0]);
        assert!(ir.values.iter().any(
            |value| matches!(&value.op, IrOp::Unsupported { mnemonic, .. } if mnemonic == "ADC")
        ));
        assert!(
            ir.warnings
                .iter()
                .any(|warning| warning.contains("flag decimal D"))
        );
        validate_ir(&ir).expect("IR após PLP mantém ADC em fallback");
    }

    #[test]
    fn decimal_alu_is_kept_in_reference_path_without_proven_cld() {
        let instructions = decode_6507(&[0x69, 0x01], 0xF000, 1).unwrap();
        let ir = lift_6507(&instructions, vec![0]);
        assert!(
            ir.values
                .iter()
                .any(|value| matches!(value.op, IrOp::Unsupported { .. }))
        );
        assert!(
            ir.warnings
                .iter()
                .any(|warning| warning.contains("flag decimal D"))
        );
        validate_ir(&ir).expect("fallback decimal válido");
    }
}
