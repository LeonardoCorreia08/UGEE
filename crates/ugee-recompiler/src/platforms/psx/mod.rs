pub mod analysis;
pub mod backend;
pub mod cfg;
pub mod container;
pub mod decoder;
pub mod executable;
pub mod isa;
pub mod lift;
pub mod memory;
pub mod recompile;

pub(crate) use analysis::analyze_psx;
pub use decoder::{decode_mips_r3000a, decode_mips_reachable};
pub use executable::{inspect_psx_exe, psx_program_image, PsxExeHeader};
pub use lift::lift_mips_r3000a;
pub use memory::{psx_memory_map, psx_virtual_to_physical};
pub(crate) use recompile::delay_slot_problem;
