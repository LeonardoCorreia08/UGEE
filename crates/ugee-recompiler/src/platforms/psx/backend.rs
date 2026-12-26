pub(crate) fn register_index(name: &str) -> Option<u8> {
    if name == "HI" {
        Some(32)
    } else if name == "LO" {
        Some(33)
    } else if let Some(number) = name.strip_prefix('r') {
        number.parse::<u8>().ok().filter(|value| *value < 32)
    } else {
        None
    }
}

pub(crate) fn is_zero_register(name: &str) -> bool {
    name == "r0"
}

#[cfg(test)]
mod tests {
    use crate::{
        backend::{HostAbi, generate_x86_64},
        model::{ConsoleTarget, IrFunction, IrOp, IrType, IrValue},
    };
    #[test]
    fn emits_nonempty_x64_code_for_simple_psx_block() {
        let f = IrFunction {
            name: "block".into(),
            entry: 0x80010000,
            fallthrough_pc: 0x80010004,
            values: vec![
                IrValue {
                    id: 1,
                    ty: IrType::I32,
                    op: IrOp::Const { value: 7 },
                },
                IrValue {
                    id: 2,
                    ty: IrType::I1,
                    op: IrOp::WriteRegister {
                        register: "r8".into(),
                        value: 1,
                    },
                },
            ],
            block_ids: vec![0],
            warnings: vec![],
        };
        let code = generate_x86_64(&f, ConsoleTarget::Psx, HostAbi::WindowsX64).unwrap();
        assert!(code.code.len() > 20);
        assert_eq!(code.code[0], 0x55);
        assert_eq!(code.code.last(), Some(&0xC3));
    }
    #[test]
    fn lowers_guest_memory_loads_through_the_psx_bus_callback() {
        let f = IrFunction {
            name: "memory".into(),
            entry: 0x80010000,
            fallthrough_pc: 0x80010004,
            values: vec![
                IrValue {
                    id: 1,
                    ty: IrType::I32,
                    op: IrOp::Const { value: 0x100 },
                },
                IrValue {
                    id: 2,
                    ty: IrType::I32,
                    op: IrOp::Load {
                        address: 1,
                        bits: 32,
                    },
                },
            ],
            block_ids: vec![0],
            warnings: vec![],
        };
        let native = generate_x86_64(&f, ConsoleTarget::Psx, HostAbi::SystemV).unwrap();
        assert!(
            native
                .code
                .windows(3)
                .any(|bytes| bytes == [0x41, 0xFF, 0xD3])
        );
        assert!(
            native
                .code
                .windows(4)
                .any(|bytes| bytes == [0x4D, 0x8B, 0x9C, 0x24])
        );
    }

    #[test]
    fn refuses_unsupported_ir_instead_of_emitting_partial_native_code() {
        let f = IrFunction {
            name: "bad".into(),
            entry: 0,
            fallthrough_pc: 1,
            values: vec![IrValue {
                id: 1,
                ty: IrType::I1,
                op: IrOp::Unsupported {
                    mnemonic: "COP".into(),
                    bytes: vec![0x02],
                },
            }],
            block_ids: vec![],
            warnings: vec![],
        };
        assert!(generate_x86_64(&f, ConsoleTarget::Psx, HostAbi::SystemV).is_err());
    }
}
