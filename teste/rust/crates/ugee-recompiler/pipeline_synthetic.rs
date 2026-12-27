use std::path::Path;
use ugee_recompiler::{
    AddressSpace, AnalysisOptions, ConsoleTarget, SnesMapping, analyze_bytes, validate_ir,
};

fn synthetic_snes_lorom() -> Vec<u8> {
    let mut rom = vec![0xEA; 0x8000];
    // Código executável sintético no início do banco 00.
    rom[0..4].copy_from_slice(&[0xA9, 0x42, 0xEA, 0xEA]);
    let header = 0x7FC0;
    rom[header..header + 21].copy_from_slice(b"UGEE SYNTHETIC ROM   ");
    rom[header + 0x15] = 0x20; // LoROM
    rom[header + 0x16] = 0;
    rom[header + 0x17] = 5;
    rom[header + 0x18] = 0;
    rom[header + 0x1C..header + 0x1E].copy_from_slice(&0x1234u16.to_le_bytes());
    rom[header + 0x1E..header + 0x20].copy_from_slice(&(0x1234u16 ^ 0xFFFF).to_le_bytes());
    rom[header + 0x3C..header + 0x3E].copy_from_slice(&0x8000u16.to_le_bytes());
    rom
}

fn synthetic_psx_exe() -> Vec<u8> {
    let mut exe = vec![0u8; 0x804];
    exe[..8].copy_from_slice(b"PS-X EXE");
    exe[0x10..0x14].copy_from_slice(&0x80010000u32.to_le_bytes());
    exe[0x14..0x18].copy_from_slice(&0u32.to_le_bytes());
    exe[0x18..0x1C].copy_from_slice(&0x80010000u32.to_le_bytes());
    exe[0x1C..0x20].copy_from_slice(&4u32.to_le_bytes());
    exe[0x800..0x804].copy_from_slice(&0u32.to_le_bytes()); // NOP
    exe
}

#[test]
fn analyzes_synthetic_snes_lorom_from_reset_vector() {
    let rom = synthetic_snes_lorom();
    let mut options = AnalysisOptions::for_target(ConsoleTarget::Snes);
    options.max_code_bytes = 16;
    options.max_instructions = 4;
    let report = analyze_bytes(Path::new("fixture.sfc"), &rom, &options).expect("análise SNES");
    assert_eq!(report.target, ConsoleTarget::Snes);
    assert_eq!(report.detected_mapping, Some(SnesMapping::LoRom));
    assert_eq!(report.program_image.entry_point, 0x8000);
    assert_eq!(
        report
            .instructions
            .first()
            .map(|instruction| instruction.mnemonic.as_str()),
        Some("LDA")
    );
    assert!(!report.basic_blocks.is_empty());
    assert!(!report.ir_functions[0].values.is_empty());
    assert_eq!(
        report.section_analysis.section_count,
        report.program_image.sections.len()
    );
    assert_eq!(report.control_flow.block_count, report.basic_blocks.len());
    assert!(
        report
            .symbols
            .iter()
            .any(|symbol| symbol.name == "entry_00008000"
                && symbol.address_space == AddressSpace::Cpu)
    );
    validate_ir(&report.ir_functions[0]).expect("IR SNES tipada");
    assert!(
        report
            .warnings
            .iter()
            .any(|warning| warning.contains("max_instructions=4"))
    );
}

#[test]
fn starts_psx_translation_at_initial_pc_even_when_it_uses_a_different_kseg_alias() {
    let mut exe = vec![0u8; 0x808];
    exe[..8].copy_from_slice(b"PS-X EXE");
    exe[0x10..0x14].copy_from_slice(&0xA0010004u32.to_le_bytes()); // KSEG1 alias of 0x80010004
    exe[0x18..0x1C].copy_from_slice(&0x80010000u32.to_le_bytes());
    exe[0x1C..0x20].copy_from_slice(&8u32.to_le_bytes());
    exe[0x800..0x804].copy_from_slice(&0x24080001u32.to_le_bytes());
    exe[0x804..0x808].copy_from_slice(&0u32.to_le_bytes());
    let report = analyze_bytes(
        Path::new("entry-alias.exe"),
        &exe,
        &AnalysisOptions::for_target(ConsoleTarget::Psx),
    )
    .unwrap();
    assert_eq!(
        report
            .instructions
            .first()
            .map(|instruction| instruction.address),
        Some(0xA0010004)
    );
    assert!(
        report
            .warnings
            .iter()
            .any(|warning| warning.contains("anteriores ao PC inicial"))
    );
    assert!(
        !report
            .section_analysis
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code == "ENTRY_POINT_NOT_EXECUTABLE")
    );
    validate_ir(&report.ir_functions[0]).expect("IR PSX com alias KSEG");
}

#[test]
fn analyzes_synthetic_psx_exe_and_lifts_mips_nop() {
    let exe = synthetic_psx_exe();
    let mut options = AnalysisOptions::for_target(ConsoleTarget::Psx);
    options.max_code_bytes = 16;
    options.max_instructions = 4;
    let report = analyze_bytes(Path::new("fixture.exe"), &exe, &options).expect("análise PSX");
    assert_eq!(report.target, ConsoleTarget::Psx);
    assert_eq!(report.program_image.entry_point, 0x80010000);
    assert_eq!(
        report
            .instructions
            .first()
            .map(|instruction| instruction.mnemonic.as_str()),
        Some("NOP")
    );
    assert!(!report.basic_blocks.is_empty());
    assert_eq!(report.section_analysis.executable_sections, 1);
    assert_eq!(report.control_flow.block_count, report.basic_blocks.len());
    assert!(
        report.ir_functions[0]
            .values
            .iter()
            .any(|value| matches!(value.op, ugee_recompiler::IrOp::Nop))
    );
    validate_ir(&report.ir_functions[0]).expect("IR PSX tipada");
}
