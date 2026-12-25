use crate::{
    cfg_core::{build_control_flow_with_rules, ControlFlowRules},
    model::{BasicBlock, DecodedInstruction},
};

struct Atari2600Rules;

pub(crate) fn next_address(instruction: &DecodedInstruction) -> u64 {
    (instruction.address as u16).wrapping_add(instruction.length as u16) as u64
}

impl ControlFlowRules for Atari2600Rules {
    fn next_address(&self, instruction: &DecodedInstruction) -> u64 {
        next_address(instruction)
    }

    fn after_control(&self, instruction: &DecodedInstruction) -> u64 {
        next_address(instruction)
    }

    fn is_reference_boundary(&self, instruction: &DecodedInstruction) -> bool {
        // A disponibilidade de lifting não define limites do CFG. Até existir
        // lifting 6507, instruções oficiais consecutivas permanecem agrupadas
        // para execução pelo caminho de referência. Somente um opcode inválido
        // exige um bloco isolado, pois sua semântica/comprimento não é conhecido.
        instruction.mnemonic == "ILL"
    }

    fn direct_control_target(&self, instruction: &DecodedInstruction) -> Option<u64> {
        // Em JMP ($xxxx), operand é o endereço do ponteiro, não o PC de destino.
        if instruction.mnemonic == "JMP"
            && instruction.addressing_mode == crate::model::AddressingMode::AbsoluteIndirect
        {
            None
        } else {
            instruction.operand.map(|value| value as u64)
        }
    }
}

pub fn build_control_flow(instructions: &[DecodedInstruction]) -> Vec<BasicBlock> {
    build_control_flow_with_rules(instructions, &Atari2600Rules)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platforms::atari2600::decoder::decode_6507;

    #[test]
    fn indirect_jump_pointer_slot_is_not_a_static_cfg_edge() {
        let instructions = decode_6507(&[0x6C, 0x00, 0xF1, 0xEA], 0xF000, 2)
            .expect("decodificação do JMP indireto");
        let blocks = build_control_flow(&instructions);
        assert_eq!(blocks.len(), 2);
        assert!(blocks[0].successors.is_empty());
        assert_eq!(blocks[1].start_address, 0xF003);
    }

    #[test]
    fn groups_linear_reference_instructions_into_one_basic_block() {
        // LDA #$00; STA $80; NOP — sem desvios ou terminadores.
        let instructions = decode_6507(&[0xA9, 0x00, 0x85, 0x80, 0xEA], 0xF000, 3)
            .expect("decodificação linear 6507");
        let blocks = build_control_flow(&instructions);

        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0].instruction_addresses.len(), 3);
        assert_eq!(blocks[0].start_address, 0xF000);
        assert_eq!(blocks[0].end_address, 0xF004);
    }
}
