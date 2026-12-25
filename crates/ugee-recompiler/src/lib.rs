mod backend;
mod cfg;
mod cfg_core;
mod container;
mod error;
mod isa;
mod ir_builder;
mod link;
mod model;
mod optimize;
mod package;
mod pipeline;
mod sections;
pub mod platforms;
mod symbols;

pub use backend::{generate_x86_64,HostAbi,NativeCode,CONTEXT_MEMORY_LENGTH_OFFSET,CONTEXT_MEMORY_POINTER_OFFSET,CONTEXT_REGISTER_COUNT,CONTEXT_REGISTERS_OFFSET};
pub use cfg::{build_control_flow,build_control_flow_for_target,summarize_control_flow};
pub use container::{detect_target_from_files,extract_psx_boot_executable,extract_psx_boot_executable_from_bytes,extract_psx_boot_executable_from_cue,inspect_container,inspect_container_bytes,ContainerKind,ContainerReport,ContainerTrack,IsoFileEntry};
pub use platforms::snes::{decode_65816,Decode65816Config};
pub use platforms::psx::{decode_mips_r3000a,decode_mips_reachable};
pub use platforms::atari2600::{
    atari2600_isa_descriptor, atari2600_memory_map, decode_6507, decode_6507_instruction,
    decode_6507_reachable, inspect_atari2600_rom, inspect_cartridge, cartridge_rom_offset,
    mask_6507_address, Atari2600Cartridge, CartridgeMapper,
};
pub use error::RecompilerError;
pub use isa::descriptor as isa_descriptor;
pub use platforms::snes::{lift_65816,lift_65816_with_mode};
pub use platforms::psx::lift_mips_r3000a;
pub use platforms::atari2600::lift_6507;
pub use link::{apply_relocations,AppliedRelocation,LinkReport,Relocation,RelocationKind};
pub use platforms::snes::{snes_cpu_to_rom_offset,snes_memory_map};
pub use platforms::psx::{psx_memory_map,psx_virtual_to_physical};
pub use model::{AddressSpace,AddressingMode,AnalysisReport,BasicBlock,ConsoleTarget,ControlFlowSummary,DecodedInstruction,ExecutableSection,Isa,IsaDescriptor,IrFunction,IrOp,IrType,IrValue,MemoryMap,MemoryRegion,ProgramImage,SnesMapping,Symbol};
pub use optimize::{optimize_ir,validate_ir,OptimizationStats};
pub use package::{validate_package_directory,write_package,FallbackBlock,PackageInput,PackageManifest,PackageValidationReport,PackagedBlock};
pub use pipeline::{analyze_bytes,analyze_file,recompile_file,AnalysisOptions,RecompileOptions,RecompileSummary};
pub use platforms::psx::{inspect_psx_exe,psx_program_image,PsxExeHeader};
pub use platforms::snes::{inspect_snes_rom,snes_program_image,SnesHeader};
pub use symbols::{discover_symbols, discover_symbols_for_image};
pub use sections::{analyze_sections, SectionAnalysisReport, SectionDiagnostic, SectionDiagnosticSeverity};
