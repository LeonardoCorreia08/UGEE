use crate::model::{BasicBlock, DecodedInstruction};
use std::collections::{BTreeSet, HashMap};

pub(crate) trait ControlFlowRules {
    fn next_address(&self, instruction: &DecodedInstruction) -> u64;
    fn after_control(&self, instruction: &DecodedInstruction) -> u64;
    fn is_reference_boundary(&self, instruction: &DecodedInstruction) -> bool;
    fn direct_control_target(&self, instruction: &DecodedInstruction) -> Option<u64> {
        instruction.operand.map(|value| value as u64)
    }
}

pub(crate) fn build_control_flow_with_rules<R: ControlFlowRules>(
    instructions: &[DecodedInstruction],
    rules: &R,
) -> Vec<BasicBlock> {
    if instructions.is_empty() {
        return Vec::new();
    }
    let mut sorted = instructions.to_vec();
    sorted.sort_by_key(|instruction| instruction.address);
    let index_by_address: HashMap<u64, usize> = sorted
        .iter()
        .enumerate()
        .map(|(index, instruction)| (instruction.address, index))
        .collect();

    let mut leaders = BTreeSet::new();
    leaders.insert(0usize);
    for (index, instruction) in sorted.iter().enumerate() {
        if instruction.is_branch {
            if let Some(destination) = rules.direct_control_target(instruction) {
                if let Some(target_index) = index_by_address.get(&destination) {
                    leaders.insert(*target_index);
                }
            }
            let after = index + if instruction.delay_slot { 2 } else { 1 };
            if after < sorted.len() {
                leaders.insert(after);
            }
        } else if instruction.is_terminator && index + 1 < sorted.len() {
            leaders.insert(index + 1);
        }
        // Cada instrução não suportada vira um ponto independente. Assim o
        // runtime pode encaminhá-la ao interpretador sem repetir efeitos das
        // instruções nativas que a precedem no mesmo bloco.
        let is_delay_slot = index > 0 && sorted[index - 1].delay_slot;
        let needs_reference_boundary = rules.is_reference_boundary(instruction);
        if needs_reference_boundary {
            // Uma instrução no delay slot nunca pode ser separada do desvio
            // que a precede: o interpretador precisa receber o bloco desde o
            // branch e executar os dois efeitos na ordem arquitetural.
            if !is_delay_slot {
                leaders.insert(index);
            }
            if index + 1 < sorted.len() {
                leaders.insert(index + 1);
            }
        }
    }

    let leader_indices: Vec<usize> = leaders.into_iter().collect();
    let mut blocks = Vec::new();
    for (block_id, start_index) in leader_indices.iter().enumerate() {
        let end_index = leader_indices
            .get(block_id + 1)
            .copied()
            .unwrap_or(sorted.len());
        if end_index <= *start_index {
            continue;
        }
        let block_instructions = &sorted[*start_index..end_index];
        blocks.push(BasicBlock {
            id: blocks.len() as u32,
            start_address: block_instructions[0].address,
            end_address: block_instructions.last().unwrap().address,
            instruction_addresses: block_instructions
                .iter()
                .map(|instruction| instruction.address)
                .collect(),
            successors: Vec::new(),
            predecessors: Vec::new(),
        });
    }

    let block_for_address: HashMap<u64, usize> = blocks
        .iter()
        .enumerate()
        .map(|(index, block)| (block.start_address, index))
        .collect();
    let block_starts: Vec<u64> = blocks.iter().map(|block| block.start_address).collect();
    let mut edges = Vec::new();

    for (block_index, block) in blocks.iter_mut().enumerate() {
        let control = block
            .instruction_addresses
            .iter()
            .rev()
            .filter_map(|address| index_by_address.get(address).map(|ix| &sorted[*ix]))
            .find(|instruction| instruction.is_branch || instruction.is_terminator);

        let mut successors = BTreeSet::new();
        if let Some(control) = control {
            if control.is_branch {
                if let Some(destination) = rules.direct_control_target(control) {
                    if let Some(destination_block) = block_for_address.get(&destination) {
                        successors.insert(*destination_block);
                    }
                }
                if control.is_conditional_branch || control.is_call {
                    let fallthrough = rules.after_control(control);
                    if let Some(fallthrough_block) = block_for_address.get(&fallthrough) {
                        successors.insert(*fallthrough_block);
                    }
                }
            } else if !control.is_return
                && !matches!(
                    control.mnemonic.as_str(),
                    "SYSCALL" | "BREAK" | "BRK" | "COP" | "STP" | "WAI"
                )
            {
                let fallthrough = rules.next_address(control);
                if let Some(fallthrough_block) = block_for_address.get(&fallthrough) {
                    successors.insert(*fallthrough_block);
                }
            }
        } else if let Some(last_address) = block.instruction_addresses.last() {
            if let Some(last_instruction) = index_by_address
                .get(last_address)
                .map(|index| &sorted[*index])
            {
                let fallthrough = rules.next_address(last_instruction);
                if let Some(fallthrough_block) = block_for_address.get(&fallthrough) {
                    successors.insert(*fallthrough_block);
                }
            }
        }

        block.successors = successors
            .into_iter()
            .map(|index| block_starts[index])
            .collect();
        for destination in &block.successors {
            if let Some(destination_index) = block_for_address.get(destination) {
                edges.push((block_index, *destination_index));
            }
        }
    }

    for (from, to) in edges {
        let predecessor = blocks[from].start_address;
        blocks[to].predecessors.push(predecessor);
    }
    for block in &mut blocks {
        block.predecessors.sort_unstable();
        block.predecessors.dedup();
    }
    blocks
}
