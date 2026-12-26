use crate::model::{AddressSpace, ConsoleTarget, MemoryMap, MemoryRegion};

/// Endereço efetivamente conectado ao barramento de 13 bits do 6507.
pub fn mask_6507_address(address: u16) -> u16 {
    address & 0x1FFF
}

/// Converte um endereço do PC de 16 bits em offset da ROM de cartucho fixa.
/// Retorna None quando o acesso não está na janela do cartucho.
pub fn cartridge_rom_offset(address: u16, rom_size: usize) -> Option<usize> {
    if !matches!(rom_size, 2048 | 4096) {
        return None;
    }
    let bus_address = mask_6507_address(address);
    if bus_address < 0x1000 {
        return None;
    }
    Some((bus_address as usize - 0x1000) & (rom_size - 1))
}

pub fn atari2600_memory_map() -> MemoryMap {
    let regions = vec![
        MemoryRegion {
            name: "TIA".into(),
            start: 0x0000,
            end_inclusive: 0x007F,
            readable: true,
            writable: true,
            executable: false,
            address_space: AddressSpace::Physical,
            description: "Registradores de vídeo/áudio TIA; espelhados na área não-cartucho."
                .into(),
        },
        MemoryRegion {
            name: "RIOT_RAM".into(),
            start: 0x0080,
            end_inclusive: 0x00FF,
            readable: true,
            writable: true,
            executable: false,
            address_space: AddressSpace::Physical,
            description:
                "128 bytes de RAM do 6532 RIOT; o espelhamento depende das linhas de seleção."
                    .into(),
        },
        MemoryRegion {
            name: "RIOT_IO_TIMER".into(),
            start: 0x0280,
            end_inclusive: 0x0297,
            readable: true,
            writable: true,
            executable: false,
            address_space: AddressSpace::Physical,
            description: "Portas de joystick/chaves e temporizador do RIOT 6532.".into(),
        },
        MemoryRegion {
            name: "CARTRIDGE_ROM".into(),
            start: 0x1000,
            end_inclusive: 0x1FFF,
            readable: true,
            writable: false,
            executable: true,
            address_space: AddressSpace::Physical,
            description:
                "Janela de cartucho do 6507; cartuchos fixos de 2 KiB espelham a metade superior."
                    .into(),
        },
    ];

    MemoryMap {
        target: ConsoleTarget::Atari2600,
        profile: "Atari 2600 — MOS 6507, TIA e RIOT 6532".into(),
        regions,
        notes: vec![
            "O 6507 possui barramento externo de 13 bits; endereços de PC de 16 bits são mascarados com 0x1FFF para decodificação do barramento.".into(),
            "O mapa é apresentado em endereços físicos de 13 bits; TIA, RAM RIOT e cartucho possuem espelhamentos determinados por linhas de seleção.".into(),
            "Este módulo descreve a decodificação de endereços; temporização ciclo a ciclo e efeitos dos registradores TIA/RIOT ainda pertencem ao runtime de referência.".into(),
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masks_cpu_addresses_to_the_6507_thirteen_bit_bus() {
        assert_eq!(mask_6507_address(0xF000), 0x1000);
        assert_eq!(mask_6507_address(0xFFFF), 0x1FFF);
        assert_eq!(mask_6507_address(0xD080), 0x1080);
        assert_eq!(cartridge_rom_offset(0xD000, 4096), Some(0));
        assert_eq!(cartridge_rom_offset(0xDFFF, 4096), Some(4095));
    }

    #[test]
    fn maps_enduro_reset_pc_to_first_byte_of_fixed_4k_rom() {
        assert_eq!(cartridge_rom_offset(0xF000, 4096), Some(0));
        assert_eq!(cartridge_rom_offset(0xFFFF, 4096), Some(4095));
    }

    #[test]
    fn mirrors_fixed_2k_rom_in_the_upper_cart_window() {
        assert_eq!(cartridge_rom_offset(0xF800, 2048), Some(0));
        assert_eq!(cartridge_rom_offset(0xFFFF, 2048), Some(2047));
    }

    #[test]
    fn does_not_map_tia_or_riot_as_cartridge_rom() {
        assert_eq!(cartridge_rom_offset(0x0000, 4096), None);
        assert_eq!(cartridge_rom_offset(0x0280, 4096), None);
    }
}
