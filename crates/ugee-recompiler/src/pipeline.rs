use crate::{
    backend::{HostAbi, NativeCode, generate_x86_64},
    error::{RecompilerError, io_at},
    link::resolve_control_flow_links,
    model::{AnalysisReport, ConsoleTarget, SnesMapping},
    optimize::{OptimizationStats, optimize_ir, validate_ir},
    package::{FallbackBlock, PackageInput, sha256_file, write_package},
    platforms::{psx, snes},
};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};
use ugee_binary::identify_bytes;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AnalysisOptions {
    pub target: ConsoleTarget,
    pub max_input_bytes: u64,
    pub max_code_bytes: usize,
    pub max_instructions: usize,
    pub snes_mapping_override: Option<SnesMapping>,
    pub snes_accumulator_8bit: bool,
    pub snes_index_8bit: bool,
    pub snes_emulation_mode: bool,
}
impl AnalysisOptions {
    pub fn for_target(target: ConsoleTarget) -> Self {
        Self {
            target,
            // Mídias PSX (CHD/PBP/ISO) podem ultrapassar 512 MiB. O limite
            // do analisador deve acompanhar o teto explícito do leitor PSX.
            max_input_bytes: if target == ConsoleTarget::Psx {
                1024 * 1024 * 1024
            } else {
                512 * 1024 * 1024
            },
            max_code_bytes: 8 * 1024 * 1024,
            max_instructions: 1_000_000,
            snes_mapping_override: None,
            snes_accumulator_8bit: true,
            snes_index_8bit: true,
            snes_emulation_mode: true,
        }
    }
}

#[derive(Clone, Debug)]
pub struct RecompileOptions {
    pub analysis: AnalysisOptions,
    pub host_abi: HostAbi,
    pub output: PathBuf,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecompileSummary {
    pub output_directory: String,
    pub target: ConsoleTarget,
    pub native_blocks: usize,
    pub fallback_blocks: usize,
    pub native_code_bytes: u64,
    pub optimization: OptimizationStats,
    pub source_sha256: String,
}

pub fn analyze_file(
    path: impl AsRef<Path>,
    options: &AnalysisOptions,
) -> Result<AnalysisReport, RecompilerError> {
    let path = path.as_ref();
    let metadata = fs::metadata(path).map_err(|e| io_at(path, e))?;
    if !metadata.is_file() {
        return Err(RecompilerError::InvalidFormat(format!(
            "'{}' não é arquivo regular",
            path.display()
        )));
    }
    if metadata.len() > options.max_input_bytes {
        return Err(RecompilerError::InvalidConfiguration(format!(
            "arquivo {} bytes excede o limite configurado de {} bytes",
            metadata.len(),
            options.max_input_bytes
        )));
    }
    let bytes = fs::read(path).map_err(|e| io_at(path, e))?;
    analyze_bytes(path, &bytes, options)
}

pub fn analyze_bytes(
    path: impl AsRef<Path>,
    bytes: &[u8],
    options: &AnalysisOptions,
) -> Result<AnalysisReport, RecompilerError> {
    if bytes.len() as u64 > options.max_input_bytes {
        return Err(RecompilerError::InvalidConfiguration(
            "arquivo excede max_input_bytes".into(),
        ));
    }
    let path = path.as_ref();
    let source = path.to_string_lossy().into_owned();
    let file_name = path
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or("arquivo");
    let identification = identify_bytes(file_name, bytes);
    if identification.confidence != ugee_binary::DetectionConfidence::Low {
        let mismatch = match options.target {
            ConsoleTarget::Snes => matches!(
                identification.architecture,
                Some(ugee_binary::CpuArchitecture::Mips | ugee_binary::CpuArchitecture::Mos6507)
            ),
            ConsoleTarget::Psx => {
                identification.architecture == Some(ugee_binary::CpuArchitecture::Wdc65816)
                    || identification.architecture == Some(ugee_binary::CpuArchitecture::Mos6507)
            }
            ConsoleTarget::Atari2600 => matches!(
                identification.architecture,
                Some(ugee_binary::CpuArchitecture::Wdc65816 | ugee_binary::CpuArchitecture::Mips)
            ),
        };
        if mismatch {
            return Err(RecompilerError::InvalidFormat(format!(
                "o conteúdo foi identificado com alta evidência como {:?}, incompatível com o alvo solicitado {:?}",
                identification.format, options.target
            )));
        }
    }
    let mut report = match options.target {
        ConsoleTarget::Snes => snes::analyze_snes(&source, bytes, options)?,
        ConsoleTarget::Psx => psx::analyze_psx(&source, path, bytes, options)?,
        ConsoleTarget::Atari2600 => {
            crate::platforms::atari2600::analyze_atari2600(&source, bytes, options)?
        }
    };
    report.binary_identification = Some(identification);
    Ok(report)
}

pub fn recompile_file(
    path: impl AsRef<Path>,
    options: &RecompileOptions,
) -> Result<RecompileSummary, RecompilerError> {
    let source = path.as_ref();
    let analysis = analyze_file(source, &options.analysis)?;
    if analysis.instructions.is_empty() || analysis.basic_blocks.is_empty() {
        return Err(RecompilerError::Unsupported(
            "o arquivo possui apenas inventário ou não contém blocos executáveis identificáveis para recompilação".into(),
        ));
    }
    let snes_modes = if analysis.target == ConsoleTarget::Snes {
        Some(snes::infer_block_modes(
            &analysis,
            options.analysis.snes_accumulator_8bit,
            options.analysis.snes_index_8bit,
            options.analysis.snes_emulation_mode,
        )?)
    } else {
        None
    };
    let mut native_blocks: Vec<(u32, crate::model::IrFunction, NativeCode)> = Vec::new();
    let mut fallback_blocks: Vec<FallbackBlock> = Vec::new();
    let mut total_stats = OptimizationStats::default();
    for block in &analysis.basic_blocks {
        let addresses: std::collections::HashSet<u64> =
            block.instruction_addresses.iter().copied().collect();
        let selected: Vec<_> = analysis
            .instructions
            .iter()
            .filter(|i| addresses.contains(&i.address))
            .cloned()
            .collect();
        if selected.is_empty() {
            continue;
        }
        if analysis.target == ConsoleTarget::Psx {
            if let Some(reason) = psx::delay_slot_problem(&selected) {
                fallback_blocks.push(FallbackBlock {
                    guest_entry: block.start_address,
                    block_id: block.id,
                    reason,
                    ir: None,
                });
                continue;
            }
        }
        let mut ir = match analysis.target {
            ConsoleTarget::Snes => {
                let Some((accumulator_8bit, index_8bit)) = snes_modes
                    .as_ref()
                    .and_then(|modes| modes.get(&block.id))
                    .copied()
                else {
                    fallback_blocks.push(FallbackBlock {
                        guest_entry: block.start_address,
                        block_id: block.id,
                        reason: "estado M/X do bloco não pôde ser determinado com segurança".into(),
                        ir: None,
                    });
                    continue;
                };
                snes::lift_65816_with_mode(
                    &selected,
                    vec![block.id],
                    accumulator_8bit,
                    index_8bit,
                    options.analysis.snes_emulation_mode,
                )
            }
            ConsoleTarget::Psx => psx::lift_mips_r3000a(&selected, vec![block.id]),
            ConsoleTarget::Atari2600 => {
                crate::platforms::atari2600::lift_6507(&selected, vec![block.id])
            }
        };
        let stats = optimize_ir(&mut ir)?;
        total_stats.constants_folded += stats.constants_folded;
        total_stats.branches_simplified += stats.branches_simplified;
        total_stats.no_ops_removed += stats.no_ops_removed;
        total_stats.dead_values_removed += stats.dead_values_removed;
        validate_ir(&ir)?;
        ir.name = format!("bloco_{:08X}", block.start_address);
        match generate_x86_64(&ir, analysis.target, options.host_abi) {
            Ok(native) => native_blocks.push((block.id, ir, native)),
            Err(RecompilerError::Unsupported(reason)) => fallback_blocks.push(FallbackBlock {
                guest_entry: block.start_address,
                block_id: block.id,
                reason,
                ir: Some(ir),
            }),
            Err(error) => return Err(error),
        }
    }
    if native_blocks.is_empty() && fallback_blocks.is_empty() {
        return Err(RecompilerError::Unsupported(
            "nenhum bloco nativo ou de fallback foi produzido; pacote não criado".into(),
        ));
    }
    let covered = native_blocks.len() + fallback_blocks.len();
    if covered != analysis.basic_blocks.len() {
        return Err(RecompilerError::InvalidFormat(format!(
            "cobertura inconsistente: {covered} blocos processados para {} blocos identificados",
            analysis.basic_blocks.len()
        )));
    }
    fallback_blocks.sort_by_key(|block| block.guest_entry);
    let abi_name = match options.host_abi {
        HostAbi::WindowsX64 => "windows_x64",
        HostAbi::SystemV => "system_v",
    };
    let pipeline = match analysis.target {
        ConsoleTarget::Snes => "65816->IR tipada->x86_64 híbrido",
        ConsoleTarget::Psx => "MIPS_R3000A->IR tipada->x86_64 híbrido",
        ConsoleTarget::Atari2600 => "MOS_6507->IR tipada->x86_64 híbrido",
    };
    let native_entries: Vec<(u32, u64)> = native_blocks
        .iter()
        .map(|(block_id, _, native)| (*block_id, native.guest_entry))
        .collect();
    let mut link_report = resolve_control_flow_links(
        &analysis.basic_blocks,
        &analysis.instructions,
        &analysis.symbols,
        &native_entries,
        &fallback_blocks,
    );
    link_report.warnings.push(
        "Relocações absolutas/relativas e MIPS são aplicadas pela API apply_relocations; referências entre blocos recompilados são resolvidas no índice de despacho por PC convidado.".into(),
    );
    let link_report_json = serde_json::to_string_pretty(&link_report).map_err(|error| {
        RecompilerError::InvalidFormat(format!("falha ao serializar relatório de ligação: {error}"))
    })?;
    write_package(PackageInput {
        output: &options.output,
        source,
        analysis: &analysis,
        blocks: &native_blocks,
        fallback_blocks: &fallback_blocks,
        abi_name,
        pipeline_name: pipeline,
        link_report_json: Some(&link_report_json),
    })?;
    let bytes = native_blocks
        .iter()
        .map(|(_, _, native)| native.code.len() as u64)
        .sum();
    Ok(RecompileSummary {
        output_directory: options.output.to_string_lossy().into_owned(),
        target: analysis.target,
        native_blocks: native_blocks.len(),
        fallback_blocks: fallback_blocks.len(),
        native_code_bytes: bytes,
        optimization: total_stats,
        source_sha256: sha256_file(source)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platforms::snes::Decode65816Config;
    #[cfg(all(
        target_arch = "x86_64",
        any(target_os = "windows", target_os = "linux")
    ))]
    #[test]
    fn synthetic_psx_executable_runs_through_the_complete_pipeline_and_package_loader() {
        use crate::{
            execution::{NativeExecutionContext, NativeProgram},
            package::validate_package_directory,
        };

        let root =
            std::env::temp_dir().join(format!("ugee-pipeline-integration-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let source = root.join("synthetic.ps-exe");
        let output = root.join("native-package");

        // PS-X EXE sintético: NOP; JR RA; NOP (delay slot).
        // Não é ROM comercial nem depende de BIOS/emulador.
        let mut executable = vec![0u8; 0x800 + 12];
        executable[..8].copy_from_slice(b"PS-X EXE");
        executable[0x10..0x14].copy_from_slice(&0x8001_0000u32.to_le_bytes());
        executable[0x18..0x1C].copy_from_slice(&0x8001_0000u32.to_le_bytes());
        executable[0x1C..0x20].copy_from_slice(&12u32.to_le_bytes());
        executable[0x800..0x804].copy_from_slice(&0u32.to_le_bytes());
        executable[0x804..0x808].copy_from_slice(&0x03E0_0008u32.to_le_bytes());
        executable[0x808..0x80C].copy_from_slice(&0u32.to_le_bytes());
        fs::write(&source, executable).unwrap();

        #[cfg(target_os = "windows")]
        let host_abi = HostAbi::WindowsX64;
        #[cfg(target_os = "linux")]
        let host_abi = HostAbi::SystemV;
        let options = RecompileOptions {
            analysis: AnalysisOptions::for_target(ConsoleTarget::Psx),
            host_abi,
            output: output.clone(),
        };
        let summary = recompile_file(&source, &options).unwrap();
        assert!(summary.native_blocks > 0);
        assert!(summary.native_code_bytes > 0);

        let validation = validate_package_directory(&output).unwrap();
        assert_eq!(validation.native_block_count, summary.native_blocks);
        assert_eq!(validation.fallback_block_count, summary.fallback_blocks);
        assert!(
            validation
                .checks
                .iter()
                .any(|check| check.contains("ligações"))
        );

        let link_report: crate::link::LinkReport =
            serde_json::from_slice(&fs::read(output.join("link_report.json")).unwrap()).unwrap();
        assert!(link_report.block_links.iter().any(|link| {
            link.kind == crate::link::BlockLinkKind::DynamicTransfer
                && link.resolution == crate::link::BlockLinkResolution::Dynamic
        }));

        let program = NativeProgram::load_package(&output).unwrap();
        let mut context = NativeExecutionContext::default();
        let dispatch = program.dispatch(&mut context, 0x8001_0000, 4).unwrap();
        assert!(matches!(
            dispatch,
            crate::execution::DispatchOutcome::BlockNotFound {
                blocks_executed,
                ..
            } if blocks_executed > 0
        ));
        fs::remove_dir_all(&root).unwrap();
    }

    #[cfg(all(
        target_arch = "x86_64",
        any(target_os = "windows", target_os = "linux")
    ))]
    #[test]
    fn synthetic_snes_and_atari_images_run_through_analysis_linking_package_and_dispatch() {
        use crate::execution::{
            NativeExecutionContext, NativeProgram, NativeRunOutcome, ReferenceStepAction,
        };
        use crate::package::validate_package_directory;

        #[cfg(target_os = "windows")]
        let host_abi = HostAbi::WindowsX64;
        #[cfg(target_os = "linux")]
        let host_abi = HostAbi::SystemV;

        let root = std::env::temp_dir().join(format!(
            "ugee-multi-target-integration-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();

        // SNES LoROM sintética: cabeçalho válido e quatro NOPs a partir de $8000.
        let snes_source = root.join("synthetic.sfc");
        let snes_output = root.join("snes-package");
        let mut snes_rom = vec![0xEA; 0x8000];
        let header = 0x7FC0;
        snes_rom[header..header + 21].copy_from_slice(b"UGEE SYNTHETIC TEST  ");
        snes_rom[header + 0x15] = 0x20;
        snes_rom[header + 0x16] = 0;
        snes_rom[header + 0x17] = 5;
        snes_rom[header + 0x18] = 0;
        snes_rom[header + 0x1C..header + 0x1E].copy_from_slice(&0x1234u16.to_le_bytes());
        snes_rom[header + 0x1E..header + 0x20].copy_from_slice(&0xEDCBu16.to_le_bytes());
        snes_rom[header + 0x3C..header + 0x3E].copy_from_slice(&0x8000u16.to_le_bytes());
        fs::write(&snes_source, snes_rom).unwrap();

        let mut snes_analysis = AnalysisOptions::for_target(ConsoleTarget::Snes);
        snes_analysis.max_code_bytes = 16;
        snes_analysis.max_instructions = 4;
        let snes_options = RecompileOptions {
            analysis: snes_analysis,
            host_abi,
            output: snes_output.clone(),
        };
        let snes_summary = recompile_file(&snes_source, &snes_options).unwrap();
        assert_eq!(snes_summary.target, ConsoleTarget::Snes);
        assert!(snes_summary.native_blocks + snes_summary.fallback_blocks > 0);
        let snes_validation = validate_package_directory(&snes_output).unwrap();
        assert_eq!(
            snes_validation.native_block_count + snes_validation.fallback_block_count,
            snes_summary.native_blocks + snes_summary.fallback_blocks
        );
        assert!(
            snes_validation
                .checks
                .iter()
                .any(|check| check.contains("ligações"))
        );
        let snes_program = NativeProgram::load_package(&snes_output).unwrap();
        let mut snes_context = NativeExecutionContext::default();
        let snes_run = snes_program
            .dispatch_with_reference(&mut snes_context, 0x008000, 8, |_context, _pc| {
                Ok(ReferenceStepAction::Halt)
            })
            .unwrap();
        assert!(matches!(snes_run, NativeRunOutcome::Halted { steps, .. } if steps > 0));

        // Atari 2600 sintético: cartucho fixo de 4 KiB, RESET em $F000 e NOPs.
        let atari_source = root.join("synthetic.a26");
        let atari_output = root.join("atari-package");
        let mut atari_rom = vec![0xEA; 4096];
        atari_rom[4090..4092].copy_from_slice(&0xF000u16.to_le_bytes());
        atari_rom[4092..4094].copy_from_slice(&0xF000u16.to_le_bytes());
        atari_rom[4094..4096].copy_from_slice(&0xF000u16.to_le_bytes());
        fs::write(&atari_source, atari_rom).unwrap();

        let mut atari_analysis = AnalysisOptions::for_target(ConsoleTarget::Atari2600);
        atari_analysis.max_code_bytes = 16;
        atari_analysis.max_instructions = 4;
        let atari_options = RecompileOptions {
            analysis: atari_analysis,
            host_abi,
            output: atari_output.clone(),
        };
        let atari_summary = recompile_file(&atari_source, &atari_options).unwrap();
        assert_eq!(atari_summary.target, ConsoleTarget::Atari2600);
        assert!(atari_summary.native_blocks + atari_summary.fallback_blocks > 0);
        let atari_validation = validate_package_directory(&atari_output).unwrap();
        assert_eq!(
            atari_validation.native_block_count + atari_validation.fallback_block_count,
            atari_summary.native_blocks + atari_summary.fallback_blocks
        );
        assert!(
            atari_validation
                .checks
                .iter()
                .any(|check| check.contains("ligações"))
        );
        let atari_program = NativeProgram::load_package(&atari_output).unwrap();
        let mut atari_context = NativeExecutionContext::default();
        let atari_run = atari_program
            .dispatch_with_reference(&mut atari_context, 0xF000, 8, |_context, _pc| {
                Ok(ReferenceStepAction::Halt)
            })
            .unwrap();
        assert!(matches!(atari_run, NativeRunOutcome::Halted { steps, .. } if steps > 0));

        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn analysis_options_are_bounded_by_default() {
        let options = AnalysisOptions::for_target(ConsoleTarget::Psx);
        assert_eq!(options.max_input_bytes, 1024 * 1024 * 1024);
        assert!(options.max_instructions > 0);
        let _ = Decode65816Config::default();
        assert_eq!(
            AnalysisOptions::for_target(ConsoleTarget::Snes).max_input_bytes,
            512 * 1024 * 1024
        );
        assert_eq!(
            AnalysisOptions::for_target(ConsoleTarget::Atari2600).max_input_bytes,
            512 * 1024 * 1024
        );
    }
}
