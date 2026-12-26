use crate::{
    backend::{CONTEXT_REGISTERS_OFFSET, Emitter},
    error::RecompilerError,
};

pub(crate) fn register_index(name: &str) -> Option<u8> {
    match name {
        "A" => Some(0),
        "X" => Some(1),
        "Y" => Some(2),
        "S" => Some(3),
        "D" => Some(4),
        "DBR" => Some(5),
        "PBR" => Some(6),
        "PC" => Some(7),
        "P" => Some(8),
        "B" => Some(9),
        _ => None,
    }
}

pub(crate) fn flag_bit(name: &str) -> Option<u8> {
    match name {
        "C" => Some(0),
        "Z" => Some(1),
        "I" => Some(2),
        "D" => Some(3),
        "X" => Some(4),
        "M" => Some(5),
        "V" => Some(6),
        "N" => Some(7),
        _ => None,
    }
}

pub(crate) fn emit_accumulator_low_byte(emit: &mut Emitter, source: u32) {
    let offset = CONTEXT_REGISTERS_OFFSET;
    emit.load_context_rax(offset);
    emit.bytes(&[0x48, 0x25, 0x00, 0xFF, 0xFF, 0xFF]); // preserva o byte B de A
    emit.load_local_r10(source);
    emit.bytes(&[0x4C, 0x09, 0xD0]);
    emit.store_context_rax(offset);
}

pub(crate) fn emit_alu_with_p_offset(
    emit: &mut Emitter,
    operation: &str,
    lhs: u32,
    rhs: u32,
    carry_in: Option<u32>,
    width: u8,
    decimal: bool,
    result_id: u32,
    p: u32,
) -> Result<(), RecompilerError> {
    if !matches!(width, 8 | 16) {
        return Err(RecompilerError::Unsupported(format!(
            "largura ALU 65816 não suportada: {width}"
        )));
    }
    if decimal {
        return Err(RecompilerError::Unsupported(
            "modo decimal BCD da ALU 65816 ainda não possui lowering nativo".into(),
        ));
    }
    if !matches!(operation, "ADC" | "SBC" | "CMP") {
        return Err(RecompilerError::Unsupported(format!(
            "operação ALU 65816 '{operation}' sem lowering"
        )));
    }
    let mask = if width == 8 { 0xFFu32 } else { 0xFFFFu32 };
    let sign = if width == 8 { 0x80u32 } else { 0x8000u32 };
    emit.load_local_rax(lhs);
    emit.load_local_r10(rhs);
    if operation == "CMP" {
        emit.bytes(&[0x44, 0x39, 0xD0]); // cmp eax,r10d
        emit.bytes(&[0x41, 0x0F, 0x93, 0xC0, 0x45, 0x0F, 0xB6, 0xC0]); // C = lhs >= rhs
        emit.bytes(&[0x44, 0x29, 0xD0]); // eax = lhs-rhs
    } else {
        let carry = carry_in.ok_or_else(|| {
            RecompilerError::InvalidFormat(format!("{operation} exige carry_in na IR"))
        })?;
        emit.load_local_rcx(carry);
        if operation == "SBC" {
            emit.bytes(&[0x41, 0xF7, 0xD2, 0x41, 0x81, 0xE2]);
            emit.u32(mask); // rhs = (~rhs) & mask
        }
        emit.bytes(&[0x44, 0x01, 0xD0, 0x01, 0xC8]); // eax = lhs + rhs + carry
        emit.bytes(&[0x41, 0x89, 0xC3]); // r11d = soma completa
        emit.bytes(&[0x41, 0x81, 0xFB]);
        emit.u32(mask); // cmp r11d, máscara
        emit.bytes(&[0x41, 0x0F, 0x97, 0xC0, 0x45, 0x0F, 0xB6, 0xC0]); // C = soma > máscara
    }
    emit.bytes(&[0x25]);
    emit.u32(mask); // resultado limitado a 8/16 bits
    emit.bytes(&[0x41, 0x89, 0xC3]); // r11d = resultado final
    if operation != "CMP" {
        // V = (~(A^B) & (A^R) & sinal) para ADC;
        // V = ((A^B) & (A^R) & sinal) para SBC.
        emit.load_local_rcx(lhs);
        emit.load_local_r10(rhs);
        emit.bytes(&[0x89, 0xCA, 0x44, 0x31, 0xD2]); // edx = A; edx ^= B
        if operation == "ADC" {
            emit.bytes(&[0xF7, 0xD2]);
        } // ~ (A^B)
        emit.bytes(&[0x44, 0x31, 0xD9, 0x21, 0xCA, 0x81, 0xE2]);
        emit.u32(sign); // &(A^R)&sign
        emit.bytes(&[0x85, 0xD2, 0x41, 0x0F, 0x95, 0xC1, 0x45, 0x0F, 0xB6, 0xC9]); // R9D = V
    }
    emit.load_context_rax(p);
    let clear_mask = if operation == "CMP" {
        0xFFFF_FF7Cu32
    } else {
        0xFFFF_FF3Cu32
    };
    emit.bytes(&[0x25]);
    emit.u32(clear_mask);
    emit.bytes(&[0x44, 0x09, 0xC0]); // C -> P.C
    if operation != "CMP" {
        emit.bytes(&[0x41, 0xC1, 0xE1, 0x06, 0x44, 0x09, 0xC8]); // V -> P.V
    }
    emit.store_context_rax(p);
    emit.bytes(&[0x4C, 0x89, 0xD8]); // rax = r11
    emit.store_local_rax(result_id);
    Ok(())
}

pub(crate) fn emit_set_nz_with_p_offset(
    emit: &mut Emitter,
    value: u32,
    bits: u8,
    p: u32,
) -> Result<(), RecompilerError> {
    emit.load_local_rax(value);
    emit.bytes(&[0x45, 0x8B, 0x9C, 0x24]);
    emit.u32(p); // r11d = P
    emit.bytes(&[0x41, 0x81, 0xE3, 0x7D, 0xFF, 0xFF, 0xFF]); // limpa N e Z
    match bits {
        8 => emit.bytes(&[0x84, 0xC0]),        // test al,al
        16 => emit.bytes(&[0x66, 0x85, 0xC0]), // test ax,ax
        32 => emit.bytes(&[0x85, 0xC0]),       // test eax,eax
        64 => emit.bytes(&[0x48, 0x85, 0xC0]), // test rax,rax
        _ => {
            return Err(RecompilerError::Unsupported(format!(
                "largura de flags N/Z inválida: {bits}"
            )));
        }
    }
    emit.bytes(&[
        0x41, 0x0F, 0x94, 0xC2, 0x45, 0x0F, 0xB6, 0xD2, 0x41, 0xC1, 0xE2, 0x01, 0x45, 0x09, 0xD3,
    ]); // Z -> bit 1
    match bits {
        8 => emit.bytes(&[0xF6, 0xC0, 0x80]),
        16 => emit.bytes(&[0x66, 0xF7, 0xC0, 0x00, 0x80]),
        32 => emit.bytes(&[0x85, 0xC0]),
        64 => emit.bytes(&[0x48, 0x85, 0xC0]),
        _ => unreachable!(),
    }
    let negative_cc = if bits == 32 || bits == 64 { 0x98 } else { 0x95 }; // SETS or SETNE
    emit.bytes(&[
        0x41,
        0x0F,
        negative_cc,
        0xC2,
        0x45,
        0x0F,
        0xB6,
        0xD2,
        0x41,
        0xC1,
        0xE2,
        0x07,
        0x45,
        0x09,
        0xD3,
    ]); // N -> bit 7
    emit.bytes(&[0x45, 0x89, 0x9C, 0x24]);
    emit.u32(p);
    Ok(())
}

#[cfg(test)]
mod tests {
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    use super::*;
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    use crate::{
        backend::{HostAbi, generate_x86_64},
        model::{ConsoleTarget, IrFunction, IrOp, IrType, IrValue},
    };
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[repr(C)]
    struct TestContext {
        memory: *mut u8,
        memory_length: u64,
        registers: [u64; 40],
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    unsafe extern "C" {
        fn mmap(
            address: *mut std::ffi::c_void,
            length: usize,
            protection: i32,
            flags: i32,
            fd: i32,
            offset: i64,
        ) -> *mut std::ffi::c_void;
        fn munmap(address: *mut std::ffi::c_void, length: usize) -> i32;
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    fn execute_snes_alu(
        operation: &str,
        a: u64,
        rhs: i64,
        carry: u64,
        p: u64,
    ) -> (u32, TestContext) {
        use std::{ffi::c_void, ptr};
        let mut values = vec![
            IrValue {
                id: 1,
                ty: IrType::I8,
                op: IrOp::ReadRegister {
                    register: "A".into(),
                },
            },
            IrValue {
                id: 2,
                ty: IrType::I8,
                op: IrOp::Const { value: rhs },
            },
        ];
        let carry_id = if operation == "CMP" {
            None
        } else {
            values.push(IrValue {
                id: 3,
                ty: IrType::I1,
                op: IrOp::ReadFlag { flag: "C".into() },
            });
            Some(3)
        };
        values.push(IrValue {
            id: 4,
            ty: IrType::I8,
            op: IrOp::Alu {
                operation: operation.into(),
                lhs: 1,
                rhs: 2,
                width: 8,
                carry_in: carry_id,
                decimal: false,
            },
        });
        if operation != "CMP" {
            values.push(IrValue {
                id: 5,
                ty: IrType::I1,
                op: IrOp::WriteRegister {
                    register: "A".into(),
                    value: 4,
                },
            });
        }
        let flags_id = values.iter().map(|value| value.id).max().unwrap_or(0) + 1;
        values.push(IrValue {
            id: flags_id,
            ty: IrType::I1,
            op: IrOp::SetNzFlags { value: 4, bits: 8 },
        });
        let f = IrFunction {
            name: "alu_test".into(),
            entry: 0x8000,
            fallthrough_pc: 0x8004,
            values,
            block_ids: vec![0],
            warnings: vec![],
        };
        let native = generate_x86_64(&f, ConsoleTarget::Snes, HostAbi::SystemV).unwrap();
        let page = unsafe {
            mmap(
                ptr::null_mut(),
                native.code.len().max(1),
                7,
                0x02 | 0x20,
                -1,
                0,
            )
        };
        assert_ne!(page as isize, -1, "mmap para código executável falhou");
        unsafe {
            ptr::copy_nonoverlapping(native.code.as_ptr(), page.cast::<u8>(), native.code.len());
        }
        let mut context = TestContext {
            memory: ptr::null_mut(),
            memory_length: 0,
            registers: [0; 40],
        };
        context.registers[0] = a;
        context.registers[8] = p;
        context.registers[8] = (p & !1) | (carry & 1);
        let entry: unsafe extern "C" fn(*mut TestContext) -> u32 =
            unsafe { std::mem::transmute(page) };
        let next = unsafe { entry(&mut context) };
        assert_eq!(unsafe { munmap(page, native.code.len().max(1)) }, 0);
        (next, context)
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn executes_65816_adc_and_preserves_accumulator_high_byte_and_flags() {
        let (next, context) = execute_snes_alu("ADC", 0xAB7F, 0, 1, 0x20);
        assert_eq!(next, 0x8004);
        assert_eq!(context.registers[0], 0xAB80);
        assert_eq!(context.registers[8] & 0xFF, 0xE0); // M, V e N; C/Z limpos.
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn executes_65816_sbc_with_borrow_semantics() {
        let (next, context) = execute_snes_alu("SBC", 0x1200, 1, 1, 0x20);
        assert_eq!(next, 0x8004);
        assert_eq!(context.registers[0], 0x12FF);
        assert_eq!(context.registers[8] & 0xFF, 0xA0); // M e N; sem carry/overflow.
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn cmp_preserves_overflow_flag_and_sets_carry_and_negative() {
        let (next, context) = execute_snes_alu("CMP", 0x0001, 2, 0, 0x60);
        assert_eq!(next, 0x8004);
        assert_eq!(context.registers[0], 0x0001); // CMP não altera A.
        assert_eq!(context.registers[8] & 0xFF, 0xE0); // M, V preservado e N.
    }
}
