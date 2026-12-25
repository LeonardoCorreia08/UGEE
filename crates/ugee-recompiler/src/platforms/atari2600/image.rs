use crate::{
    error::RecompilerError,
    model::{ConsoleTarget, ExecutableSection, ProgramImage},
    platforms::atari2600::cartridge::{inspect_cartridge, Atari2600Cartridge, CartridgeMapper},
};

pub fn atari2600_program_image(
    bytes: &[u8],
    cartridge: &Atari2600Cartridge,
) -> ProgramImage {
    // A janela de cartucho do barramento é sempre $1000-$1FFF ($F000-$FFFF
    // no espaço lógico do PC). Cartuchos de 2 KiB aparecem espelhados duas vezes.
    let rom_base = ((cartridge.reset_vector as u64) & 0xE000) | 0x1000;
    let bus_window_size = 0x1000u64;
    ProgramImage {
        target: ConsoleTarget::Atari2600,
        entry_point: cartridge.reset_vector as u64,
        sections: vec![ExecutableSection {
            name: "cartridge_rom".into(),
            file_offset: 0,
            file_size: bytes.len() as u64,
            virtual_address: rom_base,
            memory_size: bus_window_size,
            executable: true,
            writable: false,
            notes: vec![
                format!("Cartucho fixo {:?}, janela lógica 0x{rom_base:04X}..0xFFFF.", cartridge.mapper),
                if cartridge.mapper == CartridgeMapper::Fixed2KiB { "Os 2 KiB são espelhados duas vezes na janela física de 4 KiB.".into() } else { "Os 4 KiB ocupam integralmente a janela do cartucho.".into() },
                "Offset de arquivo permanece distinto do endereço lógico de CPU; o barramento externo usa apenas 13 bits.".into(),
            ],
        }],
        warnings: Vec::new(),
        source_sha256: cartridge.sha256.clone(),
    }
}

pub fn inspect_atari2600_rom(bytes: &[u8]) -> Result<Atari2600Cartridge, RecompilerError> {
    inspect_cartridge(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_enduro_style_4k_rom_into_f000_window() {
        let mut rom = vec![0xEA; 4096];
        rom[4090..4092].copy_from_slice(&0xF000u16.to_le_bytes());
        rom[4092..4094].copy_from_slice(&0xF000u16.to_le_bytes());
        rom[4094..4096].copy_from_slice(&0xF000u16.to_le_bytes());
        let cart = inspect_atari2600_rom(&rom).unwrap();
        let image = atari2600_program_image(&rom, &cart);
        assert_eq!(image.target, ConsoleTarget::Atari2600);
        assert_eq!(image.entry_point, 0xF000);
        assert_eq!(image.sections[0].virtual_address, 0xF000);
        assert_eq!(image.sections[0].file_offset, 0);
        assert_eq!(image.sections[0].file_size, 4096);
        assert_eq!(image.sections[0].memory_size, 4096);
    }

    #[test]
    fn preserves_high_address_alias_when_the_6507_bus_masks_upper_bits() {
        let mut rom = vec![0xEA; 4096];
        rom[4090..4092].copy_from_slice(&0xD000u16.to_le_bytes());
        rom[4092..4094].copy_from_slice(&0xD000u16.to_le_bytes());
        rom[4094..4096].copy_from_slice(&0xD000u16.to_le_bytes());
        let cart = inspect_atari2600_rom(&rom).unwrap();
        let image = atari2600_program_image(&rom, &cart);
        assert_eq!(image.entry_point, 0xD000);
        assert_eq!(image.sections[0].virtual_address, 0xD000);
    }
}

#[cfg(test)]
mod mirrored_2k_window_tests {
    use super::*;

    #[test]
    fn represents_the_full_cpu_window_for_a_mirrored_2k_cartridge() {
        let mut rom = vec![0xEA; 2048];
        rom[2042..2044].copy_from_slice(&0xF800u16.to_le_bytes());
        rom[2044..2046].copy_from_slice(&0xF800u16.to_le_bytes());
        rom[2046..2048].copy_from_slice(&0xF800u16.to_le_bytes());
        let cart = inspect_atari2600_rom(&rom).unwrap();
        let image = atari2600_program_image(&rom, &cart);
        assert_eq!(image.sections[0].virtual_address, 0xF000);
        assert_eq!(image.sections[0].file_size, 2048);
        assert_eq!(image.sections[0].memory_size, 4096);
    }
}
