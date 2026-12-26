use crate::{
    error::RecompilerError,
    model::{AddressingMode as A, DecodedInstruction},
    platforms::psx::memory::psx_virtual_to_physical,
};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

fn sign16(v: u16) -> i32 {
    v as i16 as i32
}
fn decode_word(address: u32, word: u32, bytes: [u8; 4]) -> DecodedInstruction {
    let op = (word >> 26) as u8;
    let rs = ((word >> 21) & 31) as u8;
    let rt = ((word >> 16) & 31) as u8;
    let rd = ((word >> 11) & 31) as u8;
    let shamt = ((word >> 6) & 31) as u8;
    let funct = (word & 63) as u8;
    let imm = word as u16;
    let target = word & 0x03FF_FFFF;
    let mut name = "UNKNOWN";
    let mut mode = A::Unknown;
    let mut operand;
    let mut branch = false;
    let mut conditional = false;
    let mut call = false;
    let mut ret = false;
    let mut supported = false;
    match op {
        0x00 => {
            if word == 0 {
                name = "NOP";
                mode = A::Implied;
                operand = None;
                supported = true;
            } else {
                mode = A::Register;
                name = match funct {
                    0x00 => "SLL",
                    0x02 => "SRL",
                    0x03 => "SRA",
                    0x04 => "SLLV",
                    0x06 => "SRLV",
                    0x07 => "SRAV",
                    0x08 => {
                        branch = true;
                        ret = rs == 31;
                        "JR"
                    }
                    0x09 => {
                        branch = true;
                        call = true;
                        "JALR"
                    }
                    0x0C => "SYSCALL",
                    0x0D => "BREAK",
                    0x10 => "MFHI",
                    0x11 => "MTHI",
                    0x12 => "MFLO",
                    0x13 => "MTLO",
                    0x18 => "MULT",
                    0x19 => "MULTU",
                    0x1A => "DIV",
                    0x1B => "DIVU",
                    0x20 => "ADD",
                    0x21 => "ADDU",
                    0x22 => "SUB",
                    0x23 => "SUBU",
                    0x24 => "AND",
                    0x25 => "OR",
                    0x26 => "XOR",
                    0x27 => "NOR",
                    0x2A => "SLT",
                    0x2B => "SLTU",
                    _ => "RESERVED",
                };
                supported = matches!(
                    name,
                    "SLL"
                        | "SRL"
                        | "SRA"
                        | "SLLV"
                        | "SRLV"
                        | "SRAV"
                        | "ADDU"
                        | "SUBU"
                        | "AND"
                        | "OR"
                        | "XOR"
                        | "NOR"
                        | "SLT"
                        | "SLTU"
                        | "JR"
                        | "JALR"
                        | "MFHI"
                        | "MFLO"
                        | "MULT"
                        | "MULTU"
                );
                operand = None;
            }
        }
        0x01 => {
            mode = A::Relative16;
            conditional = true;
            branch = true;
            name = match rt {
                0 => "BLTZ",
                1 => "BGEZ",
                16 => {
                    call = true;
                    "BLTZAL"
                }
                17 => {
                    call = true;
                    "BGEZAL"
                }
                _ => "REGIMM_RESERVED",
            };
            supported = matches!(name, "BLTZ" | "BGEZ");
            operand = Some(
                address
                    .wrapping_add(4)
                    .wrapping_add((sign16(imm) << 2) as u32) as i64,
            );
        }
        0x02 | 0x03 => {
            mode = A::JumpRegister;
            branch = true;
            call = op == 3;
            name = if op == 2 { "J" } else { "JAL" };
            supported = true;
            operand = Some(((address.wrapping_add(4) & 0xF000_0000) | (target << 2)) as i64);
        }
        0x04..=0x07 => {
            mode = A::Relative16;
            branch = true;
            conditional = true;
            name = match op {
                4 => "BEQ",
                5 => "BNE",
                6 => "BLEZ",
                _ => "BGTZ",
            };
            supported = true;
            operand = Some(
                address
                    .wrapping_add(4)
                    .wrapping_add((sign16(imm) << 2) as u32) as i64,
            );
        }
        0x08..=0x0F => {
            mode = A::Immediate16;
            name = match op {
                8 => "ADDI",
                9 => "ADDIU",
                10 => "SLTI",
                11 => "SLTIU",
                12 => "ANDI",
                13 => "ORI",
                14 => "XORI",
                _ => "LUI",
            };
            operand = Some(if op >= 12 {
                imm as i64
            } else {
                sign16(imm) as i64
            });
            supported = matches!(
                name,
                "ADDIU" | "SLTI" | "SLTIU" | "ANDI" | "ORI" | "XORI" | "LUI"
            );
        }
        0x10 | 0x12 => {
            mode = A::Coprocessor;
            name = match (op, (word >> 21) & 31) {
                (0x10, 0) => "MFC0",
                (0x10, 4) => "MTC0",
                (0x10, 16) if funct == 0x10 => "RFE",
                (0x12, 0) => "MFC2",
                (0x12, 2) => "CFC2",
                (0x12, 4) => "MTC2",
                (0x12, 6) => "CTC2",
                (0x12, 16) => "GTE",
                _ => "COP_RESERVED",
            };
            operand = Some(word as i64);
        }
        0x20..=0x2E => {
            mode = A::Immediate16;
            name = match op {
                0x20 => "LB",
                0x21 => "LH",
                0x22 => "LWL",
                0x23 => "LW",
                0x24 => "LBU",
                0x25 => "LHU",
                0x26 => "LWR",
                0x28 => "SB",
                0x29 => "SH",
                0x2A => "SWL",
                0x2B => "SW",
                0x2E => "SWR",
                _ => "LOAD_STORE_RESERVED",
            };
            operand = Some(sign16(imm) as i64);
            supported = matches!(name, "LW" | "LBU" | "LHU" | "SB" | "SH" | "SW");
        }
        0x32 => {
            mode = A::Coprocessor;
            name = "LWC2";
            operand = Some(sign16(imm) as i64);
        }
        0x3A => {
            mode = A::Coprocessor;
            name = "SWC2";
            operand = Some(sign16(imm) as i64);
        }
        _ => {
            operand = Some(word as i64);
        }
    }

    // Codificações que reutilizam um opcode conhecido, mas violam os campos
    // reservados do MIPS I, não podem ser tratadas como branches/LUI válidos.
    let reserved_encoding = match op {
        0x01 => !matches!(rt, 0 | 1 | 16 | 17), // REGIMM
        0x06 | 0x07 => rt != 0,                 // BLEZ/BGTZ exigem rt = 0
        0x0F => rs != 0,                        // LUI exige rs = 0
        _ => false,
    };
    if reserved_encoding {
        name = "RESERVED";
        mode = A::Unknown;
        operand = Some(word as i64);
        branch = false;
        conditional = false;
        call = false;
        ret = false;
        supported = false;
    }

    let is_terminator = branch || matches!(name, "SYSCALL" | "BREAK");
    let notes = if branch {
        vec!["A transferência de controle MIPS possui delay slot: a instrução seguinte também é executada antes do destino.".into()]
    } else if !supported {
        vec!["Instrução reconhecida ou reservada, mas não suportada pelo lifting para IR.".into()]
    } else {
        Vec::new()
    };
    // Os campos rs/rt/rd/shamt são mantidos na palavra original; o backend pode redecodificá-los sem perda.
    let _ = (rs, rt, rd, shamt);
    DecodedInstruction {
        address: address as u64,
        bytes: bytes.to_vec(),
        mnemonic: name.into(),
        addressing_mode: mode,
        operand,
        length: 4,
        is_branch: branch,
        is_conditional_branch: conditional,
        is_call: call,
        is_return: ret,
        is_terminator,
        delay_slot: branch,
        supported_for_lifting: supported,
        notes,
    }
}

pub fn decode_mips_r3000a(
    bytes: &[u8],
    start_address: u32,
    max_instructions: usize,
) -> Result<Vec<DecodedInstruction>, RecompilerError> {
    if start_address & 3 != 0 {
        return Err(RecompilerError::InvalidConfiguration(format!(
            "endereço MIPS inicial 0x{start_address:08X} não alinhado a 4 bytes"
        )));
    }
    let mut result = Vec::new();
    let count = (bytes.len() / 4).min(max_instructions);
    for i in 0..count {
        let at = i * 4;
        let raw: [u8; 4] = bytes[at..at + 4].try_into().unwrap();
        let word = u32::from_le_bytes(raw);
        result.push(decode_word(
            start_address.wrapping_add(at as u32),
            word,
            raw,
        ));
    }
    if bytes.len() % 4 != 0 && count < max_instructions {
        return Err(RecompilerError::InvalidInstruction {
            address: start_address as u64 + (count * 4) as u64,
            reason: format!(
                "{} byte(s) restantes não formam uma instrução MIPS de 32 bits",
                bytes.len() % 4
            ),
        });
    }
    Ok(result)
}

/// Descobre o fluxo MIPS alcançável a partir do PC de entrada, respeitando
/// delay slots e limites da seção `text`. O resultado é ordenado por endereço.
pub fn decode_mips_reachable(
    text: &[u8],
    text_address: u32,
    entry_address: u32,
    max_code_bytes: usize,
    max_instructions: usize,
) -> Result<(Vec<DecodedInstruction>, Vec<String>), RecompilerError> {
    if entry_address & 3 != 0 || text_address & 3 != 0 {
        return Err(RecompilerError::InvalidConfiguration(
            "os endereços de text e de entrada MIPS precisam estar alinhados a 4 bytes".into(),
        ));
    }
    if max_code_bytes < 4 || max_instructions == 0 {
        return Err(RecompilerError::InvalidConfiguration(
            "os limites de descoberta MIPS precisam permitir ao menos uma instrução".into(),
        ));
    }
    let physical_base = psx_virtual_to_physical(text_address).ok_or_else(|| {
        RecompilerError::InvalidFormat("base de text fora dos aliases MIPS suportados".into())
    })?;
    let physical_entry = psx_virtual_to_physical(entry_address).ok_or_else(|| {
        RecompilerError::InvalidFormat("PC inicial fora dos aliases MIPS suportados".into())
    })?;
    let entry_offset = physical_entry
        .checked_sub(physical_base)
        .ok_or_else(|| RecompilerError::InvalidFormat("PC inicial antes da seção text".into()))?
        as usize;
    if entry_offset & 3 != 0
        || entry_offset
            .checked_add(4)
            .is_none_or(|end| end > text.len())
    {
        return Err(RecompilerError::InvalidFormat(
            "PC inicial não aponta para uma palavra completa dentro de text".into(),
        ));
    }
    let byte_instruction_budget = max_code_bytes / 4;
    let instruction_budget = byte_instruction_budget.min(max_instructions);
    let mut work = VecDeque::from([entry_address]);
    let mut queued = BTreeSet::from([entry_address]);
    let mut decoded = BTreeMap::<u32, DecodedInstruction>::new();
    let mut warnings = Vec::new();

    // Mantém o próximo PC na fila até confirmar que ainda há orçamento.
    // Assim, ao atingir o limite, a fila não fica vazia artificialmente e o
    // chamador recebe o aviso de que há código alcançável não analisado.
    while let Some(pc) = work.front().copied() {
        if decoded.contains_key(&pc) {
            work.pop_front();
            continue;
        }
        if decoded.len() >= instruction_budget {
            break;
        }
        work.pop_front();
        let Some(physical_pc) = psx_virtual_to_physical(pc) else {
            warnings.push(format!(
                "Destino dinâmico/fora dos aliases suportados: 0x{pc:08X}."
            ));
            continue;
        };
        let Some(offset) = physical_pc
            .checked_sub(physical_base)
            .map(|value| value as usize)
        else {
            warnings.push(format!(
                "Fluxo alcançável antes do segmento text: 0x{pc:08X}."
            ));
            continue;
        };
        if offset.checked_add(4).is_none_or(|end| end > text.len()) {
            warnings.push(format!(
                "Fluxo alcançável fora do segmento text: 0x{pc:08X}."
            ));
            continue;
        }
        let raw: [u8; 4] = text[offset..offset + 4]
            .try_into()
            .expect("quatro bytes validados");
        let instruction = decode_word(pc, u32::from_le_bytes(raw), raw);
        let is_branch = instruction.is_branch;
        let is_conditional = instruction.is_conditional_branch;
        let is_call = instruction.is_call;
        let is_return = instruction.is_return;
        let is_terminator = instruction.is_terminator;
        let target = instruction.operand.map(|value| value as u32);
        decoded.insert(pc, instruction);

        if is_branch {
            // O delay slot é parte obrigatória do bloco de controle, mesmo
            // quando a instrução nele não é suportada pelo lifting.
            let delay_pc = pc.wrapping_add(4);
            if !decoded.contains_key(&delay_pc) {
                if decoded.len() >= instruction_budget {
                    warnings.push(format!("Delay slot de 0x{pc:08X} excede o orçamento de código e exige runtime de referência."));
                } else if let Some(delay_physical) = psx_virtual_to_physical(delay_pc) {
                    if let Some(delay_offset) = delay_physical
                        .checked_sub(physical_base)
                        .map(|value| value as usize)
                    {
                        if delay_offset
                            .checked_add(4)
                            .is_some_and(|end| end <= text.len())
                        {
                            let delay_raw: [u8; 4] = text[delay_offset..delay_offset + 4]
                                .try_into()
                                .expect("quatro bytes validados");
                            let delay =
                                decode_word(delay_pc, u32::from_le_bytes(delay_raw), delay_raw);
                            if delay.is_branch {
                                warnings.push(format!("Branch em delay slot em 0x{delay_pc:08X}; comportamento arquitetural não definido, bloco encaminhado ao runtime de referência."));
                            }
                            decoded.insert(delay_pc, delay);
                        } else {
                            warnings.push(format!("Delay slot de 0x{pc:08X} não está disponível dentro dos limites de text."));
                        }
                    } else {
                        warnings.push(format!("Delay slot de 0x{pc:08X} está antes de text."));
                    }
                }
            }
            if let Some(destination) = target {
                if queued.insert(destination) {
                    work.push_back(destination);
                }
            } else if !is_return && !is_call {
                warnings.push(format!("Desvio indireto em 0x{pc:08X}; destino será resolvido pelo runtime de referência."));
            } else if is_call && target.is_none() {
                warnings.push(format!(
                    "Chamada indireta em 0x{pc:08X}; destino não resolvido estaticamente."
                ));
            }
            if is_conditional || is_call {
                let fallthrough = pc.wrapping_add(8);
                if queued.insert(fallthrough) {
                    work.push_back(fallthrough);
                }
            }
            continue;
        }
        if is_terminator {
            continue;
        }
        let next = pc.wrapping_add(4);
        if queued.insert(next) {
            work.push_back(next);
        }
    }

    if !work.is_empty() && decoded.len() >= instruction_budget {
        warnings.push(format!("Há caminhos alcançáveis não visitados: limite efetivo de {} instruções (max_code_bytes={}, max_instructions={}).", instruction_budget, max_code_bytes, max_instructions));
    }
    if text.len() % 4 != 0 {
        warnings.push(format!(
            "{} byte(s) finais da seção text não formam uma palavra MIPS completa.",
            text.len() % 4
        ));
    }
    warnings.sort();
    warnings.dedup();
    Ok((decoded.into_values().collect(), warnings))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn decodes_addiu_and_sign_extended_branch_target() {
        // addiu t0, zero, -1; beq t0, zero, -2 (volta ao início).
        // O destino MIPS é PC+4+(offset_sign_extendido*4).
        let bytes = [0xFF, 0xFF, 0x08, 0x24, 0xFE, 0xFF, 0x00, 0x11];
        let d = decode_mips_r3000a(&bytes, 0x80010000, 2).expect("decode");
        assert_eq!(d[0].mnemonic, "ADDIU");
        assert_eq!(d[0].operand, Some(-1));
        assert_eq!(d[1].mnemonic, "BEQ");
        assert_eq!(d[1].operand, Some(0x80010000));
        assert!(d[1].delay_slot);
    }
    #[test]
    fn recognizes_the_zero_word_as_the_nop_pseudo_instruction() {
        let decoded = decode_mips_r3000a(&[0, 0, 0, 0], 0x80010000, 1).unwrap();
        assert_eq!(decoded[0].mnemonic, "NOP");
        assert!(decoded[0].supported_for_lifting);
    }
    #[test]
    fn marks_jal_as_call_and_jr_ra_as_return() {
        let jal = 0x0C00_4000u32.to_le_bytes();
        let jr_ra = 0x03E0_0008u32.to_le_bytes();
        assert!(decode_mips_r3000a(&jal, 0x80010000, 1).unwrap()[0].is_call);
        assert!(decode_mips_r3000a(&jr_ra, 0x80010000, 1).unwrap()[0].is_return);
    }
    #[test]
    fn rejects_partial_instruction_and_misalignment() {
        assert!(decode_mips_r3000a(&[1, 2, 3], 0x1000, 1).is_err());
        assert!(decode_mips_r3000a(&[0, 0, 0, 0], 0x1001, 1).is_err());
    }
    #[test]
    fn reachable_decoder_follows_branch_delay_slots_and_stops_after_return() {
        let words = [
            0x1000_0003u32, // beq zero,zero,0x80010010
            0x2408_0001,    // delay slot: addiu t0,zero,1
            0x03E0_0008,    // jr ra
            0x0000_0000,    // delay slot: nop
            0x2409_0002,    // destino do branch: addiu t1,zero,2
            0x0000_000D,    // break
            0x240A_0003,    // dado/instrução inalcançável
        ];
        let bytes: Vec<u8> = words.into_iter().flat_map(u32::to_le_bytes).collect();
        let (decoded, warnings) =
            decode_mips_reachable(&bytes, 0x8001_0000, 0x8001_0000, 64, 32).unwrap();
        let addresses: Vec<u64> = decoded
            .iter()
            .map(|instruction| instruction.address)
            .collect();
        assert_eq!(
            addresses,
            vec![
                0x8001_0000,
                0x8001_0004,
                0x8001_0008,
                0x8001_000C,
                0x8001_0010,
                0x8001_0014
            ]
        );
        assert!(!addresses.contains(&0x8001_0018));
        assert!(warnings.is_empty(), "{warnings:?}");
    }

    #[test]
    fn reachable_decoder_respects_kseg_aliases_and_code_budget() {
        let words = [0x2408_0001u32, 0x2409_0002, 0x240A_0003];
        let bytes: Vec<u8> = words.into_iter().flat_map(u32::to_le_bytes).collect();
        let (decoded, warnings) =
            decode_mips_reachable(&bytes, 0xA001_0000, 0x8001_0000, 4, 8).unwrap();
        assert_eq!(decoded.len(), 1);
        assert!(warnings.iter().any(|warning| warning.contains("limite efetivo") || warning.contains("Delay slot")));
    }

    #[test]
    fn rejects_reserved_regimm_blez_bgtz_and_lui_encodings() {
        for word in [
            0x0402_0000_u32, // REGIMM com rt reservado
            0x1801_0001_u32, // BLEZ com rt != 0
            0x1C01_0001_u32, // BGTZ com rt != 0
            0x3C21_1234_u32, // LUI com rs != 0
        ] {
            let decoded = decode_mips_r3000a(&word.to_le_bytes(), 0x8001_0000, 1).unwrap();
            assert_eq!(decoded[0].mnemonic, "RESERVED", "word={word:08X}");
            assert_eq!(decoded[0].operand, Some(word as i64), "word={word:08X}");
            assert!(!decoded[0].is_branch, "word={word:08X}");
            assert!(!decoded[0].supported_for_lifting, "word={word:08X}");
        }
    }

    #[test]
    fn keeps_valid_lui_and_regimm_branch_decodings() {
        let words = [0x3C01_1234_u32, 0x0401_0001_u32];
        let bytes: Vec<u8> = words.into_iter().flat_map(u32::to_le_bytes).collect();
        let decoded = decode_mips_r3000a(&bytes, 0x8001_0000, 2).unwrap();
        assert_eq!(decoded[0].mnemonic, "LUI");
        assert_eq!(decoded[1].mnemonic, "BGEZ");
        assert!(decoded[1].is_branch && decoded[1].is_conditional_branch);
    }
}
