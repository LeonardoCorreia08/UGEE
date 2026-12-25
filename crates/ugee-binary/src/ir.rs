#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IrType { I8, I16, I32, I64, Ptr }

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IrOp {
    Constant { dst: u32, value: i64, ty: IrType },
    Add { dst: u32, lhs: u32, rhs: u32, ty: IrType },
    Load { dst: u32, address: u32, ty: IrType },
    Store { address: u32, value: u32, ty: IrType },
    Branch { target: u64 },
    Return,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct IrFunction { pub name: String, pub ops: Vec<IrOp> }
