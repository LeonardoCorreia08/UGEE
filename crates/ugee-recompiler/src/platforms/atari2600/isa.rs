use crate::model::{Isa, IsaDescriptor};

pub fn descriptor() -> IsaDescriptor {
    IsaDescriptor {
        isa: Isa::Mos6507,
        name: "MOS 6507 (6502 compatível, barramento externo de 13 bits)".into(),
        word_bits: 8,
        address_bits: 13,
        endianness: "little".into(),
        features: vec![
            "núcleo de instruções compatível com NMOS 6502".into(),
            "registradores A, X, Y, SP e P".into(),
            "barramento externo de 13 bits".into(),
            "128 bytes de RAM RIOT 6532".into(),
            "TIA para vídeo e áudio".into(),
        ],
        notes: vec![
            "O PC interno é de 16 bits; apenas 13 linhas de endereço chegam ao barramento externo.".into(),
            "O mapa de memória possui espelhamentos e acessos a TIA/RIOT com efeitos de hardware.".into(),
            "A descrição ISA não implica que o barramento analógico/digital TIA já esteja reproduzido ciclo a ciclo.".into(),
        ],
    }
}
