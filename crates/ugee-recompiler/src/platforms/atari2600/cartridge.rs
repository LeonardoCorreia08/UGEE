use crate::error::RecompilerError;
use sha2::{Digest, Sha256};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CartridgeMapper {
    Fixed2KiB,
    Fixed4KiB,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Atari2600Cartridge {
    pub mapper: CartridgeMapper,
    pub rom_size: usize,
    /// Vetor NMI armazenado no formato herdado do 6502. O 6507 não expõe pino NMI.
    pub nmi_vector: u16,
    /// Vetor efetivamente usado para iniciar o MOS 6507 após RESET.
    pub reset_vector: u16,
    /// Vetor IRQ/BRK; interrupções externas IRQ não chegam ao 6507, mas BRK é interno.
    pub irq_vector: u16,
    pub sha256: String,
}

/// Inspeciona cartuchos sem cabeçalho de 2 KiB e 4 KiB.
/// Tamanhos maiores exigem identificação explícita do esquema de bank switching.
pub fn inspect_cartridge(bytes: &[u8]) -> Result<Atari2600Cartridge, RecompilerError> {
    let mapper = match bytes.len() {
        2048 => CartridgeMapper::Fixed2KiB,
        4096 => CartridgeMapper::Fixed4KiB,
        size => {
            return Err(RecompilerError::Unsupported(format!(
                "cartucho Atari 2600 de {size} bytes: somente cartuchos fixos de 2 KiB/4 KiB estão habilitados; esquemas de bank switching ainda precisam de identificação própria"
            )));
        }
    };

    // Os seis últimos bytes são NMI, RESET e IRQ/BRK, nesta ordem,
    // todos little-endian. O 6507 não possui entradas externas NMI/IRQ;
    // RESET é o vetor de inicialização e BRK ainda usa o vetor IRQ internamente.
    let vector_offset = bytes.len() - 6;
    let nmi_vector = u16::from_le_bytes([bytes[vector_offset], bytes[vector_offset + 1]]);
    let reset_offset = vector_offset + 2;
    let reset_vector = u16::from_le_bytes([bytes[reset_offset], bytes[reset_offset + 1]]);
    let irq_offset = vector_offset + 4;
    let irq_vector = u16::from_le_bytes([bytes[irq_offset], bytes[irq_offset + 1]]);
    let reset_bus_address = reset_vector & 0x1FFF;

    if !(0x1000..=0x1FFF).contains(&reset_bus_address) {
        return Err(RecompilerError::InvalidFormat(format!(
            "vetor RESET Atari 2600 0x{reset_vector:04X} (barramento 0x{reset_bus_address:04X}) não aponta para a janela de cartucho 0x1000..0x1FFF"
        )));
    }

    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let sha256 = hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();

    Ok(Atari2600Cartridge {
        mapper,
        rom_size: bytes.len(),
        nmi_vector,
        reset_vector,
        irq_vector,
        sha256,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inspects_enduro_sized_fixed_4k_cartridge_and_reset_vector() {
        let mut rom = vec![0xEA; 4096];
        // NMI=$1D17, RESET=$F000, IRQ/BRK=$F000 (vetores nos seis bytes finais).
        rom[4090..4092].copy_from_slice(&0x1D17u16.to_le_bytes());
        rom[4092..4094].copy_from_slice(&0xF000u16.to_le_bytes());
        rom[4094..4096].copy_from_slice(&0xF000u16.to_le_bytes());
        let info = inspect_cartridge(&rom).expect("cartucho 4 KiB");
        assert_eq!(info.mapper, CartridgeMapper::Fixed4KiB);
        assert_eq!(info.nmi_vector, 0x1D17);
        assert_eq!(info.reset_vector, 0xF000);
        assert_eq!(info.irq_vector, 0xF000);
        assert_eq!(info.rom_size, 4096);
        assert_eq!(info.sha256.len(), 64);
    }

    #[test]
    fn rejects_rom_with_reset_vector_outside_cartridge_window() {
        let mut rom = vec![0xEA; 4096];
        rom[4090..4092].copy_from_slice(&0xF000u16.to_le_bytes());
        rom[4092..4094].copy_from_slice(&0x8000u16.to_le_bytes());
        rom[4094..4096].copy_from_slice(&0xF000u16.to_le_bytes());
        assert!(inspect_cartridge(&rom).is_err());
    }

    #[test]
    fn does_not_guess_mapper_for_banked_cartridge() {
        assert!(matches!(
            inspect_cartridge(&vec![0xEA; 8192]),
            Err(RecompilerError::Unsupported(_))
        ));
    }
}

#[cfg(test)]
mod vector_layout_regression {
    use super::*;

    #[test]
    fn reads_the_reset_vector_from_offsets_minus_four_and_minus_three() {
        let mut rom = vec![0xEA; 4096];
        rom[4090..4092].copy_from_slice(&0x1234u16.to_le_bytes());
        rom[4092..4094].copy_from_slice(&0xF123u16.to_le_bytes());
        rom[4094..4096].copy_from_slice(&0x5678u16.to_le_bytes());
        let cart = inspect_cartridge(&rom).unwrap();
        assert_eq!(cart.nmi_vector, 0x1234);
        assert_eq!(cart.reset_vector, 0xF123);
        assert_eq!(cart.irq_vector, 0x5678);
    }
}
