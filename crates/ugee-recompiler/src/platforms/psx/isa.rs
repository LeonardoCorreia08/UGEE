use crate::model::{Isa, IsaDescriptor};

pub fn descriptor() -> IsaDescriptor {
    IsaDescriptor {
        isa: Isa::MipsR3000A,
        name: "MIPS R3000A (MIPS I)".into(),
        word_bits: 32,
        address_bits: 32,
        endianness: "little".into(),
        features: vec![
            "32 registradores GPR".into(),
            "delay slots de branch e jump".into(),
            "HI/LO".into(),
            "COP0 e COP2/GTE".into(),
            "loads/stores alinhados".into(),
        ],
        notes: vec![
            "O decodificador marca delay slots e não pressupõe que um branch encerre o bloco antes da instrução seguinte.".into(),
            "Instruções de coprocessador podem exigir semântica do hardware PSX e não são elevadas automaticamente para IR.".into(),
        ],
    }
}
