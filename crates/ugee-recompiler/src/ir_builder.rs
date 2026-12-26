use crate::model::{DecodedInstruction, IrOp, IrType, IrValue};

pub(crate) struct Builder {
    pub(crate) values: Vec<IrValue>,
    next: u32,
}
impl Builder {
    pub(crate) fn new() -> Self {
        Self {
            values: Vec::new(),
            next: 1,
        }
    }
    pub(crate) fn emit(&mut self, ty: IrType, op: IrOp) -> u32 {
        let id = self.next;
        self.next += 1;
        self.values.push(IrValue { id, ty, op });
        id
    }
    pub(crate) fn constant(&mut self, value: i64, ty: IrType) -> u32 {
        self.emit(ty, IrOp::Const { value })
    }
    pub(crate) fn read(&mut self, register: &str, ty: IrType) -> u32 {
        self.emit(
            ty,
            IrOp::ReadRegister {
                register: register.into(),
            },
        )
    }
    pub(crate) fn write(&mut self, register: &str, value: u32) {
        self.emit(
            IrType::I1,
            IrOp::WriteRegister {
                register: register.into(),
                value,
            },
        );
    }
    pub(crate) fn unsupported(&mut self, ins: &DecodedInstruction) {
        self.emit(
            IrType::I1,
            IrOp::Unsupported {
                mnemonic: ins.mnemonic.clone(),
                bytes: ins.bytes.clone(),
            },
        );
    }
}
