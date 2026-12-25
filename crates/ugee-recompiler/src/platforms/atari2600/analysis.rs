use crate::{
    cfg::summarize_control_flow,
    error::RecompilerError,
    model::{AnalysisReport, ConsoleTarget},
    pipeline::AnalysisOptions,
    platforms::atari2600::{
        cartridge::inspect_cartridge,
        cfg::build_control_flow,
        decoder::decode_6507_reachable,
        image::atari2600_program_image,
        isa::descriptor,
        lift::lift_6507,
        memory::atari2600_memory_map,
    },
    sections::analyze_sections,
    symbols::discover_symbols_for_image,
    optimize::{optimize_ir, validate_ir},
};

pub(crate) fn analyze_atari2600(
    source: &str,
    bytes: &[u8],
    options: &AnalysisOptions,
) -> Result<AnalysisReport, RecompilerError> {
    let cartridge = inspect_cartridge(bytes)?;
    let image = atari2600_program_image(bytes, &cartridge);
    let (instructions, mut discovery_warnings) = decode_6507_reachable(
        bytes,
        cartridge.reset_vector,
        options.max_code_bytes,
        options.max_instructions,
    )?;
    let blocks = build_control_flow(&instructions);
    let symbols = discover_symbols_for_image(&instructions, bytes, &image);
    let section_analysis = analyze_sections(&image, bytes.len() as u64);
    let control_flow = summarize_control_flow(&instructions, &blocks);

    let mut ir_functions = Vec::with_capacity(blocks.len());
    let mut lifting_warnings = Vec::new();
    for block in &blocks {
        let addresses: std::collections::HashSet<u64> = block.instruction_addresses.iter().copied().collect();
        let selected: Vec<_> = instructions.iter()
            .filter(|instruction| addresses.contains(&instruction.address))
            .cloned()
            .collect();
        if selected.is_empty() { continue; }
        let mut function = lift_6507(&selected, vec![block.id]);
        lifting_warnings.extend(function.warnings.iter().cloned());
        optimize_ir(&mut function)?;
        validate_ir(&function)?;
        ir_functions.push(function);
    }

    let mut warnings = image.warnings.clone();
    warnings.append(&mut discovery_warnings);
    warnings.append(&mut lifting_warnings);
    warnings.push(format!(
        "Cartucho Atari 2600 {:?}, {} bytes; NMI=0x{:04X}, RESET=0x{:04X}, IRQ/BRK=0x{:04X}; {} instruções classificadas a partir da entrada.",
        cartridge.mapper,
        cartridge.rom_size,
        cartridge.nmi_vector,
        cartridge.reset_vector,
        cartridge.irq_vector,
        instructions.len()
    ));
    warnings.push(
        "O MOS 6507 não possui entradas externas NMI/IRQ; o vetor RESET inicia a CPU e o vetor IRQ/BRK continua relevante para a instrução BRK. O lifting 6507 para IR está parcialmente habilitado; instruções sem semântica explícita permanecem no caminho de referência. A recompilação nativa continua desativada até a integração do barramento TIA/RIOT e a semântica completa do processador.".into()
    );
    warnings.sort();
    warnings.dedup();

    Ok(AnalysisReport {
        target: ConsoleTarget::Atari2600,
        container: None,
        source: source.into(),
        binary_identification: None,
        detected_mapping: None,
        program_image: image,
        section_analysis,
        control_flow,
        memory_map: atari2600_memory_map(),
        isa: descriptor(),
        instructions,
        basic_blocks: blocks,
        symbols,
        ir_functions,
        warnings,
    })
}
