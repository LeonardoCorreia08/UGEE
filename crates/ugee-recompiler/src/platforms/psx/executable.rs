use crate::{
    error::RecompilerError,
    model::{ConsoleTarget, ExecutableSection, ProgramImage},
    platforms::psx::memory::psx_virtual_to_physical,
};
use sha2::{Digest, Sha256};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PsxExeHeader {
    pub initial_pc: u32,
    pub initial_gp: u32,
    pub text_address: u32,
    pub text_size: u32,
    pub data_address: u32,
    pub data_size: u32,
    pub bss_address: u32,
    pub bss_size: u32,
    /// Base inicial da pilha informado no cabeçalho PS-X EXE.
    pub stack_address: u32,
    /// Offset inicial da pilha (não é o tamanho de um segmento BSS/stack).
    pub stack_size: u32,
    pub text_offset: usize,
    pub warnings: Vec<String>,
}

impl PsxExeHeader {
    /// Retorna o SP inicial conforme base + offset declarados no cabeçalho.
    pub fn initial_stack_pointer(&self) -> Option<u32> {
        if self.stack_address == 0 && self.stack_size == 0 {
            None
        } else {
            Some(self.stack_address.wrapping_add(self.stack_size))
        }
    }
}

fn u32le(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}

pub fn inspect_psx_exe(bytes: &[u8]) -> Result<PsxExeHeader, RecompilerError> {
    if bytes.len() < 0x800 {
        return Err(RecompilerError::InvalidFormat(
            "PS-X EXE menor que o cabeçalho de 0x800 bytes".into(),
        ));
    }
    if bytes.get(0..8) != Some(b"PS-X EXE") {
        return Err(RecompilerError::InvalidFormat(
            "assinatura PS-X EXE ausente".into(),
        ));
    }
    let initial_pc = u32le(bytes, 0x10);
    let initial_gp = u32le(bytes, 0x14);
    let text_address = u32le(bytes, 0x18);
    let text_size = u32le(bytes, 0x1C);
    let data_address = u32le(bytes, 0x20);
    let data_size = u32le(bytes, 0x24);
    let bss_address = u32le(bytes, 0x28);
    let bss_size = u32le(bytes, 0x2C);
    let stack_address = u32le(bytes, 0x30);
    let stack_size = u32le(bytes, 0x34);
    let text_end = 0x800usize.checked_add(text_size as usize).ok_or_else(|| {
        RecompilerError::InvalidFormat("overflow no tamanho do segmento text".into())
    })?;
    if text_size == 0 || text_end > bytes.len() {
        return Err(RecompilerError::InvalidFormat(format!(
            "segmento text inválido: offset final 0x{text_end:X}, arquivo {} bytes",
            bytes.len()
        )));
    }
    if psx_virtual_to_physical(text_address).is_none()
        || psx_virtual_to_physical(initial_pc).is_none()
    {
        return Err(RecompilerError::InvalidFormat(
            "endereços de entrada/texto fora dos segmentos mapeados diretamente de PSX".into(),
        ));
    }
    let mut warnings = Vec::new();
    let physical_text = psx_virtual_to_physical(text_address).unwrap();
    let physical_pc = psx_virtual_to_physical(initial_pc).unwrap();
    if initial_pc < text_address || initial_pc as u64 >= text_address as u64 + text_size as u64 {
        warnings.push("PC inicial fora do intervalo do segmento text; o ponto de entrada exige análise adicional.".into());
    }
    if text_size % 4 != 0 {
        warnings.push("Tamanho de text não é múltiplo de 4; bytes finais serão preservados, mas não decodificados como instrução completa.".into());
    }
    if data_size > 0
        && bytes.len()
            < 0x800usize
                .saturating_add(text_size as usize)
                .saturating_add(data_size as usize)
    {
        warnings.push("Cabeçalho declara segmento data além do tamanho físico do arquivo; não foi criado segmento data truncado.".into());
    }
    warnings.push(format!("PC virtual 0x{initial_pc:08X} (físico 0x{physical_pc:08X}); texto virtual 0x{text_address:08X} (físico 0x{physical_text:08X})."));
    Ok(PsxExeHeader {
        initial_pc,
        initial_gp,
        text_address,
        text_size,
        data_address,
        data_size,
        bss_address,
        bss_size,
        stack_address,
        stack_size,
        text_offset: 0x800,
        warnings,
    })
}

pub fn psx_program_image(bytes: &[u8], header: &PsxExeHeader) -> ProgramImage {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let hash = hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    let mut sections = vec![ExecutableSection {
        name: "text".into(),
        file_offset: header.text_offset as u64,
        file_size: header.text_size as u64,
        virtual_address: header.text_address as u64,
        memory_size: header.text_size as u64,
        executable: true,
        writable: false,
        notes: vec!["Segmento executável declarado pelo cabeçalho PS-X EXE".into()],
    }];
    let data_offset = header.text_offset as u64 + header.text_size as u64;
    if header.data_size > 0
        && data_offset.saturating_add(header.data_size as u64) <= bytes.len() as u64
    {
        sections.push(ExecutableSection { name: "data".into(), file_offset: data_offset, file_size: header.data_size as u64,
            virtual_address: header.data_address as u64, memory_size: header.data_size as u64, executable: false, writable: true,
            notes: vec!["Segmento data considerado contíguo ao text apenas por convenção do formato PS-X EXE.".into()] });
    }
    if header.bss_size > 0 {
        sections.push(ExecutableSection {
            name: "bss".into(),
            file_offset: 0,
            file_size: 0,
            virtual_address: header.bss_address as u64,
            memory_size: header.bss_size as u64,
            executable: false,
            writable: true,
            notes: vec!["Segmento não inicializado; não possui bytes no arquivo.".into()],
        });
    }
    ProgramImage {
        target: ConsoleTarget::Psx,
        entry_point: header.initial_pc as u64,
        sections,
        warnings: header.warnings.clone(),
        source_sha256: hash,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_valid_synthetic_psx_exe() {
        let mut b = vec![0u8; 0x800 + 16];
        b[..8].copy_from_slice(b"PS-X EXE");
        b[0x10..0x14].copy_from_slice(&0x80010000u32.to_le_bytes());
        b[0x18..0x1C].copy_from_slice(&0x80010000u32.to_le_bytes());
        b[0x1C..0x20].copy_from_slice(&16u32.to_le_bytes());
        let h = inspect_psx_exe(&b).expect("PS-X EXE");
        assert_eq!(h.initial_pc, 0x80010000);
        assert_eq!(h.text_size, 16);
        assert_eq!(psx_program_image(&b, &h).sections.len(), 1);
    }
    #[test]
    fn rejects_truncated_text_payload() {
        let mut b = vec![0u8; 0x800];
        b[..8].copy_from_slice(b"PS-X EXE");
        b[0x10..0x14].copy_from_slice(&0x80010000u32.to_le_bytes());
        b[0x18..0x1C].copy_from_slice(&0x80010000u32.to_le_bytes());
        b[0x1C..0x20].copy_from_slice(&4u32.to_le_bytes());
        assert!(inspect_psx_exe(&b).is_err());
    }
    #[test]
    fn inventories_text_data_and_bss_without_misclassifying_stack_pointer_as_a_segment() {
        let mut bytes = vec![0u8; 0x800 + 0x20 + 0x10];
        bytes[..8].copy_from_slice(b"PS-X EXE");
        bytes[0x10..0x14].copy_from_slice(&0x8001_0000u32.to_le_bytes());
        bytes[0x18..0x1C].copy_from_slice(&0x8001_0000u32.to_le_bytes());
        bytes[0x1C..0x20].copy_from_slice(&0x20u32.to_le_bytes());
        bytes[0x20..0x24].copy_from_slice(&0x8002_0000u32.to_le_bytes());
        bytes[0x24..0x28].copy_from_slice(&0x10u32.to_le_bytes());
        bytes[0x28..0x2C].copy_from_slice(&0x8002_1000u32.to_le_bytes());
        bytes[0x2C..0x30].copy_from_slice(&0x40u32.to_le_bytes());
        bytes[0x30..0x34].copy_from_slice(&0x801F_FF00u32.to_le_bytes());
        bytes[0x34..0x38].copy_from_slice(&0x100u32.to_le_bytes());
        let header = inspect_psx_exe(&bytes).unwrap();
        let image = psx_program_image(&bytes, &header);
        assert!(
            image
                .sections
                .iter()
                .any(|section| section.name == "text" && section.executable)
        );
        assert!(
            image
                .sections
                .iter()
                .any(|section| section.name == "data" && section.writable)
        );
        assert!(
            image
                .sections
                .iter()
                .any(|section| section.name == "bss" && section.file_size == 0)
        );
        assert!(!image.sections.iter().any(|section| section.name == "stack"));
        assert_eq!(header.stack_address, 0x801F_FF00);
        assert_eq!(header.stack_size, 0x100);
        assert_eq!(header.initial_stack_pointer(), Some(0x8020_0000));
    }
}
