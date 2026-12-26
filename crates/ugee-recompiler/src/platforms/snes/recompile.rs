use crate::{error::RecompilerError, model::AnalysisReport};
use std::collections::{HashMap, VecDeque};

pub(crate) fn infer_block_modes(
    analysis: &AnalysisReport,
    initial_accumulator_8bit: bool,
    initial_index_8bit: bool,
    emulation_mode: bool,
) -> Result<HashMap<u32, (bool, bool)>, RecompilerError> {
    if emulation_mode && (!initial_accumulator_8bit || !initial_index_8bit) {
        return Err(RecompilerError::InvalidConfiguration("no modo de emulação 65816, os registradores A/X/Y precisam iniciar com largura de 8 bits".into()));
    }
    let block_by_start: HashMap<u64, u32> = analysis
        .basic_blocks
        .iter()
        .map(|block| (block.start_address, block.id))
        .collect();
    let block_by_address: HashMap<u64, u32> = analysis
        .basic_blocks
        .iter()
        .flat_map(|block| {
            block
                .instruction_addresses
                .iter()
                .map(move |address| (*address, block.id))
        })
        .collect();
    let instruction_by_address: HashMap<u64, &crate::model::DecodedInstruction> = analysis
        .instructions
        .iter()
        .map(|instruction| (instruction.address, instruction))
        .collect();
    let entry_block = block_by_address
        .get(&analysis.program_image.entry_point)
        .copied()
        .ok_or_else(|| {
            RecompilerError::Unsupported(
                "o ponto de entrada SNES não pertence a um bloco básico identificado".into(),
            )
        })?;
    let mut incoming: HashMap<u32, (bool, bool)> = HashMap::new();
    incoming.insert(entry_block, (initial_accumulator_8bit, initial_index_8bit));
    let mut queue = VecDeque::from([entry_block]);
    while let Some(block_id) = queue.pop_front() {
        let mut mode = *incoming
            .get(&block_id)
            .ok_or_else(|| RecompilerError::InvalidFormat("estado de modo SNES ausente".into()))?;
        let block = analysis
            .basic_blocks
            .iter()
            .find(|block| block.id == block_id)
            .ok_or_else(|| {
                RecompilerError::InvalidFormat(format!("bloco SNES {block_id} não encontrado"))
            })?;
        for address in &block.instruction_addresses {
            let Some(instruction) = instruction_by_address.get(address) else {
                continue;
            };
            match instruction.mnemonic.as_str() {
                "REP" if instruction.bytes.len() >= 2 => {
                    if !emulation_mode {
                        let mask = instruction.bytes[1];
                        if mask & 0x20 != 0 {
                            mode.0 = false;
                        }
                        if mask & 0x10 != 0 {
                            mode.1 = false;
                        }
                    }
                }
                "SEP" if instruction.bytes.len() >= 2 => {
                    let mask = instruction.bytes[1];
                    if mask & 0x20 != 0 {
                        mode.0 = true;
                    }
                    if mask & 0x10 != 0 {
                        mode.1 = true;
                    }
                }
                // XCE será representado como operação não suportada na IR; o
                // bloco isolado segue pelo runtime de referência sem presumir M/X.
                "XCE" => {}
                _ => {}
            }
        }
        for successor in &block.successors {
            let Some(next_id) = block_by_start.get(successor).copied() else {
                continue;
            };
            if let Some(previous) = incoming.get(&next_id) {
                if *previous != mode {
                    return Err(RecompilerError::Unsupported(format!(
                        "bloco SNES em 0x{successor:06X} recebe estados M/X divergentes dos predecessores; recompilação interrompida para evitar largura incorreta"
                    )));
                }
            } else {
                incoming.insert(next_id, mode);
                queue.push_back(next_id);
            }
        }
    }
    let unreachable: Vec<u32> = analysis
        .basic_blocks
        .iter()
        .filter(|block| !incoming.contains_key(&block.id))
        .map(|block| block.id)
        .collect();
    if !unreachable.is_empty() {
        return Err(RecompilerError::Unsupported(format!(
            "{} bloco(s) SNES não alcançáveis a partir do vetor de entrada; o estado M/X não pode ser comprovado para todos os blocos",
            unreachable.len()
        )));
    }
    Ok(incoming)
}
