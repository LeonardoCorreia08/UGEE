use crate::model::{Isa, IsaDescriptor};

pub fn descriptor() -> IsaDescriptor {
    IsaDescriptor {
        isa: Isa::Wdc65816,
        name: "WDC 65816".into(),
        word_bits: 8,
        address_bits: 24,
        endianness: "little".into(),
        features: vec![
            "modos nativo e emulação".into(),
            "registradores A/X/Y configuráveis em 8/16 bits".into(),
            "endereçamento bancado de 24 bits".into(),
            "pilha no banco 00".into(),
            "instruções de movimentação de blocos".into(),
        ],
        notes: vec![
            "A largura de immediate depende dos flags M e X; o decodificador exige estado inicial configurável.".into(),
            "A execução correta também depende dos registradores de banco DBR, PBR, D e S.".into(),
        ],
    }
}
