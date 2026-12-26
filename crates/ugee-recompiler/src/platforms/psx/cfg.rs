use crate::{
    cfg_core::{ControlFlowRules, build_control_flow_with_rules},
    model::{BasicBlock, DecodedInstruction},
};

struct PsxRules;

/// Próximo endereço MIPS: avanço linear pelo tamanho da instrução.
pub(crate) fn next_address(instruction: &DecodedInstruction) -> u64 {
    instruction
        .address
        .wrapping_add(u64::from(instruction.length))
}

impl ControlFlowRules for PsxRules {
    fn next_address(&self, instruction: &DecodedInstruction) -> u64 {
        next_address(instruction)
    }

    fn after_control(&self, instruction: &DecodedInstruction) -> u64 {
        if instruction.delay_slot {
            instruction.address.wrapping_add(8)
        } else {
            self.next_address(instruction)
        }
    }

    fn is_reference_boundary(&self, instruction: &DecodedInstruction) -> bool {
        !instruction.supported_for_lifting
            || matches!(
                instruction.mnemonic.as_str(),
                "LW" | "LBU" | "LHU" | "SB" | "SH" | "SW"
            )
    }
}

pub fn build_control_flow(instructions: &[DecodedInstruction]) -> Vec<BasicBlock> {
    build_control_flow_with_rules(instructions, &PsxRules)
}
