use crate::model::{AddressSpace, ConsoleTarget, MemoryMap, MemoryRegion, SnesMapping};

fn region(
    name: &str,
    start: u64,
    end: u64,
    rwx: (bool, bool, bool),
    space: AddressSpace,
    description: &str,
) -> MemoryRegion {
    MemoryRegion {
        name: name.into(),
        start,
        end_inclusive: end,
        readable: rwx.0,
        writable: rwx.1,
        executable: rwx.2,
        address_space: space,
        description: description.into(),
    }
}

pub fn snes_memory_map(mapping: SnesMapping, rom_bytes: u64) -> MemoryMap {
    let mut regions = Vec::with_capacity(800);
    for bank in 0u64..=0xFF {
        let base = bank << 16;
        let label = format!("banco {:02X}", bank);
        if bank == 0x7E || bank == 0x7F {
            regions.push(region(
                &format!("WRAM {label}"),
                base,
                base + 0xFFFF,
                (true, true, false),
                AddressSpace::Cpu,
                "WRAM principal de 128 KiB.",
            ));
            continue;
        }
        let system_bank = bank <= 0x3F || (0x80..=0xBF).contains(&bank);
        if system_bank {
            regions.push(region(
                &format!("WRAM espelhada {label}"),
                base,
                base + 0x1FFF,
                (true, true, false),
                AddressSpace::Cpu,
                "Espelho dos primeiros 8 KiB da WRAM.",
            ));
            regions.push(region(
                &format!("I/O {label}"),
                base + 0x2000,
                base + 0x5FFF,
                (true, true, false),
                AddressSpace::Cpu,
                "Janela de registradores de hardware e expansão.",
            ));
            let sram = match mapping {
                SnesMapping::HiRom | SnesMapping::ExHiRom => {
                    (0x20..=0x3F).contains(&bank) || (0xA0..=0xBF).contains(&bank)
                }
                _ => false,
            };
            if sram {
                regions.push(region(&format!("SRAM {label}"),base+0x6000,base+0x7FFF,(true,true,false),AddressSpace::Cpu,"Janela típica de SRAM HiROM; disponibilidade e espelhamento dependem do board."));
            } else {
                regions.push(region(
                    &format!("Expansão/open bus {label}"),
                    base + 0x6000,
                    base + 0x7FFF,
                    (true, true, false),
                    AddressSpace::Cpu,
                    "Janela de expansão, SRAM ou open bus conforme o cartucho.",
                ));
            }
            regions.push(region(
                &format!("ROM superior {label}"),
                base + 0x8000,
                base + 0xFFFF,
                (true, false, true),
                AddressSpace::Cpu,
                "Janela superior de ROM de 32 KiB.",
            ));
        } else if mapping == SnesMapping::LoRom {
            let sram = (0x70..=0x7D).contains(&bank) || (0xF0..=0xFF).contains(&bank);
            if sram {
                regions.push(region(
                    &format!("SRAM LoROM {label}"),
                    base,
                    base + 0x7FFF,
                    (true, true, false),
                    AddressSpace::Cpu,
                    "Janela típica de SRAM LoROM de 32 KiB por banco.",
                ));
            } else {
                regions.push(region(&format!("ROM espelhada {label}"),base,base+0x7FFF,(true,false,true),AddressSpace::Cpu,"Metade inferior normalmente espelha a janela ROM superior; boards com SRAM podem variar."));
            }
            regions.push(region(
                &format!("ROM LoROM {label}"),
                base + 0x8000,
                base + 0xFFFF,
                (true, false, true),
                AddressSpace::Cpu,
                "Janela superior de ROM LoROM de 32 KiB.",
            ));
        } else if matches!(mapping, SnesMapping::HiRom | SnesMapping::ExHiRom) {
            regions.push(region(
                &format!("ROM de banco completo {label}"),
                base,
                base + 0xFFFF,
                (true, false, true),
                AddressSpace::Cpu,
                "Banco integral mapeado para ROM HiROM/ExHiROM.",
            ));
        } else {
            regions.push(region(
                &format!("Banco não identificado {label}"),
                base,
                base + 0xFFFF,
                (true, true, false),
                AddressSpace::Cpu,
                "Mapa de ROM desconhecido; permissões não presumidas como executáveis.",
            ));
        }
    }
    MemoryMap { target: ConsoleTarget::Snes, profile: format!("SNES {:?} — {} KiB de ROM",mapping,rom_bytes/1024), regions,
        notes: vec!["Mapa por banco de 64 KiB, distinguindo espelhos de WRAM, I/O, SRAM, janelas ROM e áreas de expansão.".into(),
            "Os registros de I/O, coprocessadores, SRAM e open bus podem variar conforme o board do cartucho.".into(),
            "O mapeamento do barramento não representa a tradução de ROM para offset de arquivo; essa operação é validada separadamente.".into()] }
}

pub fn snes_cpu_to_rom_offset(mapping: SnesMapping, address: u32, rom_size: u64) -> Option<u64> {
    if address > 0xFF_FFFF {
        return None;
    }
    let bank = ((address >> 16) & 0xFF) as u64;
    let low = (address & 0xFFFF) as u64;
    let system_bank = bank <= 0x3F || (0x80..=0xBF).contains(&bank);
    if (0x7E..=0x7F).contains(&bank) {
        return None;
    }
    let raw = match mapping {
        SnesMapping::LoRom => {
            // Os bancos do sistema têm I/O/WRAM na metade inferior. Nos bancos
            // de cartucho, a metade inferior pode espelhar a metade ROM superior;
            // as janelas típicas de SRAM 70-7D/F0-FF são excluídas.
            let sram_bank = (0x70..=0x7D).contains(&bank) || (0xF0..=0xFF).contains(&bank);
            if system_bank && low < 0x8000 {
                return None;
            }
            if sram_bank && low < 0x8000 {
                return None;
            }
            ((bank & 0x7F) * 0x8000) + (low & 0x7FFF)
        }
        SnesMapping::HiRom => {
            if system_bank && low < 0x8000 {
                return None;
            }
            ((bank & 0x3F) * 0x10000) + low
        }
        SnesMapping::ExHiRom => {
            if system_bank {
                // ExHiROM coloca os 4 MiB superiores nas janelas de 32 KiB
                // dos bancos do sistema. A metade inferior continua reservada
                // a WRAM/I/O e não pode ser tratada como ROM.
                if low < 0x8000 {
                    return None;
                }
                0x400000 + ((bank & 0x3F) * 0x8000) + (low & 0x7FFF)
            } else {
                // Bancos 40-7D e C0-FF expõem a metade inferior do espaço
                // linear, com 64 KiB por banco.
                ((bank & 0x3F) * 0x10000) + low
            }
        }
        SnesMapping::Unknown => return None,
    };
    (raw < rom_size).then_some(raw)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn snes_lorom_mapping_checks_bounds() {
        assert_eq!(
            snes_cpu_to_rom_offset(SnesMapping::LoRom, 0x008000, 0x8000),
            Some(0)
        );
        assert_eq!(
            snes_cpu_to_rom_offset(SnesMapping::LoRom, 0x018000, 0x10000),
            Some(0x8000)
        );
        assert_eq!(
            snes_cpu_to_rom_offset(SnesMapping::LoRom, 0x7E0000, 0x8000),
            None
        );
        assert_eq!(
            snes_cpu_to_rom_offset(SnesMapping::LoRom, 0x800000, 0x8000),
            None
        );
        assert_eq!(
            snes_cpu_to_rom_offset(SnesMapping::LoRom, 0x400000, 0x400000),
            Some(0x200000)
        );
        assert_eq!(
            snes_cpu_to_rom_offset(SnesMapping::LoRom, 0x700000, 0x400000),
            None
        );
        assert_eq!(
            snes_cpu_to_rom_offset(SnesMapping::HiRom, 0x408000, 0x100000),
            Some(0x8000)
        );
        assert_eq!(
            snes_cpu_to_rom_offset(SnesMapping::ExHiRom, 0x008000, 0x800000),
            Some(0x400000)
        );
        assert_eq!(
            snes_cpu_to_rom_offset(SnesMapping::ExHiRom, 0x018000, 0x800000),
            Some(0x408000)
        );
        assert_eq!(
            snes_cpu_to_rom_offset(SnesMapping::ExHiRom, 0x808000, 0x800000),
            Some(0x400000)
        );
        assert_eq!(
            snes_cpu_to_rom_offset(SnesMapping::ExHiRom, 0x400000, 0x800000),
            Some(0)
        );
        assert_eq!(
            snes_cpu_to_rom_offset(SnesMapping::ExHiRom, 0xC00000, 0x800000),
            Some(0)
        );
        assert_eq!(
            snes_cpu_to_rom_offset(SnesMapping::ExHiRom, 0x004000, 0x800000),
            None
        );
    }
    #[test]
    fn snes_memory_map_does_not_let_broad_ranges_shadow_rom_regions() {
        let map = snes_memory_map(SnesMapping::LoRom, 0x200000);
        assert!(
            map.region_for(0x008000)
                .is_some_and(|r| r.executable && !r.writable && r.name.starts_with("ROM superior"))
        );
        assert!(
            map.region_for(0x001000).is_some_and(|r| r.writable
                && !r.executable
                && r.name.starts_with("WRAM espelhada"))
        );
        assert!(
            map.region_for(0x401000).is_some_and(|r| r.executable
                && !r.writable
                && r.name.starts_with("ROM espelhada"))
        );
        let hi = snes_memory_map(SnesMapping::HiRom, 0x400000);
        assert!(
            hi.region_for(0x400000)
                .is_some_and(|r| r.executable && !r.writable)
        );
        assert!(
            hi.region_for(0x206000)
                .is_some_and(|r| r.writable && !r.executable && r.name.starts_with("SRAM"))
        );
    }
}
