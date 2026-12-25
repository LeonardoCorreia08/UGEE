use crate::architecture::Isa;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedInstruction { pub address: u64, pub bytes: Vec<u8>, pub mnemonic: String, pub size: u8 }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecodeError { UnsupportedIsa, TruncatedInput }

pub trait InstructionDecoder {
    fn isa(&self) -> Isa;
    fn decode_one(&self, address: u64, bytes: &[u8]) -> Result<DecodedInstruction, DecodeError>;
}
