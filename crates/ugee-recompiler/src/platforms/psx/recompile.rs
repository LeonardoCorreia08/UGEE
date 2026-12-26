use crate::model::DecodedInstruction;

pub(crate) fn delay_slot_problem(selected: &[DecodedInstruction]) -> Option<String> {
    for (index, instruction) in selected.iter().enumerate() {
        if !instruction.delay_slot {
            continue;
        }
        let Some(delay) = selected.get(index + 1) else {
            return Some(format!(
                "{} em 0x{:08X} não possui a instrução obrigatória de delay slot no recorte analisado",
                instruction.mnemonic, instruction.address
            ));
        };
        if delay.address != instruction.address.wrapping_add(4) || delay.delay_slot {
            return Some(format!(
                "delay slot de {} em 0x{:08X} é inválido ou contém outra transferência de controle",
                instruction.mnemonic, instruction.address
            ));
        }
    }
    None
}
