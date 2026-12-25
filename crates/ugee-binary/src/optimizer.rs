use crate::ir::{IrFunction, IrOp};

/// Otimização conservadora inicial: remove operações após um retorno incondicional.
pub fn remove_unreachable_after_return(function: &mut IrFunction) {
    if let Some(pos) = function.ops.iter().position(|op| matches!(op, IrOp::Return)) {
        function.ops.truncate(pos + 1);
    }
}
