pub mod analysis;
pub mod backend;
pub mod bus;
pub mod cfg;
pub mod decoder;
pub mod image;
pub mod isa;
pub mod lift;
pub mod memory;
pub mod recompile;

pub(crate) use analysis::analyze_snes;
pub use decoder::{Decode65816Config, decode_65816};
pub use image::{SnesHeader, inspect_snes_rom, snes_program_image};
pub use lift::{lift_65816, lift_65816_with_mode};
pub use memory::{snes_cpu_to_rom_offset, snes_memory_map};
pub(crate) use recompile::infer_block_modes;

pub use bus::{SnesBus, SnesBusError, SnesMmio};
