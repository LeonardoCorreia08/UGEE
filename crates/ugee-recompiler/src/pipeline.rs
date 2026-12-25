use crate::{
    backend::{generate_x86_64, HostAbi, NativeCode},
    error::{io_at, RecompilerError},
    link::LinkReport,
    model::{AnalysisReport, ConsoleTarget, SnesMapping},
    optimize::{optimize_ir, validate_ir, OptimizationStats},
    package::{write_package, sha256_file, FallbackBlock, PackageInput},
    platforms::{psx, snes},
};
use std::{fs, path::{Path, PathBuf}};
use serde::{Deserialize,Serialize};
use ugee_binary::identify_bytes;

#[derive(Clone,Debug,Deserialize,Serialize)]
#[serde(rename_all="camelCase")]
pub struct AnalysisOptions {
    pub target:ConsoleTarget,
    pub max_input_bytes:u64,
    pub max_code_bytes:usize,
    pub max_instructions:usize,
    pub snes_mapping_override:Option<SnesMapping>,
    pub snes_accumulator_8bit:bool,
    pub snes_index_8bit:bool,
    pub snes_emulation_mode:bool,
}
impl AnalysisOptions {
    pub fn for_target(target:ConsoleTarget)->Self { Self {target,max_input_bytes:512*1024*1024,max_code_bytes:8*1024*1024,max_instructions:1_000_000,
        snes_mapping_override:None,snes_accumulator_8bit:true,snes_index_8bit:true,snes_emulation_mode:true} }
}

#[derive(Clone,Debug)]
pub struct RecompileOptions { pub analysis:AnalysisOptions,pub host_abi:HostAbi,pub output:PathBuf }

#[derive(Clone,Debug,Deserialize,Serialize)]
#[serde(rename_all="camelCase")]
pub struct RecompileSummary { pub output_directory:String,pub target:ConsoleTarget,pub native_blocks:usize,pub fallback_blocks:usize,pub native_code_bytes:u64,pub optimization:OptimizationStats,pub source_sha256:String }

pub fn analyze_file(path:impl AsRef<Path>,options:&AnalysisOptions)->Result<AnalysisReport,RecompilerError> {
    let path=path.as_ref(); let metadata=fs::metadata(path).map_err(|e|io_at(path,e))?;
    if !metadata.is_file() {return Err(RecompilerError::InvalidFormat(format!("'{}' não é arquivo regular",path.display())));}
    if metadata.len()>options.max_input_bytes {return Err(RecompilerError::InvalidConfiguration(format!("arquivo {} bytes excede o limite configurado de {} bytes",metadata.len(),options.max_input_bytes)));}
    let bytes=fs::read(path).map_err(|e|io_at(path,e))?;
    analyze_bytes(path,&bytes,options)
}

pub fn analyze_bytes(path:impl AsRef<Path>,bytes:&[u8],options:&AnalysisOptions)->Result<AnalysisReport,RecompilerError> {
    if bytes.len() as u64>options.max_input_bytes {return Err(RecompilerError::InvalidConfiguration("arquivo excede max_input_bytes".into()));}
    let path=path.as_ref();
    let source=path.to_string_lossy().into_owned();
    let file_name=path.file_name().and_then(|value|value.to_str()).unwrap_or("arquivo");
    let identification=identify_bytes(file_name,bytes);
    if identification.confidence!=ugee_binary::DetectionConfidence::Low {
        let mismatch=match options.target {
            ConsoleTarget::Snes=>matches!(identification.architecture, Some(ugee_binary::CpuArchitecture::Mips | ugee_binary::CpuArchitecture::Mos6507)),
            ConsoleTarget::Psx=>identification.architecture==Some(ugee_binary::CpuArchitecture::Wdc65816)
                || identification.architecture==Some(ugee_binary::CpuArchitecture::Mos6507),
            ConsoleTarget::Atari2600=>matches!(identification.architecture,
                Some(ugee_binary::CpuArchitecture::Wdc65816 | ugee_binary::CpuArchitecture::Mips)),

        };
        if mismatch {
            return Err(RecompilerError::InvalidFormat(format!(
                "o conteúdo foi identificado com alta evidência como {:?}, incompatível com o alvo solicitado {:?}",
                identification.format,options.target
            )));
        }
    }
    let mut report=match options.target {
        ConsoleTarget::Snes=>snes::analyze_snes(&source,bytes,options)?,
        ConsoleTarget::Psx=>psx::analyze_psx(&source,path,bytes,options)?,
        ConsoleTarget::Atari2600=>crate::platforms::atari2600::analyze_atari2600(&source,bytes,options)?,
    };
    report.binary_identification=Some(identification);
    Ok(report)
}

pub fn recompile_file(path:impl AsRef<Path>,options:&RecompileOptions)->Result<RecompileSummary,RecompilerError> {
    let source=path.as_ref();
    let analysis=analyze_file(source,&options.analysis)?;
    if analysis.target == ConsoleTarget::Atari2600 {
        return Err(RecompilerError::Unsupported(
            "a análise do Atari 2600 está habilitada, mas a recompilação nativa 6507 requer o lifting completo e o barramento TIA/RIOT; o arquivo original não foi alterado".into()
        ));
    }
    if analysis.instructions.is_empty() {
        return Err(RecompilerError::Unsupported("o arquivo possui apenas inventário de container; nenhum bloco executável foi identificado para recompilação".into()));
    }
    let snes_modes=if analysis.target==ConsoleTarget::Snes {
        Some(snes::infer_block_modes(&analysis,options.analysis.snes_accumulator_8bit,options.analysis.snes_index_8bit,options.analysis.snes_emulation_mode)?)
    } else { None };
    let mut native_blocks:Vec<(u32,crate::model::IrFunction,NativeCode)>=Vec::new();
    let mut fallback_blocks:Vec<FallbackBlock>=Vec::new();
    let mut total_stats=OptimizationStats::default();
    for block in &analysis.basic_blocks {
        let addresses:std::collections::HashSet<u64>=block.instruction_addresses.iter().copied().collect();
        let selected:Vec<_>=analysis.instructions.iter().filter(|i|addresses.contains(&i.address)).cloned().collect();
        if selected.is_empty(){continue;}
        if analysis.target==ConsoleTarget::Psx {
            if let Some(reason)=psx::delay_slot_problem(&selected) {
                fallback_blocks.push(FallbackBlock { guest_entry:block.start_address, block_id:block.id, reason });
                continue;
            }
        }
        let mut ir=match analysis.target {
            ConsoleTarget::Snes=>{
                let Some((accumulator_8bit,index_8bit))=snes_modes.as_ref().and_then(|modes|modes.get(&block.id)).copied() else {
                    fallback_blocks.push(FallbackBlock { guest_entry:block.start_address, block_id:block.id, reason:"estado M/X do bloco não pôde ser determinado com segurança".into() });
                    continue;
                };
                snes::lift_65816_with_mode(&selected,vec![block.id],accumulator_8bit,index_8bit,options.analysis.snes_emulation_mode)
            }
            ConsoleTarget::Psx=>psx::lift_mips_r3000a(&selected,vec![block.id]),
            ConsoleTarget::Atari2600=>return Err(RecompilerError::Unsupported("lifting 6507 não habilitado".into())),
        };
        let stats=optimize_ir(&mut ir)?;
        total_stats.constants_folded+=stats.constants_folded;
        total_stats.branches_simplified+=stats.branches_simplified;
        total_stats.no_ops_removed+=stats.no_ops_removed;
        total_stats.dead_values_removed+=stats.dead_values_removed;
        validate_ir(&ir)?;
        ir.name=format!("bloco_{:08X}",block.start_address);
        match generate_x86_64(&ir,analysis.target,options.host_abi) {
            Ok(native)=>native_blocks.push((block.id,ir,native)),
            Err(RecompilerError::Unsupported(reason))=>fallback_blocks.push(FallbackBlock {
                guest_entry:block.start_address,
                block_id:block.id,
                reason,
            }),
            Err(error)=>return Err(error),
        }
    }
    if native_blocks.is_empty() {
        let reasons=fallback_blocks.iter().take(4).map(|block|format!("0x{:X}: {}",block.guest_entry,block.reason)).collect::<Vec<_>>().join("; ");
        return Err(RecompilerError::Unsupported(format!("nenhum bloco pôde ser gerado como código nativo; pacote não criado. Motivos: {reasons}")));
    }
    let covered=native_blocks.len()+fallback_blocks.len();
    if covered!=analysis.basic_blocks.len() {
        return Err(RecompilerError::InvalidFormat(format!("cobertura inconsistente: {covered} blocos processados para {} blocos identificados",analysis.basic_blocks.len())));
    }
    fallback_blocks.sort_by_key(|block|block.guest_entry);
    let abi_name=match options.host_abi{HostAbi::WindowsX64=>"windows_x64",HostAbi::SystemV=>"system_v"};
    let pipeline=match analysis.target{ConsoleTarget::Snes=>"65816->IR tipada->x86_64 híbrido",ConsoleTarget::Psx=>"MIPS_R3000A->IR tipada->x86_64 híbrido",ConsoleTarget::Atari2600=>"MOS_6507->análise estática (sem backend nativo)"};
    let mut link_report=LinkReport::default();
    link_report.warnings.push("Os blocos x86-64 são independentes e ligados pelo dispatcher através do PC convidado; não há referências relativas entre os blobs nesta versão.".into());
    link_report.warnings.push("Relocações de mídia e de executáveis convidadas são preservadas na análise, mas não são relocações do código host.".into());
    let link_report_json=serde_json::to_string_pretty(&link_report)
        .map_err(|error|RecompilerError::InvalidFormat(format!("falha ao serializar relatório de ligação: {error}")))?;
    write_package(PackageInput{
        output:&options.output,
        source,
        analysis:&analysis,
        blocks:&native_blocks,
        fallback_blocks:&fallback_blocks,
        abi_name,
        pipeline_name:pipeline,
        link_report_json:Some(&link_report_json),
    })?;
    let bytes=native_blocks.iter().map(|(_,_,native)|native.code.len() as u64).sum();
    Ok(RecompileSummary{
        output_directory:options.output.to_string_lossy().into_owned(),
        target:analysis.target,
        native_blocks:native_blocks.len(),
        fallback_blocks:fallback_blocks.len(),
        native_code_bytes:bytes,
        optimization:total_stats,
        source_sha256:sha256_file(source)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platforms::snes::Decode65816Config;
    #[test]
    fn analysis_options_are_bounded_by_default() {
        let options=AnalysisOptions::for_target(ConsoleTarget::Psx);
        assert_eq!(options.max_input_bytes,512*1024*1024);
        assert!(options.max_instructions>0);
        let _=Decode65816Config::default();
    }
}
