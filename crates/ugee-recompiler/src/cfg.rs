use crate::model::{BasicBlock, ConsoleTarget, DecodedInstruction};

/// Compatibilidade para os chamadores históricos. O alvo é inferido pelas
/// marcações explícitas de delay slot; novos caminhos devem informar o alvo.
pub fn build_control_flow(instructions: &[DecodedInstruction]) -> Vec<BasicBlock> {
    let target = if instructions
        .iter()
        .any(|instruction| instruction.delay_slot || instruction.address > 0xFF_FFFF)
    {
        ConsoleTarget::Psx
    } else {
        ConsoleTarget::Snes
    };
    build_control_flow_for_target(instructions, target)
}

pub fn build_control_flow_for_target(
    instructions: &[DecodedInstruction],
    target: ConsoleTarget,
) -> Vec<BasicBlock> {
    match target {
        ConsoleTarget::Snes => crate::platforms::snes::cfg::build_control_flow(instructions),
        ConsoleTarget::Psx => crate::platforms::psx::cfg::build_control_flow(instructions),
        ConsoleTarget::Atari2600 => {
            crate::platforms::atari2600::cfg::build_control_flow(instructions)
        }
    }
}

/// Resumo quantitativo do grafo de fluxo de controle produzido para uma imagem.
pub fn summarize_control_flow(
    instructions: &[DecodedInstruction],
    blocks: &[BasicBlock],
) -> crate::model::ControlFlowSummary {
    crate::model::ControlFlowSummary {
        block_count: blocks.len(),
        edge_count: blocks
            .iter()
            .map(|block| block.successors.len())
            .sum::<usize>(),
        conditional_branch_count: instructions
            .iter()
            .filter(|instruction| instruction.is_conditional_branch)
            .count(),
        direct_call_count: instructions
            .iter()
            .filter(|instruction| instruction.is_call && instruction.operand.is_some())
            .count(),
        indirect_transfer_count: instructions
            .iter()
            .filter(|instruction| {
                instruction.is_branch
                    && (instruction.operand.is_none()
                        || instruction.addressing_mode
                            == crate::model::AddressingMode::AbsoluteIndirect)
            })
            .count(),
        return_count: instructions
            .iter()
            .filter(|instruction| instruction.is_return)
            .count(),
        blocks_without_predecessors: blocks
            .iter()
            .filter(|block| block.predecessors.is_empty())
            .count(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platforms::psx::decode_mips_r3000a;

    #[test]
    fn creates_branch_and_fallthrough_edges_with_delay_slot() {
        // beq zero,zero,+1; addiu; nop; jr ra; nop
        let bytes = [
            0x01, 0x00, 0x00, 0x10, 0x01, 0x00, 0x08, 0x24, 0, 0, 0, 0, 0x08, 0, 0xE0, 0x03, 0, 0,
            0, 0,
        ];
        let decoded = decode_mips_r3000a(&bytes, 0x80010000, 8).unwrap();
        let blocks = build_control_flow_for_target(&decoded, ConsoleTarget::Psx);
        assert!(blocks.len() >= 2);
        assert!(blocks[0].instruction_addresses.contains(&0x80010004));
        assert!(blocks[0].successors.contains(&0x80010008));
    }

    #[test]
    fn conditional_snes_branch_uses_address_not_sorted_block_position() {
        let decoded = crate::platforms::snes::decode_65816(
            &[0xD0, 0x02, 0xEA, 0xEA, 0xEA],
            0x008000,
            crate::platforms::snes::Decode65816Config::default(),
            4,
        )
        .unwrap();
        let blocks = build_control_flow_for_target(&decoded, ConsoleTarget::Snes);
        assert!(blocks[0].successors.contains(&0x008004));
        assert!(blocks[0].successors.contains(&0x008002));
    }

    #[test]
    fn keeps_unsupported_mips_delay_slot_attached_to_its_branch() {
        // beq zero,zero,+2; lw v0,0(a0); nop; nop
        let bytes = [
            0x02, 0x00, 0x00, 0x10, 0x00, 0x00, 0x82, 0x8C, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00,
        ];
        let decoded = decode_mips_r3000a(&bytes, 0x80010000, 4).unwrap();
        let blocks = build_control_flow_for_target(&decoded, ConsoleTarget::Psx);
        assert!(blocks[0].instruction_addresses.contains(&0x80010000));
        assert!(blocks[0].instruction_addresses.contains(&0x80010004));
        assert!(
            !blocks
                .iter()
                .skip(1)
                .any(|block| block.start_address == 0x80010004)
        );
        assert!(blocks.iter().any(|block| block.start_address == 0x80010008));
    }

    #[test]
    fn snes_program_counter_wraps_inside_the_same_bank() {
        let instruction = DecodedInstruction {
            address: 0x12_FFFF,
            bytes: vec![0xEA],
            mnemonic: "NOP".into(),
            addressing_mode: crate::model::AddressingMode::Implied,
            operand: None,
            length: 1,
            is_branch: false,
            is_conditional_branch: false,
            is_call: false,
            is_return: false,
            is_terminator: false,
            delay_slot: false,
            supported_for_lifting: true,
            notes: Vec::new(),
        };
        assert_eq!(
            crate::platforms::snes::cfg::next_address(&instruction),
            0x12_0000
        );
        assert_eq!(
            crate::platforms::psx::cfg::next_address(&instruction),
            0x13_0000
        );
    }
    #[test]
    fn counts_atari_absolute_indirect_jump_as_an_indirect_transfer() {
        let instructions =
            crate::platforms::atari2600::decode_6507(&[0x6C, 0xFC, 0xFF], 0xF000, 1).unwrap();
        let blocks = build_control_flow_for_target(&instructions, ConsoleTarget::Atari2600);
        let summary = summarize_control_flow(&instructions, &blocks);
        assert_eq!(summary.indirect_transfer_count, 1);
    }

    #[test]
    fn summarizes_blocks_edges_calls_and_returns() {
        let decoded = crate::platforms::psx::decode_mips_r3000a(
            &[
                0x01, 0x00, 0x00, 0x0C, 0x00, 0x00, 0x00, 0x00, 0x08, 0x00, 0xE0, 0x03, 0x00, 0x00,
                0x00, 0x00,
            ],
            0x8001_0000,
            4,
        )
        .unwrap();
        let blocks = build_control_flow_for_target(&decoded, ConsoleTarget::Psx);
        let summary = summarize_control_flow(&decoded, &blocks);
        assert_eq!(summary.block_count, blocks.len());
        assert_eq!(
            summary.edge_count,
            blocks
                .iter()
                .map(|block| block.successors.len())
                .sum::<usize>()
        );
        assert_eq!(summary.direct_call_count, 1);
        assert_eq!(summary.return_count, 1);
    }
}
