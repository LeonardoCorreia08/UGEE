use crate::{
    error::RecompilerError,
    model::{IrFunction, IrOp, IrType},
};
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OptimizationStats {
    pub constants_folded: usize,
    pub branches_simplified: usize,
    pub no_ops_removed: usize,
    #[serde(default)]
    pub dead_values_removed: usize,
}

fn referenced_values(op: &IrOp) -> Vec<u32> {
    match op {
        IrOp::WriteRegister { value, .. }
        | IrOp::WriteFlag { value, .. }
        | IrOp::SetNzFlags { value, .. }
        | IrOp::Unary { value, .. }
        | IrOp::BranchIndirect { target: value }
        | IrOp::CallIndirect { target: value } => vec![*value],
        IrOp::Shl { value, amount } | IrOp::Shr { value, amount } | IrOp::Sar { value, amount } => {
            vec![*value, *amount]
        }
        IrOp::Add { lhs, rhs }
        | IrOp::Sub { lhs, rhs }
        | IrOp::And { lhs, rhs }
        | IrOp::Or { lhs, rhs }
        | IrOp::Xor { lhs, rhs }
        | IrOp::Compare { lhs, rhs }
        | IrOp::CompareCondition { lhs, rhs, .. }
        | IrOp::Mul { lhs, rhs }
        | IrOp::Div { lhs, rhs } => vec![*lhs, *rhs],
        IrOp::Alu {
            lhs, rhs, carry_in, ..
        } => {
            let mut values = vec![*lhs, *rhs];
            if let Some(id) = carry_in {
                values.push(*id);
            }
            values
        }
        IrOp::Load { address, .. } => vec![*address],
        IrOp::Store { address, value, .. } => vec![*address, *value],
        IrOp::BranchIf { condition, .. } => vec![*condition],
        _ => Vec::new(),
    }
}

fn requires_i1_result(op: &IrOp) -> bool {
    matches!(
        op,
        IrOp::WriteRegister { .. }
            | IrOp::WriteFlag { .. }
            | IrOp::SetNzFlags { .. }
            | IrOp::Compare { .. }
            | IrOp::CompareCondition { .. }
            | IrOp::Store { .. }
            | IrOp::ReadFlag { .. }
            | IrOp::Branch { .. }
            | IrOp::BranchIf { .. }
            | IrOp::BranchIndirect { .. }
            | IrOp::CallIndirect { .. }
            | IrOp::Call { .. }
            | IrOp::Return
            | IrOp::Nop
            | IrOp::Unsupported { .. }
    )
}

fn is_address_type(ty: IrType) -> bool {
    matches!(ty, IrType::I16 | IrType::I32 | IrType::I64 | IrType::Ptr)
}

/// Valida IDs, ordem SSA, tipos de operandos e larguras de memória antes de
/// qualquer otimização ou emissão de código nativo.
pub fn validate_ir(function: &IrFunction) -> Result<(), RecompilerError> {
    let mut defined = HashSet::new();
    let mut types = HashMap::new();

    for value in &function.values {
        if value.id == 0 {
            return Err(RecompilerError::InvalidFormat(
                "ID zero é reservado na IR".into(),
            ));
        }
        if !defined.insert(value.id) {
            return Err(RecompilerError::InvalidFormat(format!(
                "valor IR duplicado: %{}",
                value.id
            )));
        }
        for id in referenced_values(&value.op) {
            if !defined.contains(&id) {
                return Err(RecompilerError::InvalidFormat(format!(
                    "valor IR %{} usado antes de ser definido em %{}",
                    id, value.id
                )));
            }
        }
        types.insert(value.id, value.ty);
    }

    for value in &function.values {
        let ty = value.ty;
        let operand_type = |id: &u32| {
            types.get(id).copied().ok_or_else(|| {
                RecompilerError::InvalidFormat(format!(
                    "operando IR %{} não possui tipo registrado",
                    id
                ))
            })
        };

        if requires_i1_result(&value.op) && ty != IrType::I1 {
            return Err(RecompilerError::InvalidFormat(format!(
                "operação {:?} deve produzir I1, mas %{} foi declarado como {:?}",
                value.op, value.id, ty
            )));
        }

        match &value.op {
            IrOp::Add { lhs, rhs }
            | IrOp::Sub { lhs, rhs }
            | IrOp::And { lhs, rhs }
            | IrOp::Or { lhs, rhs }
            | IrOp::Xor { lhs, rhs }
            | IrOp::Mul { lhs, rhs }
            | IrOp::Div { lhs, rhs } => {
                if operand_type(lhs)? != ty || operand_type(rhs)? != ty {
                    return Err(RecompilerError::InvalidFormat(format!(
                        "operandos e resultado de {:?} em %{} devem possuir o mesmo tipo {:?}",
                        value.op, value.id, ty
                    )));
                }
            }
            IrOp::Shl {
                value: source,
                amount,
            }
            | IrOp::Shr {
                value: source,
                amount,
            }
            | IrOp::Sar {
                value: source,
                amount,
            } => {
                let amount_type = operand_type(amount)?;
                if operand_type(source)? != ty
                    || !matches!(
                        amount_type,
                        IrType::I8 | IrType::I16 | IrType::I32 | IrType::I64
                    )
                {
                    return Err(RecompilerError::InvalidFormat(format!(
                        "operação de deslocamento em %{} exige fonte do tipo de resultado e quantidade inteira",
                        value.id
                    )));
                }
            }
            IrOp::Unary {
                operation,
                value: source,
            } => {
                let source_type = operand_type(source)?;
                let valid = match operation.as_str() {
                    "not" | "neg" => source_type == ty,
                    "zext8" => source_type == IrType::I1 && ty == IrType::I8,
                    "zext16" => matches!(source_type, IrType::I1 | IrType::I8) && ty == IrType::I16,
                    "zext32" => {
                        (source_type == IrType::I1 && ty == IrType::I32)
                            || (source_type == IrType::I32 && ty == IrType::I64)
                    }
                    "sext32" => source_type == IrType::I32 && ty == IrType::I64,
                    "trunc32" => source_type == IrType::I64 && ty == IrType::I32,
                    "sext8" | "sext16" => source_type == IrType::I32 && ty == IrType::I32,
                    _ => false,
                };
                if !valid {
                    return Err(RecompilerError::InvalidFormat(format!(
                        "operação unária '{}' possui tipos incompatíveis em %{}: {:?} -> {:?}",
                        operation, value.id, source_type, ty
                    )));
                }
            }
            IrOp::Compare { lhs, rhs } => {
                if ty != IrType::I1 || operand_type(lhs)? != operand_type(rhs)? {
                    return Err(RecompilerError::InvalidFormat(format!(
                        "comparação em %{} exige operandos do mesmo tipo e resultado I1",
                        value.id
                    )));
                }
            }
            IrOp::CompareCondition {
                condition,
                lhs,
                rhs,
            } => {
                if ty != IrType::I1
                    || operand_type(lhs)? != operand_type(rhs)?
                    || !matches!(
                        condition.as_str(),
                        "eq" | "ne"
                            | "signed_lt"
                            | "signed_gt"
                            | "signed_le"
                            | "signed_ge"
                            | "unsigned_lt"
                            | "unsigned_gt"
                            | "unsigned_le"
                            | "unsigned_ge"
                    )
                {
                    return Err(RecompilerError::InvalidFormat(format!(
                        "comparação condicionada em %{} possui condição, operandos ou resultado inválidos",
                        value.id
                    )));
                }
            }
            IrOp::BranchIf { condition, .. } => {
                if operand_type(condition)? != IrType::I1 {
                    return Err(RecompilerError::InvalidFormat(format!(
                        "condição do BranchIf %{} não possui tipo I1",
                        condition
                    )));
                }
            }
            IrOp::Load { address, bits } => {
                if !matches!(*bits, 8 | 16 | 32 | 64)
                    || ty.bit_width() < *bits
                    || !is_address_type(operand_type(address)?)
                {
                    return Err(RecompilerError::InvalidFormat(format!(
                        "tipo/endereço incompatível com carga de {bits} bits em %{}",
                        value.id
                    )));
                }
            }
            IrOp::Store {
                address,
                value: stored,
                bits,
            } => {
                if !matches!(*bits, 8 | 16 | 32 | 64)
                    || !is_address_type(operand_type(address)?)
                    || operand_type(stored)?.bit_width() < *bits
                {
                    return Err(RecompilerError::InvalidFormat(format!(
                        "valor/endereço incompatível com armazenamento de {bits} bits em %{}",
                        value.id
                    )));
                }
            }
            IrOp::SetNzFlags {
                value: source,
                bits,
            } => {
                if !matches!(*bits, 8 | 16 | 32) || operand_type(source)?.bit_width() < *bits {
                    return Err(RecompilerError::InvalidFormat(format!(
                        "fonte %{} incompatível com atualização N/Z de {bits} bits em %{}",
                        source, value.id
                    )));
                }
            }
            IrOp::WriteFlag { value: source, .. } => {
                if operand_type(source)? != IrType::I1 {
                    return Err(RecompilerError::InvalidFormat(format!(
                        "valor de escrita de flag %{} deve ser I1",
                        source
                    )));
                }
            }
            IrOp::Alu {
                operation,
                lhs,
                rhs,
                width,
                carry_in,
                ..
            } => {
                let expected = match *width {
                    8 => IrType::I8,
                    16 => IrType::I16,
                    _ => {
                        return Err(RecompilerError::InvalidFormat(format!(
                            "largura ALU inválida na IR: {width}"
                        )));
                    }
                };
                if ty != expected
                    || operand_type(lhs)? != expected
                    || operand_type(rhs)? != expected
                {
                    return Err(RecompilerError::InvalidFormat(format!(
                        "operandos/resultado da ALU em %{} devem possuir tipo {:?}",
                        value.id, expected
                    )));
                }
                if !matches!(operation.as_str(), "ADC" | "SBC" | "CMP") {
                    return Err(RecompilerError::InvalidFormat(format!(
                        "operação ALU não reconhecida: {operation}"
                    )));
                }
                match (operation.as_str(), carry_in) {
                    ("ADC" | "SBC", Some(source)) if operand_type(source)? == IrType::I1 => {}
                    ("CMP", None) => {}
                    ("ADC" | "SBC", Some(source)) => {
                        return Err(RecompilerError::InvalidFormat(format!(
                            "carry_in %{} da ALU deve ser I1",
                            source
                        )));
                    }
                    _ => {
                        return Err(RecompilerError::InvalidFormat(format!(
                            "operação ALU {operation} possui configuração de carry_in inválida"
                        )));
                    }
                }
            }
            IrOp::BranchIndirect { target } | IrOp::CallIndirect { target } => {
                if !is_address_type(operand_type(target)?) {
                    return Err(RecompilerError::InvalidFormat(format!(
                        "destino indireto %{} não é um tipo de endereço",
                        target
                    )));
                }
            }
            _ => {}
        }
    }
    Ok(())
}

fn normalize_constant(ty: IrType, value: i64) -> i64 {
    match ty {
        IrType::I1 => value & 1,
        IrType::I8 => (value as i8) as i64,
        IrType::I16 => (value as i16) as i64,
        IrType::I32 => (value as i32) as i64,
        IrType::I64 | IrType::Ptr => value,
    }
}

fn unsigned_constant(ty: IrType, value: i64) -> u64 {
    match ty {
        IrType::I1 => value as u64 & 0x1,
        IrType::I8 => value as u64 & 0xFF,
        IrType::I16 => value as u64 & 0xFFFF,
        IrType::I32 => value as u64 & 0xFFFF_FFFF,
        IrType::I64 | IrType::Ptr => value as u64,
    }
}

fn shift_mask(ty: IrType) -> u32 {
    match ty {
        IrType::I1 | IrType::I8 => 7,
        IrType::I16 => 15,
        IrType::I32 => 31,
        IrType::I64 | IrType::Ptr => 63,
    }
}

fn fold_value(
    op: &IrOp,
    constants: &BTreeMap<u32, i64>,
    types: &HashMap<u32, IrType>,
) -> Option<i64> {
    let get = |id: &u32| constants.get(id).copied();
    match op {
        IrOp::Const { value } => Some(*value),
        IrOp::Add { lhs, rhs } => get(lhs)?
            .checked_add(get(rhs)?)
            .or_else(|| Some(get(lhs)?.wrapping_add(get(rhs)?))),
        IrOp::Sub { lhs, rhs } => Some(get(lhs)?.wrapping_sub(get(rhs)?)),
        IrOp::And { lhs, rhs } => Some(get(lhs)? & get(rhs)?),
        IrOp::Or { lhs, rhs } => Some(get(lhs)? | get(rhs)?),
        IrOp::Xor { lhs, rhs } => Some(get(lhs)? ^ get(rhs)?),
        IrOp::Mul { lhs, rhs } => Some(get(lhs)?.wrapping_mul(get(rhs)?)),
        IrOp::Div { lhs, rhs } => {
            let left = get(lhs)?;
            let right = get(rhs)?;
            if right == 0 {
                None
            } else if left == i64::MIN && right == -1 {
                Some(i64::MIN)
            } else {
                Some(left / right)
            }
        }
        IrOp::Shl { value, amount } => {
            let ty = types.get(value).copied().unwrap_or(IrType::I64);
            Some(get(value)?.wrapping_shl((get(amount)? as u32) & shift_mask(ty)))
        }
        IrOp::Shr { value, amount } => {
            let ty = types.get(value).copied().unwrap_or(IrType::I64);
            let shift = (get(amount)? as u32) & shift_mask(ty);
            let source = get(value)?;
            Some(match ty {
                IrType::I1 => ((source as u8) >> shift) as i64,
                IrType::I8 => ((source as u8) >> shift) as i64,
                IrType::I16 => ((source as u16) >> shift) as i64,
                IrType::I32 => ((source as u32) >> shift) as i64,
                IrType::I64 | IrType::Ptr => ((source as u64) >> shift) as i64,
            })
        }
        IrOp::Sar { value, amount } => {
            let ty = types.get(value).copied().unwrap_or(IrType::I64);
            let shift = (get(amount)? as u32) & shift_mask(ty);
            let source = get(value)?;
            Some(match ty {
                IrType::I1 | IrType::I8 => ((source as i8) >> shift) as i64,
                IrType::I16 => ((source as i16) >> shift) as i64,
                IrType::I32 => ((source as i32) >> shift) as i64,
                IrType::I64 | IrType::Ptr => source >> shift,
            })
        }
        IrOp::Unary { operation, value } => {
            let source = get(value)?;
            match operation.as_str() {
                "not" => Some(!source),
                "neg" => Some(source.wrapping_neg()),
                "zext8" => Some((source as u8 & 1) as i64),
                "zext16" => Some(match types.get(&value).copied().unwrap_or(IrType::I8) {
                    IrType::I1 => (source as u8 & 1) as i64,
                    _ => (source as u8) as i64,
                }),
                "zext32" => Some(match types.get(value).copied().unwrap_or(IrType::I1) {
                    IrType::I1 => (source as u32 & 1) as i64,
                    IrType::I32 => (source as u32) as i64,
                    _ => return None,
                }),
                "sext32" => Some((source as i32) as i64),
                "trunc32" => Some((source as u32 as i32) as i64),
                "sext8" => Some((source as i8) as i64),
                "sext16" => Some((source as i16) as i64),
                _ => None,
            }
        }
        IrOp::CompareCondition {
            condition,
            lhs,
            rhs,
        } => {
            let left = get(lhs)?;
            let right = get(rhs)?;
            let ty = types.get(lhs).copied().unwrap_or(IrType::I64);
            let unsigned_left = unsigned_constant(ty, left);
            let unsigned_right = unsigned_constant(ty, right);
            Some(match condition.as_str() {
                "eq" => (left == right) as i64,
                "ne" => (left != right) as i64,
                "signed_lt" => (left < right) as i64,
                "signed_gt" => (left > right) as i64,
                "signed_le" => (left <= right) as i64,
                "signed_ge" => (left >= right) as i64,
                "unsigned_lt" => (unsigned_left < unsigned_right) as i64,
                "unsigned_gt" => (unsigned_left > unsigned_right) as i64,
                "unsigned_le" => (unsigned_left <= unsigned_right) as i64,
                "unsigned_ge" => (unsigned_left >= unsigned_right) as i64,
                _ => return None,
            })
        }
        _ => None,
    }
}

fn eliminate_dead_values(function: &mut IrFunction, stats: &mut OptimizationStats) {
    let by_id: HashMap<u32, &crate::model::IrValue> = function
        .values
        .iter()
        .map(|value| (value.id, value))
        .collect();
    let mut live = HashSet::new();
    let mut pending: Vec<u32> = function
        .values
        .iter()
        .filter(|value| {
            matches!(
                value.op,
                IrOp::WriteRegister { .. }
                    | IrOp::WriteFlag { .. }
                    | IrOp::SetNzFlags { .. }
                    | IrOp::Alu { .. }
                    | IrOp::Load { .. }
                    | IrOp::Store { .. }
                    | IrOp::Branch { .. }
                    | IrOp::BranchIf { .. }
                    | IrOp::BranchIndirect { .. }
                    | IrOp::CallIndirect { .. }
                    | IrOp::Call { .. }
                    | IrOp::Return
                    | IrOp::Unsupported { .. }
            )
        })
        .map(|value| value.id)
        .collect();

    while let Some(id) = pending.pop() {
        if !live.insert(id) {
            continue;
        }
        if let Some(value) = by_id.get(&id) {
            pending.extend(referenced_values(&value.op));
        }
    }

    drop(by_id);
    let before = function.values.len();
    let no_ops = function
        .values
        .iter()
        .filter(|value| matches!(value.op, IrOp::Nop))
        .count();
    function
        .values
        .retain(|value| live.contains(&value.id) && !matches!(value.op, IrOp::Nop));
    stats.no_ops_removed += no_ops;
    stats.dead_values_removed += before.saturating_sub(function.values.len() + no_ops);
}

pub fn optimize_ir(function: &mut IrFunction) -> Result<OptimizationStats, RecompilerError> {
    validate_ir(function)?;
    let mut stats = OptimizationStats::default();
    let mut constants: BTreeMap<u32, i64> = BTreeMap::new();
    let value_types: HashMap<u32, IrType> = function
        .values
        .iter()
        .map(|value| (value.id, value.ty))
        .collect();

    for value in &mut function.values {
        let old = value.op.clone();
        if let Some(constant) = fold_value(&old, &constants, &value_types) {
            let normalized = normalize_constant(value.ty, constant);
            if !matches!(old, IrOp::Const { .. }) {
                value.op = IrOp::Const { value: normalized };
                stats.constants_folded += 1;
            }
            constants.insert(value.id, normalized);
        }
    }

    for value in &mut function.values {
        let branch = match &value.op {
            IrOp::BranchIf {
                condition,
                target,
                fallthrough,
            } => Some((*condition, *target, *fallthrough)),
            _ => None,
        };
        if let Some((condition, target, fallthrough)) = branch {
            if let Some(condition_value) = constants.get(&condition) {
                value.op = IrOp::Branch {
                    target: if *condition_value != 0 {
                        target
                    } else {
                        fallthrough
                    },
                };
                stats.branches_simplified += 1;
            }
        }
    }

    eliminate_dead_values(function, &mut stats);
    validate_ir(function)?;
    Ok(stats)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_and_folds_mips_32_to_64_bit_extensions() {
        let mut function = IrFunction {
            name: "mips_multiply_extensions".into(),
            entry: 0x8001_0000,
            fallthrough_pc: 0x8001_0004,
            values: vec![
                crate::model::IrValue {
                    id: 1,
                    ty: IrType::I32,
                    op: IrOp::Const { value: -1 },
                },
                crate::model::IrValue {
                    id: 2,
                    ty: IrType::I64,
                    op: IrOp::Unary {
                        operation: "sext32".into(),
                        value: 1,
                    },
                },
                crate::model::IrValue {
                    id: 3,
                    ty: IrType::I64,
                    op: IrOp::Unary {
                        operation: "zext32".into(),
                        value: 1,
                    },
                },
                crate::model::IrValue {
                    id: 4,
                    ty: IrType::I64,
                    op: IrOp::Mul { lhs: 2, rhs: 3 },
                },
                crate::model::IrValue {
                    id: 5,
                    ty: IrType::I1,
                    op: IrOp::WriteRegister {
                        register: "LO".into(),
                        value: 4,
                    },
                },
            ],
            block_ids: vec![0],
            warnings: vec![],
        };
        validate_ir(&function).expect("extensões MIPS válidas");
        let stats = optimize_ir(&mut function).expect("otimização de extensões MIPS");
        assert!(stats.constants_folded >= 3);
        // Os valores intermediários %2 e %3 são removidos pelo DCE após a
        // multiplicação ser dobrada. O produto final preserva ambas as
        // semânticas: sext32(-1) * zext32(0xFFFF_FFFF).
        assert!(function.values.iter().any(|value| {
            value.id == 4
                && matches!(
                    &value.op,
                    IrOp::Const {
                        value: -4_294_967_295
                    }
                )
        }));
    }
    use crate::model::{IrFunction, IrType, IrValue};

    fn function(name: &str, values: Vec<IrValue>) -> IrFunction {
        IrFunction {
            name: name.into(),
            entry: 0x1000,
            fallthrough_pc: 0x1004,
            values,
            block_ids: vec![0],
            warnings: vec![],
        }
    }

    #[test]
    fn folds_constants_and_resolves_constant_branch() {
        let mut f = function(
            "test",
            vec![
                IrValue {
                    id: 1,
                    ty: IrType::I32,
                    op: IrOp::Const { value: 2 },
                },
                IrValue {
                    id: 2,
                    ty: IrType::I32,
                    op: IrOp::Const { value: 3 },
                },
                IrValue {
                    id: 3,
                    ty: IrType::I32,
                    op: IrOp::Add { lhs: 1, rhs: 2 },
                },
                IrValue {
                    id: 4,
                    ty: IrType::I1,
                    op: IrOp::Const { value: 1 },
                },
                IrValue {
                    id: 5,
                    ty: IrType::I1,
                    op: IrOp::BranchIf {
                        condition: 4,
                        target: 0x2000,
                        fallthrough: 0x1002,
                    },
                },
                IrValue {
                    id: 6,
                    ty: IrType::I1,
                    op: IrOp::WriteRegister {
                        register: "r8".into(),
                        value: 3,
                    },
                },
            ],
        );
        let stats = optimize_ir(&mut f).unwrap();
        assert_eq!(stats.constants_folded, 1);
        assert_eq!(stats.branches_simplified, 1);
        assert!(
            f.values
                .iter()
                .any(|value| value.id == 3 && value.op == (IrOp::Const { value: 5 }))
        );
        assert!(
            f.values
                .iter()
                .any(|value| value.id == 5 && value.op == (IrOp::Branch { target: 0x2000 }))
        );
    }

    #[test]
    fn folds_unsigned_i32_comparison_using_guest_width() {
        let mut f = function(
            "unsigned_i32",
            vec![
                IrValue {
                    id: 1,
                    ty: IrType::I32,
                    op: IrOp::Const { value: -1 },
                },
                IrValue {
                    id: 2,
                    ty: IrType::I32,
                    op: IrOp::Const { value: 1 },
                },
                IrValue {
                    id: 3,
                    ty: IrType::I1,
                    op: IrOp::CompareCondition {
                        condition: "unsigned_gt".into(),
                        lhs: 1,
                        rhs: 2,
                    },
                },
                IrValue {
                    id: 4,
                    ty: IrType::I1,
                    op: IrOp::WriteFlag {
                        flag: "C".into(),
                        value: 3,
                    },
                },
            ],
        );
        optimize_ir(&mut f).unwrap();
        assert!(
            f.values
                .iter()
                .any(|value| value.id == 3 && value.op == (IrOp::Const { value: 1 }))
        );
    }

    #[test]
    fn removes_dead_values_and_nops_but_keeps_effects() {
        let mut f = function(
            "dce",
            vec![
                IrValue {
                    id: 1,
                    ty: IrType::I32,
                    op: IrOp::Const { value: 99 },
                },
                IrValue {
                    id: 2,
                    ty: IrType::I1,
                    op: IrOp::Nop,
                },
                IrValue {
                    id: 3,
                    ty: IrType::I32,
                    op: IrOp::Const { value: 7 },
                },
                IrValue {
                    id: 4,
                    ty: IrType::I1,
                    op: IrOp::WriteRegister {
                        register: "r8".into(),
                        value: 3,
                    },
                },
            ],
        );
        let stats = optimize_ir(&mut f).unwrap();
        assert_eq!(stats.no_ops_removed, 1);
        assert_eq!(stats.dead_values_removed, 1);
        assert_eq!(
            f.values.iter().map(|value| value.id).collect::<Vec<_>>(),
            vec![3, 4]
        );
    }

    #[test]
    fn rejects_use_before_definition() {
        let f = function(
            "bad",
            vec![IrValue {
                id: 1,
                ty: IrType::I32,
                op: IrOp::Add { lhs: 2, rhs: 2 },
            }],
        );
        assert!(validate_ir(&f).is_err());
    }

    #[test]
    fn rejects_non_boolean_branch_condition() {
        let f = function(
            "invalid_condition",
            vec![
                IrValue {
                    id: 1,
                    ty: IrType::I32,
                    op: IrOp::Const { value: 1 },
                },
                IrValue {
                    id: 2,
                    ty: IrType::I1,
                    op: IrOp::BranchIf {
                        condition: 1,
                        target: 8,
                        fallthrough: 4,
                    },
                },
            ],
        );
        assert!(validate_ir(&f).unwrap_err().to_string().contains("tipo I1"));
    }

    #[test]
    fn rejects_flag_write_from_non_boolean_value() {
        let f = function(
            "bad_flag",
            vec![
                IrValue {
                    id: 1,
                    ty: IrType::I8,
                    op: IrOp::Const { value: 1 },
                },
                IrValue {
                    id: 2,
                    ty: IrType::I1,
                    op: IrOp::WriteFlag {
                        flag: "C".into(),
                        value: 1,
                    },
                },
            ],
        );
        assert!(
            validate_ir(&f)
                .unwrap_err()
                .to_string()
                .contains("deve ser I1")
        );
    }

    #[test]
    fn rejects_set_nz_when_source_is_narrower_than_declared_width() {
        let f = function(
            "bad_nz",
            vec![
                IrValue {
                    id: 1,
                    ty: IrType::I8,
                    op: IrOp::Const { value: 1 },
                },
                IrValue {
                    id: 2,
                    ty: IrType::I1,
                    op: IrOp::SetNzFlags { value: 1, bits: 16 },
                },
            ],
        );
        assert!(
            validate_ir(&f)
                .unwrap_err()
                .to_string()
                .contains("atualização N/Z")
        );
    }

    #[test]
    fn rejects_load_wider_than_its_ir_result_type() {
        let f = function(
            "invalid_load",
            vec![
                IrValue {
                    id: 1,
                    ty: IrType::I32,
                    op: IrOp::Const { value: 0 },
                },
                IrValue {
                    id: 2,
                    ty: IrType::I8,
                    op: IrOp::Load {
                        address: 1,
                        bits: 16,
                    },
                },
            ],
        );
        assert!(
            validate_ir(&f)
                .unwrap_err()
                .to_string()
                .contains("incompatível")
        );
    }

    #[test]
    fn rejects_mixed_width_arithmetic() {
        let f = function(
            "mixed_width",
            vec![
                IrValue {
                    id: 1,
                    ty: IrType::I8,
                    op: IrOp::Const { value: 1 },
                },
                IrValue {
                    id: 2,
                    ty: IrType::I16,
                    op: IrOp::Const { value: 2 },
                },
                IrValue {
                    id: 3,
                    ty: IrType::I16,
                    op: IrOp::Add { lhs: 1, rhs: 2 },
                },
            ],
        );
        assert!(
            validate_ir(&f)
                .unwrap_err()
                .to_string()
                .contains("mesmo tipo")
        );
    }
    #[test]
    fn shift_amount_is_a_validated_ssa_dependency() {
        let missing_amount = function(
            "missing_shift_amount",
            vec![
                IrValue {
                    id: 1,
                    ty: IrType::I32,
                    op: IrOp::Const { value: 1 },
                },
                IrValue {
                    id: 2,
                    ty: IrType::I32,
                    op: IrOp::Shl {
                        value: 1,
                        amount: 3,
                    },
                },
            ],
        );
        assert!(
            validate_ir(&missing_amount)
                .unwrap_err()
                .to_string()
                .contains("usado antes")
        );

        let invalid_amount_type = function(
            "invalid_shift_amount",
            vec![
                IrValue {
                    id: 1,
                    ty: IrType::I32,
                    op: IrOp::Const { value: 1 },
                },
                IrValue {
                    id: 2,
                    ty: IrType::I1,
                    op: IrOp::Const { value: 1 },
                },
                IrValue {
                    id: 3,
                    ty: IrType::I32,
                    op: IrOp::Shl {
                        value: 1,
                        amount: 2,
                    },
                },
            ],
        );
        assert!(
            validate_ir(&invalid_amount_type)
                .unwrap_err()
                .to_string()
                .contains("quantidade inteira")
        );
    }

    #[test]
    fn keeps_alu_and_memory_reads_as_observable_operations() {
        let mut f = function(
            "observable_ops",
            vec![
                IrValue {
                    id: 1,
                    ty: IrType::I8,
                    op: IrOp::Const { value: 4 },
                },
                IrValue {
                    id: 2,
                    ty: IrType::I8,
                    op: IrOp::Const { value: 5 },
                },
                IrValue {
                    id: 3,
                    ty: IrType::I1,
                    op: IrOp::Const { value: 1 },
                },
                IrValue {
                    id: 4,
                    ty: IrType::I8,
                    op: IrOp::Alu {
                        operation: "ADC".into(),
                        lhs: 1,
                        rhs: 2,
                        width: 8,
                        carry_in: Some(3),
                        decimal: false,
                    },
                },
                IrValue {
                    id: 5,
                    ty: IrType::I32,
                    op: IrOp::Const { value: 0x2000 },
                },
                IrValue {
                    id: 6,
                    ty: IrType::I8,
                    op: IrOp::Load {
                        address: 5,
                        bits: 8,
                    },
                },
            ],
        );
        optimize_ir(&mut f).unwrap();
        assert!(
            f.values.iter().any(|value| value.id == 4),
            "ALU atualiza flags mesmo sem uso do resultado"
        );
        assert!(
            f.values.iter().any(|value| value.id == 6),
            "leitura mapeada pode ter efeitos colaterais"
        );
        assert!(
            f.values.iter().any(|value| value.id == 5),
            "endereço da leitura permanece vivo"
        );
    }
}
