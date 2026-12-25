use crate::model::{Isa, IsaDescriptor};
pub fn descriptor(isa: Isa) -> IsaDescriptor {
    match isa {
        Isa::Wdc65816 => crate::platforms::snes::isa::descriptor(),
        Isa::MipsR3000A => crate::platforms::psx::isa::descriptor(),
        Isa::Mos6507 => crate::platforms::atari2600::isa::descriptor(),
    }
}
