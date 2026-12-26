use crate::{
    cfg_core::{ControlFlowRules, build_control_flow_with_rules},
    model::{BasicBlock, DecodedInstruction},
};

struct SnesRules;

/// Próximo endereço do 65816: o PC avança dentro do banco atual e
/// transborda apenas os 16 bits inferiores.
pub(crate) fn next_address(instruction: &DecodedInstruction) -> u64 {
    let bank = instruction.address & 0xFF_0000;
    let low = (instruction.address as u16).wrapping_add(instruction.length as u16);
    bank | u64::from(low)
}

impl ControlFlowRules for SnesRules {
    fn next_address(&self, instruction: &DecodedInstruction) -> u64 {
        next_address(instruction)
    }

    fn after_control(&self, instruction: &DecodedInstruction) -> u64 {
        self.next_address(instruction)
    }

    fn is_reference_boundary(&self, instruction: &DecodedInstruction) -> bool {
        !instruction.supported_for_lifting
            || matches!(
                instruction.mnemonic.as_str(),
                "ADC" | "SBC" | "LDA" | "LDX" | "LDY" | "STA" | "STX" | "STY" | "STZ"
            )
    }
}

pub fn build_control_flow(instructions: &[DecodedInstruction]) -> Vec<BasicBlock> {
    build_control_flow_with_rules(instructions, &SnesRules)
}
