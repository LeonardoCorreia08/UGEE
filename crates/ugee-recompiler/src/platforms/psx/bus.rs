//! Barramento físico do PlayStation: RAM espelhada, scratchpad, BIOS e MMIO.
//!
//! Os dispositivos (GPU, DMA, CD-ROM, SPU, timers e controladores) são ligados
//! pela interface `PsxMmio`; este módulo não simula seus registradores por
//! conta própria nem inventa valores para regiões ainda não conectadas.

use crate::platforms::psx::memory::psx_virtual_to_physical;

pub const PSX_RAM_SIZE: usize = 2 * 1024 * 1024;
pub const PSX_RAM_MIRROR_END: u32 = 0x0080_0000;
pub const PSX_SCRATCHPAD_START: u32 = 0x1F80_0000;
pub const PSX_SCRATCHPAD_SIZE: usize = 1024;
pub const PSX_MMIO_START: u32 = 0x1F80_1000;
pub const PSX_MMIO_END: u32 = 0x1F80_2000;
pub const PSX_BIOS_START: u32 = 0x1FC0_0000;
pub const PSX_BIOS_SIZE: usize = 512 * 1024;
pub const PSX_CACHE_CONTROL_START: u32 = 0x1FFE_0130;
pub const PSX_CACHE_CONTROL_KSEG2: u32 = 0xFFFE_0130;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccessWidth {
    Byte,
    HalfWord,
    Word,
}

impl AccessWidth {
    pub const fn bytes(self) -> usize {
        match self {
            Self::Byte => 1,
            Self::HalfWord => 2,
            Self::Word => 4,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PsxBusError {
    UnmappedAddress { address: u32, width: AccessWidth },
    ReadOnlyAddress { address: u32, width: AccessWidth },
    BiosUnavailable,
    InvalidBiosSize { actual: usize, expected: usize },
    MmioDeviceNotConnected,
    MmioDeviceError(String),
}

impl std::fmt::Display for PsxBusError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnmappedAddress { address, width } => {
                write!(f, "endereço PSX não mapeado: 0x{address:08X} ({width:?})")
            }
            Self::ReadOnlyAddress { address, width } => {
                write!(
                    f,
                    "escrita em região somente leitura: 0x{address:08X} ({width:?})"
                )
            }
            Self::BiosUnavailable => write!(f, "BIOS do PSX não foi carregada"),
            Self::InvalidBiosSize { actual, expected } => {
                write!(f, "BIOS PSX possui {actual} bytes; esperado {expected}")
            }
            Self::MmioDeviceNotConnected => write!(f, "nenhum dispositivo MMIO PSX foi conectado"),
            Self::MmioDeviceError(message) => write!(f, "falha no dispositivo MMIO PSX: {message}"),
        }
    }
}

impl std::error::Error for PsxBusError {}

/// Contrato de acesso aos registradores mapeados em 0x1F801000–0x1F801FFF.
/// Uma operação mantém a largura original para preservar efeitos colaterais.
pub trait PsxMmio {
    fn read(&mut self, address: u32, width: AccessWidth) -> Result<u32, PsxBusError>;
    fn write(&mut self, address: u32, width: AccessWidth, value: u32) -> Result<(), PsxBusError>;
}

pub struct PsxBus {
    ram: Vec<u8>,
    scratchpad: [u8; PSX_SCRATCHPAD_SIZE],
    bios: Option<Vec<u8>>,
    cache_control: u32,
    mmio: Option<Box<dyn PsxMmio>>,
}

impl Default for PsxBus {
    fn default() -> Self {
        Self {
            ram: vec![0; PSX_RAM_SIZE],
            scratchpad: [0; PSX_SCRATCHPAD_SIZE],
            bios: None,
            cache_control: 0,
            mmio: None,
        }
    }
}

impl PsxBus {
    pub fn new(bios: Option<Vec<u8>>) -> Result<Self, PsxBusError> {
        if let Some(image) = bios.as_ref() {
            if image.len() != PSX_BIOS_SIZE {
                return Err(PsxBusError::InvalidBiosSize {
                    actual: image.len(),
                    expected: PSX_BIOS_SIZE,
                });
            }
        }
        Ok(Self {
            bios,
            ..Self::default()
        })
    }

    pub fn connect_mmio(&mut self, device: impl PsxMmio + 'static) {
        self.mmio = Some(Box::new(device));
    }

    pub fn disconnect_mmio(&mut self) {
        self.mmio = None;
    }

    pub fn ram(&self) -> &[u8] {
        &self.ram
    }

    pub fn ram_mut(&mut self) -> &mut [u8] {
        &mut self.ram
    }

    pub fn scratchpad(&self) -> &[u8] {
        &self.scratchpad
    }

    pub fn scratchpad_mut(&mut self) -> &mut [u8] {
        &mut self.scratchpad
    }

    pub fn read8(&mut self, address: u32) -> Result<u8, PsxBusError> {
        Ok(self.read(address, AccessWidth::Byte)? as u8)
    }

    pub fn read16(&mut self, address: u32) -> Result<u16, PsxBusError> {
        Ok(self.read(address, AccessWidth::HalfWord)? as u16)
    }

    pub fn read32(&mut self, address: u32) -> Result<u32, PsxBusError> {
        self.read(address, AccessWidth::Word)
    }

    pub fn write8(&mut self, address: u32, value: u8) -> Result<(), PsxBusError> {
        self.write(address, AccessWidth::Byte, u32::from(value))
    }

    pub fn write16(&mut self, address: u32, value: u16) -> Result<(), PsxBusError> {
        self.write(address, AccessWidth::HalfWord, u32::from(value))
    }

    pub fn write32(&mut self, address: u32, value: u32) -> Result<(), PsxBusError> {
        self.write(address, AccessWidth::Word, value)
    }

    pub fn read(&mut self, address: u32, width: AccessWidth) -> Result<u32, PsxBusError> {
        let size = width.bytes();
        if let Some(offset) = cache_control_offset(address, size) {
            let bytes = self.cache_control.to_le_bytes();
            return Ok(read_le(&bytes[offset..offset + size]));
        }
        let physical = psx_virtual_to_physical(address)
            .ok_or(PsxBusError::UnmappedAddress { address, width })?;

        if physical < PSX_RAM_MIRROR_END
            && u64::from(physical) + size as u64 <= u64::from(PSX_RAM_MIRROR_END)
        {
            return Ok(self.read_ram(physical, size));
        }

        if physical >= PSX_SCRATCHPAD_START
            && u64::from(physical) + size as u64
                <= u64::from(PSX_SCRATCHPAD_START) + PSX_SCRATCHPAD_SIZE as u64
        {
            let offset = (physical - PSX_SCRATCHPAD_START) as usize;
            return Ok(read_le(&self.scratchpad[offset..offset + size]));
        }

        if is_mmio_or_expansion_address(physical, size) {
            return self
                .mmio
                .as_mut()
                .ok_or(PsxBusError::MmioDeviceNotConnected)?
                .read(physical, width);
        }

        if physical >= PSX_BIOS_START
            && u64::from(physical) + size as u64 <= u64::from(PSX_BIOS_START) + PSX_BIOS_SIZE as u64
        {
            let bios = self.bios.as_ref().ok_or(PsxBusError::BiosUnavailable)?;
            let offset = (physical - PSX_BIOS_START) as usize;
            return Ok(read_le(&bios[offset..offset + size]));
        }

        Err(PsxBusError::UnmappedAddress { address, width })
    }

    pub fn write(
        &mut self,
        address: u32,
        width: AccessWidth,
        value: u32,
    ) -> Result<(), PsxBusError> {
        let size = width.bytes();
        if let Some(offset) = cache_control_offset(address, size) {
            let mut bytes = self.cache_control.to_le_bytes();
            write_le(&mut bytes[offset..offset + size], value);
            self.cache_control = u32::from_le_bytes(bytes);
            return Ok(());
        }
        let physical = psx_virtual_to_physical(address)
            .ok_or(PsxBusError::UnmappedAddress { address, width })?;

        if physical < PSX_RAM_MIRROR_END
            && u64::from(physical) + size as u64 <= u64::from(PSX_RAM_MIRROR_END)
        {
            self.write_ram(physical, size, value);
            return Ok(());
        }

        if physical >= PSX_SCRATCHPAD_START
            && u64::from(physical) + size as u64
                <= u64::from(PSX_SCRATCHPAD_START) + PSX_SCRATCHPAD_SIZE as u64
        {
            let offset = (physical - PSX_SCRATCHPAD_START) as usize;
            write_le(&mut self.scratchpad[offset..offset + size], value);
            return Ok(());
        }

        if is_mmio_or_expansion_address(physical, size) {
            return self
                .mmio
                .as_mut()
                .ok_or(PsxBusError::MmioDeviceNotConnected)?
                .write(physical, width, value);
        }

        if physical >= PSX_BIOS_START
            && u64::from(physical) + size as u64 <= u64::from(PSX_BIOS_START) + PSX_BIOS_SIZE as u64
        {
            return Err(PsxBusError::ReadOnlyAddress { address, width });
        }

        Err(PsxBusError::UnmappedAddress { address, width })
    }

    fn read_ram(&self, address: u32, size: usize) -> u32 {
        let mut bytes = [0_u8; 4];
        for (index, byte) in bytes.iter_mut().take(size).enumerate() {
            let offset = (address as usize + index) & (PSX_RAM_SIZE - 1);
            *byte = self.ram[offset];
        }
        read_le(&bytes[..size])
    }

    fn write_ram(&mut self, address: u32, size: usize, value: u32) {
        let bytes = value.to_le_bytes();
        for (index, byte) in bytes.iter().take(size).enumerate() {
            let offset = (address as usize + index) & (PSX_RAM_SIZE - 1);
            self.ram[offset] = *byte;
        }
    }
}

fn is_mmio_or_expansion_address(address: u32, size: usize) -> bool {
    let Some(end) = address.checked_add(size as u32) else {
        return false;
    };
    [
        (PSX_MMIO_START, PSX_MMIO_END),
        (0x1F00_0000, 0x1F80_0000), // Expansion 1
        (0x1F80_2000, 0x1F80_3000), // Expansion 2 / porta paralela
        (0x1FA0_0000, 0x1FC0_0000), // Expansion 3
    ]
    .iter()
    .any(|(start, limit)| address >= *start && end <= *limit)
}

fn cache_control_offset(address: u32, size: usize) -> Option<usize> {
    let offset = if (PSX_CACHE_CONTROL_START..PSX_CACHE_CONTROL_START + 4).contains(&address) {
        (address - PSX_CACHE_CONTROL_START) as usize
    } else if (PSX_CACHE_CONTROL_KSEG2..PSX_CACHE_CONTROL_KSEG2 + 4).contains(&address) {
        (address - PSX_CACHE_CONTROL_KSEG2) as usize
    } else {
        return None;
    };
    (offset.checked_add(size)? <= 4).then_some(offset)
}

fn read_le(bytes: &[u8]) -> u32 {
    let mut value = 0_u32;
    for (index, byte) in bytes.iter().enumerate() {
        value |= u32::from(*byte) << (index * 8);
    }
    value
}

fn write_le(destination: &mut [u8], value: u32) {
    let bytes = value.to_le_bytes();
    destination.copy_from_slice(&bytes[..destination.len()]);
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TestMmio {
        last_write: Option<(u32, AccessWidth, u32)>,
    }

    impl PsxMmio for TestMmio {
        fn read(&mut self, address: u32, width: AccessWidth) -> Result<u32, PsxBusError> {
            Ok(address ^ width.bytes() as u32)
        }

        fn write(
            &mut self,
            address: u32,
            width: AccessWidth,
            value: u32,
        ) -> Result<(), PsxBusError> {
            self.last_write = Some((address, width, value));
            Ok(())
        }
    }

    #[test]
    fn mirrors_main_ram_across_the_physical_window_and_kseg_aliases() {
        let mut bus = PsxBus::default();
        bus.write32(0x0000_0010, 0x1234_5678).unwrap();
        assert_eq!(bus.read32(0x0020_0010).unwrap(), 0x1234_5678);
        assert_eq!(bus.read32(0x8000_0010).unwrap(), 0x1234_5678);
        assert_eq!(bus.read32(0xA000_0010).unwrap(), 0x1234_5678);
    }

    #[test]
    fn scratchpad_is_separate_from_main_ram() {
        let mut bus = PsxBus::default();
        bus.write32(PSX_SCRATCHPAD_START, 0xAABB_CCDD).unwrap();
        assert_eq!(bus.read32(PSX_SCRATCHPAD_START).unwrap(), 0xAABB_CCDD);
        assert_eq!(bus.read32(0).unwrap(), 0);
    }

    #[test]
    fn bios_is_read_only_and_requires_exact_image_size() {
        assert!(matches!(
            PsxBus::new(Some(vec![0; 16])),
            Err(PsxBusError::InvalidBiosSize { .. })
        ));
        let mut bios = vec![0; PSX_BIOS_SIZE];
        bios[..4].copy_from_slice(&0xDEAD_BEEFu32.to_le_bytes());
        let mut bus = PsxBus::new(Some(bios)).unwrap();
        assert_eq!(bus.read32(PSX_BIOS_START).unwrap(), 0xDEAD_BEEF);
        assert!(matches!(
            bus.write8(PSX_BIOS_START, 0),
            Err(PsxBusError::ReadOnlyAddress { .. })
        ));
    }

    #[test]
    fn mmio_keeps_access_width_and_reports_missing_devices() {
        let mut bus = PsxBus::default();
        assert_eq!(
            bus.read32(PSX_MMIO_START).unwrap_err(),
            PsxBusError::MmioDeviceNotConnected
        );
        bus.connect_mmio(TestMmio { last_write: None });
        assert_eq!(
            bus.read16(PSX_MMIO_START).unwrap(),
            (PSX_MMIO_START ^ 2) as u16
        );
        bus.write32(PSX_MMIO_START + 4, 0xCAFE_BABE).unwrap();
        assert_eq!(bus.read8(0x1F00_0000).unwrap(), 0x01);
        assert_eq!(bus.read8(0x1F80_2000).unwrap(), 0x01);
        assert_eq!(bus.read8(0x1FA0_0000).unwrap(), 0x01);
    }

    #[test]
    fn cache_control_register_is_reachable_through_its_kseg2_address() {
        let mut bus = PsxBus::default();
        assert_eq!(bus.read32(0xFFFE_0130).unwrap(), 0);
        bus.write32(0xFFFE_0130, 0x1234_5678).unwrap();
        assert_eq!(bus.read32(0xFFFE_0130).unwrap(), 0x1234_5678);
        assert!(matches!(
            bus.read32(0xFFFE_0134),
            Err(PsxBusError::UnmappedAddress { .. })
        ));
    }

    #[test]
    fn unmapped_and_kseg2_addresses_are_not_silently_treated_as_ram() {
        let mut bus = PsxBus::default();
        assert!(matches!(
            bus.read32(0xC000_0000),
            Err(PsxBusError::UnmappedAddress { .. })
        ));
        assert!(matches!(
            bus.read32(0x1F80_4000),
            Err(PsxBusError::UnmappedAddress { .. })
        ));
    }
}
