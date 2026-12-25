use crate::{architecture::Isa, decoder::DecodedInstruction, ir::IrFunction};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TranslationError { UnsupportedIsa(Isa), UnsupportedInstruction(String) }

pub trait IrTranslator {
    fn translate(&self, instructions: &[DecodedInstruction]) -> Result<IrFunction, TranslationError>;
}
