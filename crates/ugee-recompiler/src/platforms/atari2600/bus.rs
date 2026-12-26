//! Barramento de 13 bits do Atari 2600. RAM RIOT e ROM fixa são resolvidas
//! localmente; TIA e portas/timer RIOT são delegados à camada de dispositivos.
use crate::platforms::atari2600::{
    cartridge::{Atari2600Cartridge, inspect_cartridge},
    memory::{cartridge_rom_offset, mask_6507_address},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Atari2600BusError {
    InvalidCartridge(String),
    UnmappedAddress { address: u16 },
    CartridgeWrite { address: u16 },
    DevicesNotConnected { address: u16 },
}
impl std::fmt::Display for Atari2600BusError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidCartridge(message) => write!(f, "cartucho Atari 2600 inválido: {message}"),
            Self::UnmappedAddress { address } => {
                write!(f, "endereço Atari 2600 não mapeado: 0x{address:04X}")
            }
            Self::CartridgeWrite { address } => {
                write!(f, "escrita na ROM do cartucho em 0x{address:04X}")
            }
            Self::DevicesNotConnected { address } => write!(
                f,
                "TIA/RIOT I/O sem dispositivo conectado em 0x{address:04X}"
            ),
        }
    }
}
impl std::error::Error for Atari2600BusError {}

/// Interface dos registradores TIA e das portas/timer do RIOT 6532.
pub trait Atari2600Devices {
    fn tia_read(&mut self, register: u8) -> Result<u8, Atari2600BusError>;
    fn tia_write(&mut self, register: u8, value: u8) -> Result<(), Atari2600BusError>;
    fn riot_io_read(&mut self, register: u8) -> Result<u8, Atari2600BusError>;
    fn riot_io_write(&mut self, register: u8, value: u8) -> Result<(), Atari2600BusError>;
}

pub struct Atari2600Bus {
    cartridge: Atari2600Cartridge,
    rom: Vec<u8>,
    riot_ram: [u8; 128],
    devices: Option<Box<dyn Atari2600Devices>>,
}

impl Atari2600Bus {
    pub fn new(rom: Vec<u8>) -> Result<Self, Atari2600BusError> {
        let cartridge = inspect_cartridge(&rom)
            .map_err(|error| Atari2600BusError::InvalidCartridge(error.to_string()))?;
        Ok(Self {
            cartridge,
            rom,
            riot_ram: [0; 128],
            devices: None,
        })
    }
    pub fn connect_devices(&mut self, devices: impl Atari2600Devices + 'static) {
        self.devices = Some(Box::new(devices));
    }
    pub fn disconnect_devices(&mut self) {
        self.devices = None;
    }
    pub fn cartridge(&self) -> &Atari2600Cartridge {
        &self.cartridge
    }
    pub fn riot_ram(&self) -> &[u8; 128] {
        &self.riot_ram
    }
    pub fn riot_ram_mut(&mut self) -> &mut [u8; 128] {
        &mut self.riot_ram
    }

    pub fn read8(&mut self, cpu_address: u16) -> Result<u8, Atari2600BusError> {
        let address = mask_6507_address(cpu_address);
        if address & 0x1000 != 0 {
            let offset = cartridge_rom_offset(address, self.rom.len())
                .ok_or(Atari2600BusError::UnmappedAddress { address })?;
            return Ok(self.rom[offset]);
        }
        match address & 0x1280 {
            0x0080 => Ok(self.riot_ram[(address & 0x007F) as usize]),
            0x0280 => self
                .devices
                .as_mut()
                .ok_or(Atari2600BusError::DevicesNotConnected { address })?
                .riot_io_read((address & 0x001F) as u8),
            _ if address & 0x1080 == 0 => self
                .devices
                .as_mut()
                .ok_or(Atari2600BusError::DevicesNotConnected { address })?
                .tia_read((address & 0x003F) as u8),
            _ => Err(Atari2600BusError::UnmappedAddress { address }),
        }
    }

    pub fn write8(&mut self, cpu_address: u16, value: u8) -> Result<(), Atari2600BusError> {
        let address = mask_6507_address(cpu_address);
        if address & 0x1000 != 0 {
            return Err(Atari2600BusError::CartridgeWrite { address });
        }
        match address & 0x1280 {
            0x0080 => {
                self.riot_ram[(address & 0x007F) as usize] = value;
                Ok(())
            }
            0x0280 => self
                .devices
                .as_mut()
                .ok_or(Atari2600BusError::DevicesNotConnected { address })?
                .riot_io_write((address & 0x001F) as u8, value),
            _ if address & 0x1080 == 0 => self
                .devices
                .as_mut()
                .ok_or(Atari2600BusError::DevicesNotConnected { address })?
                .tia_write((address & 0x003F) as u8, value),
            _ => Err(Atari2600BusError::UnmappedAddress { address }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    struct TestDevices;
    impl Atari2600Devices for TestDevices {
        fn tia_read(&mut self, register: u8) -> Result<u8, Atari2600BusError> {
            Ok(register | 0x80)
        }
        fn tia_write(&mut self, _register: u8, _value: u8) -> Result<(), Atari2600BusError> {
            Ok(())
        }
        fn riot_io_read(&mut self, register: u8) -> Result<u8, Atari2600BusError> {
            Ok(register | 0x40)
        }
        fn riot_io_write(&mut self, _register: u8, _value: u8) -> Result<(), Atari2600BusError> {
            Ok(())
        }
    }
    fn fixed_4k_rom() -> Vec<u8> {
        let mut rom = vec![0xEA; 4096];
        rom[4090..4092].copy_from_slice(&0x1D17_u16.to_le_bytes());
        rom[4092..4094].copy_from_slice(&0xF000_u16.to_le_bytes());
        rom[4094..4096].copy_from_slice(&0xF000_u16.to_le_bytes());
        rom
    }
    #[test]
    fn riot_ram_mirrors_and_cartridge_rom_is_read_only() {
        let mut bus = Atari2600Bus::new(fixed_4k_rom()).unwrap();
        bus.write8(0x0085, 0x5A).unwrap();
        assert_eq!(bus.read8(0x0185).unwrap(), 0x5A);
        assert_eq!(bus.read8(0xF000).unwrap(), 0xEA);
        assert!(matches!(
            bus.write8(0xF000, 0),
            Err(Atari2600BusError::CartridgeWrite { .. })
        ));
    }
    #[test]
    fn tia_and_riot_io_are_delegated_to_connected_devices() {
        let mut bus = Atari2600Bus::new(fixed_4k_rom()).unwrap();
        assert!(matches!(
            bus.read8(0x0005),
            Err(Atari2600BusError::DevicesNotConnected { .. })
        ));
        bus.connect_devices(TestDevices);
        assert_eq!(bus.read8(0x0005).unwrap(), 0x85);
        assert_eq!(bus.read8(0x0285).unwrap(), 0x45);
        bus.write8(0x0002, 0x3F).unwrap();
        bus.write8(0x0280, 0x07).unwrap();
    }
}
