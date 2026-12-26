use crate::{
    cfg::summarize_control_flow,
    error::RecompilerError,
    model::{AnalysisReport, ConsoleTarget, ProgramImage},
    pipeline::AnalysisOptions,
    platforms::psx::{
        cfg::build_control_flow,
        chd::decompress_chd_bytes,
        container::{
            ContainerKind, ContainerReport, MAX_CONTAINER_BYTES,
            extract_psx_boot_executable_from_bytes, extract_psx_boot_executable_from_cue,
            inspect_container_bytes,
        },
        decoder::decode_mips_reachable,
        executable::{inspect_psx_exe, psx_program_image},
        isa::descriptor as psx_isa_descriptor,
        lift::lift_mips_r3000a,
        memory::{psx_memory_map, psx_virtual_to_physical},
        pbp::{PbpArchive, PsarPayloadKind, extract_psar_disc_image},
    },
    sections::analyze_sections,
    symbols::discover_symbols_for_image,
};
use sha2::Digest;
use std::path::Path;

fn analyze_psx_executable(
    source: &str,
    bytes: &[u8],
    options: &AnalysisOptions,
    container: Option<ContainerReport>,
    mut extra_warnings: Vec<String>,
) -> Result<AnalysisReport, RecompilerError> {
    let header = inspect_psx_exe(bytes)?;
    let image = psx_program_image(bytes, &header);
    let text_end = header
        .text_offset
        .checked_add(header.text_size as usize)
        .ok_or_else(|| {
            RecompilerError::InvalidFormat("overflow no fim do segmento text PSX".into())
        })?
        .min(bytes.len());
    let text = &bytes[header.text_offset..text_end];
    let physical_text = psx_virtual_to_physical(header.text_address).ok_or_else(|| {
        RecompilerError::InvalidFormat(
            "endereço base de text PSX não possui alias físico direto".into(),
        )
    })?;
    let physical_entry = psx_virtual_to_physical(header.initial_pc).ok_or_else(|| {
        RecompilerError::InvalidFormat("PC inicial PSX não possui alias físico direto".into())
    })?;
    let entry_offset = physical_entry.checked_sub(physical_text).ok_or_else(|| {
        RecompilerError::InvalidFormat("PC inicial está antes do segmento text PSX".into())
    })? as usize;
    if entry_offset >= text.len() || entry_offset & 3 != 0 {
        return Err(RecompilerError::Unsupported(format!(
            "PC inicial 0x{:08X} não aponta para uma instrução alinhada dentro do segmento text",
            header.initial_pc
        )));
    }
    let executable_text = &text[entry_offset..];
    let aligned_len = executable_text.len() & !3usize;
    if aligned_len == 0 {
        return Err(RecompilerError::InvalidFormat(
            "segmento text não contém instrução MIPS completa a partir do PC inicial".into(),
        ));
    }
    if options.max_code_bytes < 4 {
        return Err(RecompilerError::InvalidConfiguration(
            "max_code_bytes precisa permitir ao menos uma instrução MIPS (4 bytes)".into(),
        ));
    }
    let (instructions, mut decode_warnings) = decode_mips_reachable(
        text,
        header.text_address,
        header.initial_pc,
        options.max_code_bytes,
        options.max_instructions,
    )?;
    if instructions.is_empty() {
        return Err(RecompilerError::InvalidFormat(
            "nenhuma instrução MIPS alcançável foi encontrada a partir do PC inicial".into(),
        ));
    }
    let blocks = build_control_flow(&instructions);
    let symbols = discover_symbols_for_image(&instructions, bytes, &image);
    let section_analysis = analyze_sections(&image, bytes.len() as u64);
    let control_flow = summarize_control_flow(&instructions, &blocks);
    let ir = lift_mips_r3000a(&instructions, blocks.iter().map(|b| b.id).collect());
    let mut warnings = image.warnings.clone();
    warnings.append(&mut extra_warnings);
    warnings.append(&mut decode_warnings);
    if executable_text.len() != aligned_len {
        warnings.push(format!("{} byte(s) finais do segmento text não foram decodificados por não completarem uma palavra MIPS.", executable_text.len() - aligned_len));
    }
    if entry_offset > 0 {
        warnings.push(format!("Existem {} byte(s) anteriores ao PC inicial no segmento text; somente instruções alcançáveis a partir da entrada (inclusive desvios para trás) são decodificadas.", entry_offset));
    }
    warnings.push("A descoberta recursiva identifica apenas caminhos alcançáveis a partir do PC inicial; destinos indiretos e saltos dinâmicos dependem do runtime de referência.".into());
    Ok(AnalysisReport {
        target: ConsoleTarget::Psx,
        container,
        source: source.into(),
        binary_identification: None,
        detected_mapping: None,
        program_image: image,
        section_analysis,
        control_flow,
        memory_map: psx_memory_map(),
        isa: psx_isa_descriptor(),
        instructions,
        basic_blocks: blocks,
        symbols,
        ir_functions: vec![ir],
        warnings,
    })
}

pub(crate) fn analyze_psx(
    source: &str,
    path: &Path,
    bytes: &[u8],
    options: &AnalysisOptions,
) -> Result<AnalysisReport, RecompilerError> {
    if bytes.starts_with(b"PS-X EXE") {
        return analyze_psx_executable(source, bytes, options, None, Vec::new());
    }
    let container = inspect_container_bytes(path, bytes)?;
    let mut container_warnings = Vec::new();
    let extracted = match &container.kind {
        ContainerKind::Iso9660 => extract_psx_boot_executable_from_bytes(path, bytes)?,
        ContainerKind::Cue if path.is_file() => extract_psx_boot_executable_from_cue(path)?,
        ContainerKind::Cue => None,
        ContainerKind::ChdV4 | ContainerKind::ChdV5 => {
            let image = decompress_chd_bytes(bytes, MAX_CONTAINER_BYTES)?;
            container_warnings.push(format!(
                "CHD v{} descomprimido: {} bytes lógicos, hunk de {} bytes e unidade de {} bytes.",
                image.version, image.logical_bytes, image.hunk_bytes, image.unit_bytes
            ));
            extract_psx_boot_executable_from_bytes(path, &image.data)?
        }
        ContainerKind::Pbp => {
            let archive = PbpArchive::parse(bytes)?;
            let payload = archive.data_psar(bytes)?;
            let kind = archive.psar_payload_kind(bytes)?;
            match kind {
                PsarPayloadKind::PsIsoImage | PsarPayloadKind::PsTitleImage => {
                    match extract_psar_disc_image(payload, 0, MAX_CONTAINER_BYTES) {
                        Ok(disc) => {
                            let id = disc.disc_id.as_deref().unwrap_or("sem ID");
                            container_warnings.push(format!(
                                "DATA.PSAR: disco 1 extraído ({id}), {} setores / {} bytes raw descomprimidos.",
                                disc.sector_count,
                                disc.data.len()
                            ));
                            extract_psx_boot_executable_from_bytes(path, &disc.data)?
                        }
                        Err(RecompilerError::Unsupported(reason)) => {
                            container_warnings.push(format!(
                                "DATA.PSAR identificado como {kind:?}, mas não foi aberto: {reason}."
                            ));
                            None
                        }
                        Err(error) => return Err(error),
                    }
                }
                PsarPayloadKind::NpUmImage => {
                    container_warnings.push(
                        "DATA.PSAR contém NPUMDIMG (mídia PSP), não uma imagem PS1 diretamente recompilável.".into(),
                    );
                    None
                }
                PsarPayloadKind::PsarArchive | PsarPayloadKind::Unknown => {
                    container_warnings.push(
                        "DATA.PSAR foi localizado, mas não corresponde a uma imagem PSISOIMG/PSTITLEIMG conhecida.".into(),
                    );
                    None
                }
            }
        }
        _ => None,
    };
    if let Some((executable_path, executable)) = extracted {
        return analyze_psx_executable(source, &executable, options, Some(container), {
            container_warnings.push(format!(
                "Executável de inicialização extraído da mídia: {executable_path}."
            ));
            container_warnings
        });
    }
    let mut warnings = container.warnings.clone();
    warnings.extend(container_warnings);
    match &container.kind {
        ContainerKind::Iso9660 => warnings.push(
            "ISO9660 válido, mas não foi possível localizar em SYSTEM.CNF um arquivo PS-X EXE válido; foi produzido apenas inventário do disco.".into(),
        ),
        ContainerKind::Cue => warnings.push(
            "Folha CUE inventariada; nenhuma faixa de dados continha um ISO9660 com PS-X EXE indicado por SYSTEM.CNF.".into(),
        ),
        ContainerKind::ChdV4 | ContainerKind::ChdV5 => warnings.push(
            "CHD foi inventariado; se a descompressão ou a extração não avançou, consulte os avisos da cadeia de mídia.".into(),
        ),
        ContainerKind::Pbp => warnings.push(
            "Estrutura PBP inventariada; imagens PSISOIMG/PSTITLEIMG não protegidas podem ser extraídas. Conteúdo PGD/AMCTRL permanece indisponível sem a camada criptográfica correspondente.".into(),
        ),
        ContainerKind::Raw2352 => warnings.push(
            "Imagem raw reconhecida, mas sem CUE correspondente não é possível garantir o início da faixa e a geometria do disco.".into(),
        ),
    }
    let mut hasher = sha2::Sha256::new();
    hasher.update(bytes);
    let source_hash = hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    let program_image = ProgramImage {
        target: ConsoleTarget::Psx,
        entry_point: 0,
        sections: vec![],
        warnings: warnings.clone(),
        source_sha256: source_hash,
    };
    let section_analysis = analyze_sections(&program_image, bytes.len() as u64);
    let control_flow = summarize_control_flow(&[], &[]);
    Ok(AnalysisReport {
        target: ConsoleTarget::Psx,
        container: Some(container.clone()),
        source: source.into(),
        binary_identification: None,
        detected_mapping: None,
        program_image,
        section_analysis,
        control_flow,
        memory_map: psx_memory_map(),
        isa: psx_isa_descriptor(),
        instructions: vec![],
        basic_blocks: vec![],
        symbols: vec![],
        ir_functions: vec![],
        warnings,
    })
}
