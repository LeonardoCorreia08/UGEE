//! Barramento de memória SNES. WRAM, SRAM e ROM são resolvidas localmente;
//! PPU/APU, DMA, timers e controladores são encaminhados à camada MMIO.
use crate::{model::SnesMapping, platforms::snes::memory::snes_cpu_to_rom_offset};

pub const SNES_ADDRESS_MASK: u32 = 0x00FF_FFFF;
pub const SNES_WRAM_SIZE: usize = 128 * 1024;
pub const SNES_MAX_SRAM_SIZE: usize = 8 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SnesBusError {
    EmptyRom,
    SramTooLarge { actual: usize, maximum: usize },
    UnmappedAddress { address: u32 },
    ReadOnlyAddress { address: u32 },
    MmioDeviceNotConnected { address: u32 },
    MmioDeviceError(String),
}

impl std::fmt::Display for SnesBusError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::EmptyRom => write!(f, "imagem ROM do SNES vazia"),
            Self::SramTooLarge { actual, maximum } => {
                write!(f, "SRAM com {actual} bytes excede o limite {maximum}")
            }
            Self::UnmappedAddress { address } => write!(
                f,
                "endereço SNES não mapeado: 0x{:06X}",
                address & SNES_ADDRESS_MASK
            ),
            Self::ReadOnlyAddress { address } => write!(
                f,
                "escrita em ROM SNES: 0x{:06X}",
                address & SNES_ADDRESS_MASK
            ),
            Self::MmioDeviceNotConnected { address } => write!(
                f,
                "MMIO SNES sem dispositivo em 0x{:06X}",
                address & SNES_ADDRESS_MASK
            ),
            Self::MmioDeviceError(message) => write!(f, "falha MMIO SNES: {message}"),
        }
    }
}
impl std::error::Error for SnesBusError {}

pub trait SnesMmio {
    fn read8(&mut self, address: u32) -> Result<u8, SnesBusError>;
    fn write8(&mut self, address: u32, value: u8) -> Result<(), SnesBusError>;
}

pub struct SnesBus {
    mapping: SnesMapping,
    rom: Vec<u8>,
    wram: Vec<u8>,
    sram: Vec<u8>,
    mmio: Option<Box<dyn SnesMmio>>,
}

impl SnesBus {
    pub fn new(mapping: SnesMapping, rom: Vec<u8>, sram_size: usize) -> Result<Self, SnesBusError> {
        if rom.is_empty() {
            return Err(SnesBusError::EmptyRom);
        }
        if sram_size > SNES_MAX_SRAM_SIZE {
            return Err(SnesBusError::SramTooLarge {
                actual: sram_size,
                maximum: SNES_MAX_SRAM_SIZE,
            });
        }
        Ok(Self {
            mapping,
            rom,
            wram: vec![0; SNES_WRAM_SIZE],
            sram: vec![0; sram_size],
            mmio: None,
        })
    }

    pub fn connect_mmio(&mut self, device: impl SnesMmio + 'static) {
        self.mmio = Some(Box::new(device));
    }
    pub fn disconnect_mmio(&mut self) {
        self.mmio = None;
    }
    pub fn wram(&self) -> &[u8] {
        &self.wram
    }
    pub fn wram_mut(&mut self) -> &mut [u8] {
        &mut self.wram
    }
    pub fn sram(&self) -> &[u8] {
        &self.sram
    }
    pub fn sram_mut(&mut self) -> &mut [u8] {
        &mut self.sram
    }

    pub fn read8(&mut self, address: u32) -> Result<u8, SnesBusError> {
        let address = address & SNES_ADDRESS_MASK;
        let bank = address >> 16;
        let offset = address & 0xFFFF;
        if (0x7E..=0x7F).contains(&bank) {
            return Ok(self.wram[((bank - 0x7E) as usize * 0x1_0000) + offset as usize]);
        }
        if is_system_bank(bank) && offset < 0x2000 {
            return Ok(self.wram[(offset as usize) & 0x1FFF]);
        }
        if is_io_window(bank, offset) {
            return self
                .mmio
                .as_mut()
                .ok_or(SnesBusError::MmioDeviceNotConnected { address })?
                .read8(address);
        }
        if let Some(index) = self.sram_offset(bank, offset) {
            return Ok(self.sram[index]);
        }
        if let Some(index) = snes_cpu_to_rom_offset(self.mapping, address, self.rom.len() as u64) {
            return Ok(self.rom[index as usize]);
        }
        Err(SnesBusError::UnmappedAddress { address })
    }

    pub fn write8(&mut self, address: u32, value: u8) -> Result<(), SnesBusError> {
        let address = address & SNES_ADDRESS_MASK;
        let bank = address >> 16;
        let offset = address & 0xFFFF;
        if (0x7E..=0x7F).contains(&bank) {
            self.wram[((bank - 0x7E) as usize * 0x1_0000) + offset as usize] = value;
            return Ok(());
        }
        if is_system_bank(bank) && offset < 0x2000 {
            self.wram[(offset as usize) & 0x1FFF] = value;
            return Ok(());
        }
        if is_io_window(bank, offset) {
            return self
                .mmio
                .as_mut()
                .ok_or(SnesBusError::MmioDeviceNotConnected { address })?
                .write8(address, value);
        }
        if let Some(index) = self.sram_offset(bank, offset) {
            self.sram[index] = value;
            return Ok(());
        }
        if snes_cpu_to_rom_offset(self.mapping, address, self.rom.len() as u64).is_some() {
            return Err(SnesBusError::ReadOnlyAddress { address });
        }
        Err(SnesBusError::UnmappedAddress { address })
    }

    pub fn read16(&mut self, address: u32) -> Result<u16, SnesBusError> {
        let lo = u16::from(self.read8(address)?);
        let hi = u16::from(self.read8(address.wrapping_add(1) & SNES_ADDRESS_MASK)?);
        Ok(lo | (hi << 8))
    }
    pub fn write16(&mut self, address: u32, value: u16) -> Result<(), SnesBusError> {
        self.write8(address, value as u8)?;
        self.write8(
            address.wrapping_add(1) & SNES_ADDRESS_MASK,
            (value >> 8) as u8,
        )
    }

    fn sram_offset(&self, bank: u32, offset: u32) -> Option<usize> {
        if self.sram.is_empty() {
            return None;
        }
        let raw = match self.mapping {
            SnesMapping::LoRom
                if ((0x70..=0x7D).contains(&bank) || (0xF0..=0xFF).contains(&bank))
                    && offset < 0x8000 =>
            {
                let bank_index = if bank >= 0xF0 {
                    bank - 0xF0
                } else {
                    bank - 0x70
                };
                u64::from(bank_index) * 0x8000 + u64::from(offset)
            }
            SnesMapping::HiRom | SnesMapping::ExHiRom
                if ((0x20..=0x3F).contains(&bank) || (0xA0..=0xBF).contains(&bank))
                    && (0x6000..0x8000).contains(&offset) =>
            {
                u64::from(bank & 0x1F) * 0x2000 + u64::from(offset - 0x6000)
            }
            _ => return None,
        };
        Some((raw % self.sram.len() as u64) as usize)
    }
}

fn is_system_bank(bank: u32) -> bool {
    bank <= 0x3F || (0x80..=0xBF).contains(&bank)
}
fn is_io_window(bank: u32, offset: u32) -> bool {
    is_system_bank(bank) && (0x2000..0x6000).contains(&offset)
}

#[cfg(test)]
mod tests {
    use super::*;
    struct TestMmio;
    impl SnesMmio for TestMmio {
        fn read8(&mut self, address: u32) -> Result<u8, SnesBusError> {
            Ok(address as u8)
        }
        fn write8(&mut self, _address: u32, _value: u8) -> Result<(), SnesBusError> {
            Ok(())
        }
    }

    #[test]
    fn wram_system_mirror_and_bank_7e_are_distinct() {
        let mut bus = SnesBus::new(SnesMapping::LoRom, vec![0xEA; 0x8000], 0).unwrap();
        bus.write8(0x0000_1234, 0x56).unwrap();
        assert_eq!(bus.read8(0x8000_1234).unwrap(), 0x56);
        // O barramento SNES possui 24 bits: banco 7E/7F + offset de 16 bits.
        bus.write8(0x007E_2345, 0xA5).unwrap();
        assert_eq!(bus.read8(0x007E_2345).unwrap(), 0xA5);
        assert_eq!(bus.read8(0x007F_2345).unwrap(), 0);
    }

    #[test]
    fn rom_is_read_only_and_mmio_is_explicitly_connected() {
        let mut bus = SnesBus::new(SnesMapping::LoRom, vec![0xA9; 0x8000], 0).unwrap();
        assert_eq!(bus.read8(0x008000).unwrap(), 0xA9);
        assert!(matches!(
            bus.write8(0x008000, 0),
            Err(SnesBusError::ReadOnlyAddress { .. })
        ));
        assert!(matches!(
            bus.read8(0x002015),
            Err(SnesBusError::MmioDeviceNotConnected { .. })
        ));
        bus.connect_mmio(TestMmio);
        assert_eq!(bus.read8(0x002015).unwrap(), 0x15);
        bus.write8(0x002016, 0x44).unwrap();
    }

    #[test]
    fn lorom_sram_is_separate_from_rom() {
        let mut bus = SnesBus::new(SnesMapping::LoRom, vec![0xEA; 0x8000], 0x8000).unwrap();
        bus.write8(0x700012, 0x99).unwrap();
        assert_eq!(bus.read8(0x700012).unwrap(), 0x99);
    }
}
