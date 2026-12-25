pub mod analysis;
pub mod backend;
pub mod cfg;
pub mod decoder;
pub mod image;
pub mod isa;
pub mod lift;
pub mod memory;
pub mod recompile;

pub(crate) use analysis::analyze_snes;
pub use decoder::{decode_65816, Decode65816Config};
pub use image::{inspect_snes_rom, snes_program_image, SnesHeader};
pub use lift::{lift_65816, lift_65816_with_mode};
pub use memory::{snes_cpu_to_rom_offset, snes_memory_map};
pub(crate) use recompile::infer_block_modes;
