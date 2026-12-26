use crate::model::{AddressSpace, ConsoleTarget, MemoryMap, MemoryRegion};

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

pub fn psx_memory_map() -> MemoryMap {
    let regions = vec![
        region(
            "RAM principal e espelhos",
            0x00000000,
            0x007FFFFF,
            (true, true, true),
            AddressSpace::Physical,
            "2 MiB de RAM principal espelhados na janela física de 8 MiB.",
        ),
        region(
            "Scratchpad",
            0x1F800000,
            0x1F8003FF,
            (true, true, true),
            AddressSpace::Physical,
            "1 KiB de scratchpad rápido.",
        ),
        region(
            "Portas de I/O",
            0x1F801000,
            0x1F801FFF,
            (true, true, false),
            AddressSpace::Physical,
            "Registradores de DMA, timers, CD-ROM, GPU, controladores e som.",
        ),
        region(
            "Expansion 1",
            0x1F000000,
            0x1F7FFFFF,
            (true, true, false),
            AddressSpace::Physical,
            "Janela de expansão 1; dispositivo e tamanho dependem do hardware conectado.",
        ),
        region(
            "Expansion 2",
            0x1F802000,
            0x1F802FFF,
            (true, true, false),
            AddressSpace::Physical,
            "Janela de expansão 2, incluindo porta paralela em revisões compatíveis.",
        ),
        region(
            "Expansion 3",
            0x1FA00000,
            0x1FBFFFFF,
            (true, true, false),
            AddressSpace::Physical,
            "Janela de expansão 3.",
        ),
        region(
            "BIOS ROM",
            0x1FC00000,
            0x1FC7FFFF,
            (true, false, true),
            AddressSpace::Physical,
            "Janela de BIOS de 512 KiB.",
        ),
        region(
            "Cache control",
            0x1FFE0130,
            0x1FFE0133,
            (true, true, false),
            AddressSpace::Physical,
            "Registrador de controle da cache do R3000A.",
        ),
        region(
            "KUSEG mapeado diretamente",
            0x00000000,
            0x1FFFFFFF,
            (true, true, true),
            AddressSpace::Virtual,
            "Faixa KUSEG aceita pelo mapeador direto do PlayStation; não se presume TLB.",
        ),
        region(
            "KSEG0",
            0x80000000,
            0x9FFFFFFF,
            (true, true, true),
            AddressSpace::Virtual,
            "Segmento kernel cacheado, alias direto da faixa física inferior.",
        ),
        region(
            "KSEG1",
            0xA0000000,
            0xBFFFFFFF,
            (true, true, true),
            AddressSpace::Virtual,
            "Segmento kernel não cacheado, alias direto da faixa física inferior.",
        ),
        region(
            "KSEG2",
            0xC0000000,
            0xFFFFFFFF,
            (true, true, true),
            AddressSpace::Virtual,
            "Segmento superior não tratado como memória física linear pelo recompilador.",
        ),
    ];
    MemoryMap { target: ConsoleTarget::Psx, profile: "Sony PlayStation — MIPS R3000A".into(), regions,
        notes: vec!["O PlayStation não usa a tradução TLB genérica do MIPS R3000; o mapeador deste alvo resolve a RAM e os aliases KSEG0/KSEG1 diretamente.".into(),
            "A janela de RAM expõe espelhamentos físicos; o runtime deve reproduzir o espelhamento, MMIO, BIOS, scratchpad e regiões de expansão.".into(),
            "O mapa não modela timing, caches, exceções ou arbitragem de barramento.".into()] }
}

pub fn psx_virtual_to_physical(address: u32) -> Option<u32> {
    match address {
        0x0000_0000..=0x1FFF_FFFF => Some(address), // KUSEG é mapeado diretamente no PlayStation.
        0x8000_0000..=0x9FFF_FFFF => Some(address & 0x1FFF_FFFF),
        0xA000_0000..=0xBFFF_FFFF => Some(address & 0x1FFF_FFFF),
        // KSEG2 não é uma janela linear, mas o registrador de controle da
        // cache possui este endereço específico e precisa alcançar o MMIO.
        0xFFFE_0130..=0xFFFE_0133 => Some(address & 0x1FFF_FFFF),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn psx_kseg_aliases_resolve_to_physical_addresses() {
        assert_eq!(psx_virtual_to_physical(0x0001_2340), Some(0x0001_2340));
        assert_eq!(psx_virtual_to_physical(0x2000_0000), None);
        assert_eq!(psx_virtual_to_physical(0x8001_2340), Some(0x0001_2340));
        assert_eq!(psx_virtual_to_physical(0xA001_2340), Some(0x0001_2340));
        assert_eq!(psx_virtual_to_physical(0xC001_2340), None);
        assert_eq!(psx_virtual_to_physical(0xFFFE_0130), Some(0x1FFE_0130));
        assert_eq!(psx_virtual_to_physical(0xFFFE_0134), None);
    }
}
