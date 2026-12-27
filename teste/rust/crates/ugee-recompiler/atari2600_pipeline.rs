use std::path::Path;
use ugee_recompiler::{AnalysisOptions, ConsoleTarget, analyze_bytes};

fn synthetic_enduro_style_4k() -> Vec<u8> {
    let mut rom = vec![0xEA; 4096];
    // SEI; CLD; LDX #$FF; TXS; LDA #$00; STA $80; JMP $F000.
    rom[..10].copy_from_slice(&[0x78, 0xD8, 0xA2, 0xFF, 0x9A, 0xA9, 0x00, 0x85, 0x80, 0x4C]);
    rom[10..12].copy_from_slice(&0xF000u16.to_le_bytes());
    // IRQ/NMI and RESET vectors at the end of the 4 KiB image.
    rom[4090..4092].copy_from_slice(&0xF000u16.to_le_bytes());
    rom[4092..4094].copy_from_slice(&0xF000u16.to_le_bytes());
    rom[4094..4096].copy_from_slice(&0xF000u16.to_le_bytes());
    rom
}

#[test]
fn analyzes_enduro_style_atari2600_cartridge_from_reset_vector() {
    let rom = synthetic_enduro_style_4k();
    let report = analyze_bytes(
        Path::new("Enduro (1983) (Activision-Dactar) (PAL-M) [!].a26"),
        &rom,
        &AnalysisOptions::for_target(ConsoleTarget::Atari2600),
    )
    .expect("análise de cartucho Atari 2600");

    assert_eq!(report.target, ConsoleTarget::Atari2600);
    assert_eq!(report.program_image.entry_point, 0xF000);
    assert_eq!(
        report.isa.name,
        "MOS 6507 (6502 compatível, barramento externo de 13 bits)"
    );
    assert_eq!(report.instructions.first().unwrap().mnemonic, "SEI");
    assert_eq!(report.instructions[2].mnemonic, "LDX");
    assert_eq!(
        report.memory_map.profile,
        "Atari 2600 — MOS 6507, TIA e RIOT 6532"
    );
    assert!(!report.ir_functions.is_empty());
    assert!(
        report
            .ir_functions
            .iter()
            .flat_map(|function| &function.values)
            .any(|value| matches!(value.op, ugee_recompiler::IrOp::Store { bits: 8, .. }))
    );
    // O pipeline não deve anunciar o antigo estado de lifting parcial:
    // instruções com lowering disponível seguem para recompilação nativa,
    // enquanto as demais permanecem no caminho de referência.
    assert!(report.warnings.iter().any(|warning| {
        warning.contains(
            "As instruções com lifting e lowering disponíveis podem ser recompiladas para x86-64",
        )
    }));
    assert!(
        !report.warnings.iter().any(|warning| {
            warning.contains("lifting 6507 para IR está parcialmente habilitado")
        })
    );
    assert!(report.binary_identification.is_some());
}
