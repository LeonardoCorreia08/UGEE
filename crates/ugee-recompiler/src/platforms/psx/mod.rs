pub mod analysis;
pub mod backend;
pub mod bus;
pub mod cfg;
pub mod chd;
pub mod container;
pub mod decoder;
pub mod executable;
pub mod isa;
pub mod lift;
pub mod memory;
pub mod pbp;
pub mod recompile;

pub(crate) use analysis::analyze_psx;
pub use decoder::{decode_mips_r3000a, decode_mips_reachable};
pub use executable::{PsxExeHeader, inspect_psx_exe, psx_program_image};
pub use lift::lift_mips_r3000a;
pub use memory::{psx_memory_map, psx_virtual_to_physical};
pub(crate) use recompile::delay_slot_problem;

pub use bus::{AccessWidth, PsxBus, PsxBusError, PsxMmio};
pub use chd::{ChdImage, decompress_chd_bytes};
pub use pbp::{
    PbpArchive, PbpMember, PbpSection, PsarDiscImage, PsarExtractionSummary, PsarPayloadKind,
    extract_data_psar_from_bytes, extract_data_psar_to_writer, extract_psar_disc_image,
};
