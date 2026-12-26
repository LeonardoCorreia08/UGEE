mod backend;
mod cfg;
mod cfg_core;
mod container;
mod error;
mod execution;
mod ir_builder;
mod isa;
mod link;
mod model;
mod optimize;
mod package;
mod pipeline;
pub mod platforms;
mod sections;
mod symbols;

pub use backend::{
    CONTEXT_BUS_READ_CALLBACK_OFFSET, CONTEXT_BUS_USERDATA_OFFSET,
    CONTEXT_BUS_WRITE_CALLBACK_OFFSET, CONTEXT_MEMORY_LENGTH_OFFSET, CONTEXT_MEMORY_POINTER_OFFSET,
    CONTEXT_REGISTER_COUNT, CONTEXT_REGISTERS_OFFSET, CONTEXT_SIZE, HostAbi, NativeCode,
    generate_x86_64,
};
pub use cfg::{build_control_flow, build_control_flow_for_target, summarize_control_flow};
pub use container::{
    ContainerKind, ContainerReport, ContainerTrack, IsoFileEntry, detect_target_from_files,
    extract_psx_boot_executable, extract_psx_boot_executable_from_bytes,
    extract_psx_boot_executable_from_cue, inspect_container, inspect_container_bytes,
};
pub use error::RecompilerError;
pub use isa::descriptor as isa_descriptor;
pub use link::{
    AppliedRelocation, BlockLink, BlockLinkKind, BlockLinkResolution, LinkReport, Relocation,
    RelocationKind, apply_relocations, resolve_control_flow_links,
};
pub use model::{
    AddressSpace, AddressingMode, AnalysisReport, BasicBlock, ConsoleTarget, ControlFlowSummary,
    DecodedInstruction, ExecutableSection, IrFunction, IrOp, IrType, IrValue, Isa, IsaDescriptor,
    MemoryMap, MemoryRegion, ProgramImage, SnesMapping, Symbol,
};
pub use optimize::{OptimizationStats, optimize_ir, validate_ir};
pub use package::{
    FallbackBlock, PackageInput, PackageManifest, PackageValidationReport, PackagedBlock,
    validate_package_directory, write_package,
};
pub use pipeline::{
    AnalysisOptions, RecompileOptions, RecompileSummary, analyze_bytes, analyze_file,
    recompile_file,
};
pub use platforms::atari2600::lift_6507;
pub use platforms::atari2600::{
    Atari2600Cartridge, CartridgeMapper, atari2600_isa_descriptor, atari2600_memory_map,
    cartridge_rom_offset, decode_6507, decode_6507_instruction, decode_6507_reachable,
    inspect_atari2600_rom, inspect_cartridge, mask_6507_address,
};
pub use platforms::psx::lift_mips_r3000a;
pub use platforms::psx::{PsxExeHeader, inspect_psx_exe, psx_program_image};
pub use platforms::psx::{decode_mips_r3000a, decode_mips_reachable};
pub use platforms::psx::{psx_memory_map, psx_virtual_to_physical};
pub use platforms::snes::{Decode65816Config, decode_65816};
pub use platforms::snes::{SnesHeader, inspect_snes_rom, snes_program_image};
pub use platforms::snes::{lift_65816, lift_65816_with_mode};
pub use platforms::snes::{snes_cpu_to_rom_offset, snes_memory_map};
pub use sections::{
    SectionAnalysisReport, SectionDiagnostic, SectionDiagnosticSeverity, analyze_sections,
};
pub use symbols::{discover_symbols, discover_symbols_for_image};

pub use execution::{
    DispatchOutcome, NativeBlock, NativeContextHandle, NativeExecutionContext, NativeMemoryBus,
    NativeProgram, NativeRunOutcome, ReferenceStepAction,
};

pub use platforms::atari2600::{Atari2600Bus, Atari2600BusError, Atari2600Devices};
pub use platforms::psx::{
    AccessWidth, ChdImage, PbpArchive, PbpMember, PbpSection, PsarDiscImage, PsarExtractionSummary,
    PsarPayloadKind, PsxBus, PsxBusError, PsxMmio, decompress_chd_bytes,
    extract_data_psar_from_bytes, extract_data_psar_to_writer, extract_psar_disc_image,
};
pub use platforms::snes::{SnesBus, SnesBusError, SnesMmio};
