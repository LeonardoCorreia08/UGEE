use crate::{
    cfg::summarize_control_flow,
    error::RecompilerError,
    model::{AnalysisReport, ConsoleTarget, SnesMapping},
    pipeline::AnalysisOptions,
    platforms::snes::{
        cfg::build_control_flow,
        decoder::{Decode65816Config, decode_65816},
        image::{inspect_snes_rom, snes_program_image},
        isa::descriptor as snes_isa_descriptor,
        lift::lift_65816_with_mode,
        memory::{snes_cpu_to_rom_offset, snes_memory_map},
    },
    sections::analyze_sections,
    symbols::discover_symbols_for_image,
};
use std::collections::{HashMap, VecDeque};

pub(crate) fn analyze_snes(
    source: &str,
    bytes: &[u8],
    options: &AnalysisOptions,
) -> Result<AnalysisReport, RecompilerError> {
    let mut header = inspect_snes_rom(bytes)?;
    let detected_header_mapping = header.mapping;
    let header_base = header
        .header_offset
        .saturating_sub(match detected_header_mapping {
            SnesMapping::LoRom => 0x7FC0,
            SnesMapping::HiRom => 0xFFC0,
            SnesMapping::ExHiRom => 0x40FFC0,
            SnesMapping::Unknown => 0,
        });
    if let Some(mapping) = options.snes_mapping_override {
        header.mapping = mapping;
    }
    let mut image = snes_program_image(bytes, &header);
    let rom_length = bytes.len().saturating_sub(header_base);
    if let Some(section) = image.sections.first_mut() {
        section.file_offset = header_base as u64;
        section.file_size = rom_length as u64;
        section.memory_size = rom_length as u64;
    }
    let map = snes_memory_map(header.mapping, rom_length as u64);
    let base_offset = header_base;
    let rom_offset = snes_cpu_to_rom_offset(header.mapping, header.entry_point, rom_length as u64)
        .ok_or_else(|| {
        RecompilerError::InvalidFormat(
            "vetor de reset SNES não pode ser mapeado para o offset da ROM".into(),
        )
    })? as usize;
    let file_offset = base_offset.saturating_add(rom_offset);
    if file_offset >= bytes.len() {
        return Err(RecompilerError::InvalidFormat(
            "offset de entrada SNES além do arquivo".into(),
        ));
    }
    let cfg = Decode65816Config {
        accumulator_8bit: options.snes_accumulator_8bit,
        index_8bit: options.snes_index_8bit,
        emulation_mode: options.snes_emulation_mode,
    };
    let (instructions, mut discovery_warnings) = decode_snes_reachable(
        bytes,
        base_offset,
        header.mapping,
        header.entry_point,
        cfg,
        options.max_code_bytes,
        options.max_instructions,
    )?;
    let blocks = build_control_flow(&instructions);
    let symbols = discover_symbols_for_image(&instructions, bytes, &image);
    let section_analysis = analyze_sections(&image, bytes.len() as u64);
    let control_flow = summarize_control_flow(&instructions, &blocks);
    let ir = lift_65816_with_mode(
        &instructions,
        blocks.iter().map(|b| b.id).collect(),
        options.snes_accumulator_8bit,
        options.snes_index_8bit,
        options.snes_emulation_mode,
    );
    let mut warnings = image.warnings.clone();
    warnings.append(&mut discovery_warnings);
    warnings.push(format!("Descoberta recursiva iniciada no vetor de reset 0x{:06X}; {} instruções alcançáveis foram decodificadas.",header.entry_point,instructions.len()));
    if instructions.is_empty() {
        warnings.push("Nenhuma instrução foi decodificada.".into());
    }
    Ok(AnalysisReport {
        target: ConsoleTarget::Snes,
        container: None,
        source: source.into(),
        binary_identification: None,
        detected_mapping: Some(header.mapping),
        program_image: image,
        section_analysis,
        control_flow,
        memory_map: map,
        isa: snes_isa_descriptor(),
        instructions,
        basic_blocks: blocks,
        symbols,
        ir_functions: vec![ir],
        warnings,
    })
}

fn snes_next_pc(pc: u32, length: u8) -> u32 {
    (pc & 0xFF_0000) | ((pc as u16).wrapping_add(length as u16) as u32)
}

/// Decodifica somente o fluxo alcançável a partir do vetor de reset. Cada
/// endereço é associado a um único estado M/X; divergências são recusadas.
fn decode_snes_reachable(
    bytes: &[u8],
    copier_header: usize,
    mapping: SnesMapping,
    entry: u32,
    initial: Decode65816Config,
    max_code_bytes: usize,
    max_instructions: usize,
) -> Result<(Vec<crate::model::DecodedInstruction>, Vec<String>), RecompilerError> {
    use crate::model::DecodedInstruction;
    use std::collections::BTreeMap;

    if max_code_bytes == 0 || max_instructions == 0 {
        return Err(RecompilerError::InvalidConfiguration(
            "limites de descoberta SNES precisam ser maiores que zero".into(),
        ));
    }
    let rom_len = bytes.len().checked_sub(copier_header).ok_or_else(|| {
        RecompilerError::InvalidFormat("offset de cabeçalho copier além do arquivo".into())
    })? as u64;
    let mut queue = VecDeque::from([(
        entry & 0xFF_FFFF,
        initial.accumulator_8bit || initial.emulation_mode,
        initial.index_8bit || initial.emulation_mode,
    )]);
    let mut decoded: BTreeMap<u32, DecodedInstruction> = BTreeMap::new();
    let mut modes: HashMap<u32, (bool, bool)> = HashMap::new();
    let mut warnings = Vec::new();
    let mut consumed = 0usize;

    'discovery: while let Some((start, acc8, idx8)) = queue.pop_front() {
        if let Some(previous) = modes.get(&start) {
            if *previous != (acc8, idx8) {
                return Err(RecompilerError::Unsupported(format!(
                    "endereço SNES 0x{start:06X} alcançado com estados M/X divergentes"
                )));
            }
            continue;
        }
        modes.insert(start, (acc8, idx8));
        let mut pc = start;
        let mut mode = (acc8, idx8);

        loop {
            if let Some(existing) = decoded.get(&pc) {
                let existing_mode = modes.get(&pc).copied();
                if existing_mode.is_some_and(|old| old != mode) {
                    return Err(RecompilerError::Unsupported(format!(
                        "instrução em 0x{pc:06X} recebeu larguras M/X incompatíveis"
                    )));
                }
                let _ = existing;
                break;
            }
            if decoded.len() >= max_instructions {
                warnings.push(format!(
                    "Descoberta SNES interrompida pelo limite max_instructions={max_instructions}; análise parcial dos caminhos ainda não visitados."
                ));
                break 'discovery;
            }
            if consumed >= max_code_bytes {
                warnings.push(format!(
                    "Descoberta SNES interrompida pelo limite max_code_bytes={max_code_bytes}; análise parcial dos caminhos ainda não visitados."
                ));
                break 'discovery;
            }

            // O PC incrementa dentro do banco PBR; o mapeador converte cada
            // byte individualmente, inclusive instruções que cruzam $FFFF.
            let mut instruction_bytes = Vec::with_capacity(4);
            for index in 0..4u16 {
                let byte_pc = (pc & 0xFF_0000) | ((pc as u16).wrapping_add(index) as u32);
                let Some(rom_offset) = snes_cpu_to_rom_offset(mapping, byte_pc, rom_len) else {
                    break;
                };
                let file_offset =
                    copier_header
                        .checked_add(rom_offset as usize)
                        .ok_or_else(|| {
                            RecompilerError::InvalidFormat("overflow no offset físico SNES".into())
                        })?;
                let Some(byte) = bytes.get(file_offset) else {
                    break;
                };
                instruction_bytes.push(*byte);
            }
            let config = Decode65816Config {
                accumulator_8bit: mode.0,
                index_8bit: mode.1,
                emulation_mode: initial.emulation_mode,
            };
            let one = decode_65816(&instruction_bytes, pc as u64, config, 1)?;
            let instruction =
                one.into_iter()
                    .next()
                    .ok_or_else(|| RecompilerError::InvalidInstruction {
                        address: pc as u64,
                        reason: "decodificador não produziu uma instrução".into(),
                    })?;
            if let Some(previous_mode) = modes.insert(pc, mode) {
                if previous_mode != mode {
                    return Err(RecompilerError::Unsupported(format!(
                        "endereço SNES 0x{pc:06X} foi decodificado com estados M/X divergentes"
                    )));
                }
            }
            consumed = consumed
                .checked_add(instruction.length as usize)
                .ok_or_else(|| {
                    RecompilerError::InvalidConfiguration(
                        "overflow no orçamento de código SNES".into(),
                    )
                })?;
            let next = snes_next_pc(pc, instruction.length);
            let mnemonic = instruction.mnemonic.as_str();

            if matches!(mnemonic, "REP" | "SEP") && instruction.bytes.len() >= 2 {
                let mask = instruction.bytes[1];
                let effective_mask = if initial.emulation_mode && mnemonic == "REP" {
                    mask & !0x30
                } else {
                    mask
                };
                if effective_mask & 0x20 != 0 {
                    mode.0 = mnemonic == "SEP";
                }
                if effective_mask & 0x10 != 0 {
                    mode.1 = mnemonic == "SEP";
                }
            }
            decoded.insert(pc, instruction.clone());

            if mnemonic == "XCE" {
                warnings.push(format!("Fluxo interrompido em 0x{pc:06X}: XCE torna o estado E/M/X dependente da execução."));
                break;
            }
            if instruction.is_return || matches!(mnemonic, "STP" | "WAI" | "BRK" | "COP") {
                break;
            }
            if instruction.is_branch {
                let target = instruction.operand.map(|value| value as u32 & 0xFF_FFFF);
                if let Some(target) = target {
                    if snes_cpu_to_rom_offset(mapping, target, rom_len).is_some() {
                        queue.push_back((target, mode.0, mode.1));
                    } else {
                        warnings.push(format!("Destino 0x{target:06X} de {mnemonic} em 0x{pc:06X} não pertence a uma janela ROM mapeável; análise encerrada nesse caminho."));
                    }
                } else {
                    warnings.push(format!("{mnemonic} indireto em 0x{pc:06X} não possui destino estático; análise encerrada nesse caminho."));
                }
                if instruction.is_conditional_branch || instruction.is_call {
                    queue.push_back((next, mode.0, mode.1));
                }
                break;
            }
            pc = next;
        }
    }

    warnings.sort();
    warnings.dedup();
    Ok((decoded.into_values().collect(), warnings))
}
