pub mod analysis;
pub mod backend;
pub mod bus;
pub mod cartridge;
pub mod cfg;
pub mod decoder;
pub mod image;
pub mod isa;
pub mod lift;
pub mod memory;

pub(crate) use analysis::analyze_atari2600;
pub use cartridge::{Atari2600Cartridge, CartridgeMapper, inspect_cartridge};
pub use decoder::{decode_6507, decode_6507_instruction, decode_6507_reachable};
pub use image::{atari2600_program_image, inspect_atari2600_rom};
pub use isa::descriptor as atari2600_isa_descriptor;
pub use memory::{atari2600_memory_map, cartridge_rom_offset, mask_6507_address};

pub use lift::lift_6507;

pub use bus::{Atari2600Bus, Atari2600BusError, Atari2600Devices};
