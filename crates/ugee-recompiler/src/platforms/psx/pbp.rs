//! Leitura segura do contêiner PBP e extração bruta do membro DATA.PSAR.
//!
//! Este módulo valida o cabeçalho PBP, extrai DATA.PSAR e reconstrói imagens
//! PS1 não protegidas em blocos de 16 setores raw (2352 bytes por setor).
//! Conteúdo protegido por PGD/AMCTRL é identificado e recusado explicitamente.

use crate::error::RecompilerError;
use std::io::Write;

use flate2::{Decompress, FlushDecompress, Status};

pub const PBP_HEADER_SIZE: usize = 0x28;
pub const PSAR_DISC_TABLE_OFFSET: usize = 0x200;
pub const PSAR_DISC_HEADER_SIZE: usize = 0x400;
pub const PSAR_BLOCK_TABLE_OFFSET: usize = 0x4000;
pub const PSAR_MAX_BLOCKS: usize = 0x7E00;
pub const PSAR_BLOCK_SIZE: usize = 16 * 2352;
pub const PSAR_DATA_OFFSET: usize = 0x100000;
pub const PSAR_BLOCK_ENTRY_SIZE: usize = 32;
const PSAR_PGD_MAGIC: u32 = 0x4447_5000; // bytes "\0PGD"
const PBP_SIGNATURE: &[u8; 4] = b"\0PBP";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PbpMember {
    ParamSfo,
    Icon0Png,
    Icon1Pmf,
    Pic0Png,
    Pic1Png,
    Snd0At3,
    DataPsp,
    DataPsar,
}

impl PbpMember {
    pub const ALL: [Self; 8] = [
        Self::ParamSfo,
        Self::Icon0Png,
        Self::Icon1Pmf,
        Self::Pic0Png,
        Self::Pic1Png,
        Self::Snd0At3,
        Self::DataPsp,
        Self::DataPsar,
    ];

    pub const fn index(self) -> usize {
        match self {
            Self::ParamSfo => 0,
            Self::Icon0Png => 1,
            Self::Icon1Pmf => 2,
            Self::Pic0Png => 3,
            Self::Pic1Png => 4,
            Self::Snd0At3 => 5,
            Self::DataPsp => 6,
            Self::DataPsar => 7,
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::ParamSfo => "PARAM.SFO",
            Self::Icon0Png => "ICON0.PNG",
            Self::Icon1Pmf => "ICON1.PMF",
            Self::Pic0Png => "PIC0.PNG",
            Self::Pic1Png => "PIC1.PNG",
            Self::Snd0At3 => "SND0.AT3",
            Self::DataPsp => "DATA.PSP",
            Self::DataPsar => "DATA.PSAR",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PbpSection {
    pub member: PbpMember,
    pub offset: u64,
    pub size: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PbpArchive {
    pub version: u32,
    pub sections: Vec<PbpSection>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PsarPayloadKind {
    /// Imagem de disco no formato PSISOIMG.
    PsIsoImage,
    /// Contêiner de título/múltiplos discos PSTITLEIMG.
    PsTitleImage,
    /// Imagem NPUMDIMG, normalmente protegida por estrutura PGD.
    NpUmImage,
    /// PSAR genérico, como arquivos de atualização de firmware.
    PsarArchive,
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PsarExtractionSummary {
    pub size_bytes: u64,
    pub payload_kind: PsarPayloadKind,
}

impl PbpArchive {
    /// Valida o cabeçalho e a tabela de oito offsets de um PBP.
    /// Offsets iguais são permitidos e representam membros vazios.
    pub fn parse(bytes: &[u8]) -> Result<Self, RecompilerError> {
        if bytes.len() < PBP_HEADER_SIZE {
            return Err(RecompilerError::InvalidFormat(
                "PBP menor que o cabeçalho obrigatório de 0x28 bytes".into(),
            ));
        }
        if bytes.get(..4) != Some(PBP_SIGNATURE.as_slice()) {
            return Err(RecompilerError::InvalidFormat(
                "assinatura PBP ausente".into(),
            ));
        }

        let version = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
        let file_len = bytes.len() as u64;
        let mut offsets = [0_u64; 8];
        for (index, offset) in offsets.iter_mut().enumerate() {
            let start = 8 + index * 4;
            *offset = u32::from_le_bytes(bytes[start..start + 4].try_into().unwrap()) as u64;
        }

        if offsets
            .iter()
            .any(|offset| *offset < PBP_HEADER_SIZE as u64 || *offset > file_len)
        {
            return Err(RecompilerError::InvalidFormat(
                "tabela PBP contém offset fora dos limites do arquivo".into(),
            ));
        }
        if offsets.windows(2).any(|pair| pair[0] > pair[1]) {
            return Err(RecompilerError::InvalidFormat(
                "tabela PBP contém offsets fora de ordem".into(),
            ));
        }

        let sections = PbpMember::ALL
            .iter()
            .enumerate()
            .map(|(index, member)| {
                let start = offsets[index];
                let end = offsets.get(index + 1).copied().unwrap_or(file_len);
                PbpSection {
                    member: *member,
                    offset: start,
                    size: end - start,
                }
            })
            .collect();

        Ok(Self { version, sections })
    }

    pub fn section<'a>(
        &self,
        bytes: &'a [u8],
        member: PbpMember,
    ) -> Result<&'a [u8], RecompilerError> {
        let section = self
            .sections
            .get(member.index())
            .ok_or_else(|| RecompilerError::InvalidFormat("membro PBP ausente".into()))?;
        let start = usize::try_from(section.offset).map_err(|_| {
            RecompilerError::InvalidFormat("offset PBP não cabe no espaço de endereçamento".into())
        })?;
        let size = usize::try_from(section.size).map_err(|_| {
            RecompilerError::InvalidFormat(
                "tamanho de membro PBP não cabe no espaço de endereçamento".into(),
            )
        })?;
        let end = start.checked_add(size).ok_or_else(|| {
            RecompilerError::InvalidFormat("limites do membro PBP excedem o espaço numérico".into())
        })?;
        bytes.get(start..end).ok_or_else(|| {
            RecompilerError::InvalidFormat(format!(
                "membro {} aponta para fora do PBP fornecido",
                member.name()
            ))
        })
    }

    pub fn data_psar<'a>(&self, bytes: &'a [u8]) -> Result<&'a [u8], RecompilerError> {
        self.section(bytes, PbpMember::DataPsar)
    }

    pub fn psar_payload_kind(&self, bytes: &[u8]) -> Result<PsarPayloadKind, RecompilerError> {
        let payload = self.data_psar(bytes)?;
        Ok(classify_psar_payload(payload))
    }
}

/// Extrai DATA.PSAR sem transformações e sem alterar os demais membros.
/// O slice retornado referencia o PBP original, evitando cópia em memória.
pub fn extract_data_psar_from_bytes(bytes: &[u8]) -> Result<&[u8], RecompilerError> {
    let archive = PbpArchive::parse(bytes)?;
    let payload = archive.data_psar(bytes)?;
    if payload.is_empty() {
        return Err(RecompilerError::InvalidFormat(
            "o PBP não contém um membro DATA.PSAR".into(),
        ));
    }
    Ok(payload)
}

/// Copia o membro DATA.PSAR bruto para um destino escolhido pelo chamador.
/// A extração não descriptografa PGD/AMCTRL nem descomprime imagens PS1.
pub fn extract_data_psar_to_writer<W: Write>(
    bytes: &[u8],
    destination: &mut W,
) -> Result<PsarExtractionSummary, RecompilerError> {
    let archive = PbpArchive::parse(bytes)?;
    let payload = archive.data_psar(bytes)?;
    if payload.is_empty() {
        return Err(RecompilerError::InvalidFormat(
            "o PBP não contém um membro DATA.PSAR".into(),
        ));
    }
    let payload_kind = classify_psar_payload(payload);
    destination.write_all(payload)?;
    destination.flush()?;
    Ok(PsarExtractionSummary {
        size_bytes: payload.len() as u64,
        payload_kind,
    })
}

/// Imagem de disco PS1 extraída de um DATA.PSAR não protegido.
/// `data` contém setores raw de 2352 bytes, prontos para o leitor ISO/CUE.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PsarDiscImage {
    /// Índice do disco ativo solicitado, começando em zero.
    pub disc_index: usize,
    /// Identificador de disco quando presente no cabeçalho PSISOIMG.
    pub disc_id: Option<String>,
    /// Quantidade de setores do disco declarada pela TOC PSAR.
    pub sector_count: u64,
    /// Conteúdo raw do disco (2352 bytes por setor).
    pub data: Vec<u8>,
}

/// Descompacta uma imagem PSISOIMG dentro de DATA.PSAR.
///
/// Suporta os blocos raw e DEFLATE usados por EBOOTs PS1 não protegidos,
/// incluindo contêineres PSTITLEIMG com até cinco discos. PGD/AMCTRL é
/// identificado e recusado de forma explícita; nenhuma chave é presumida.
pub fn extract_psar_disc_image(
    psar: &[u8],
    disc_index: usize,
    max_output_bytes: u64,
) -> Result<PsarDiscImage, RecompilerError> {
    let disc_offsets = resolve_psar_disc_offsets(psar)?;
    let disc_offset = *disc_offsets.get(disc_index).ok_or_else(|| {
        RecompilerError::InvalidConfiguration(format!(
            "disco {disc_index} não existe no DATA.PSAR ({} disco(s))",
            disc_offsets.len()
        ))
    })?;
    let disc = slice_at(psar, disc_offset, 12, "cabeçalho PSISOIMG")?;
    if disc != b"PSISOIMG0000" {
        return Err(RecompilerError::InvalidFormat(format!(
            "assinatura PSISOIMG ausente no disco {disc_index}"
        )));
    }

    let pgd = read_u32_le_at(
        psar,
        disc_offset
            .checked_add(PSAR_DISC_HEADER_SIZE)
            .ok_or_else(|| {
                RecompilerError::InvalidFormat("overflow no offset PGD do PSAR".into())
            })?,
    )?;
    if pgd == PSAR_PGD_MAGIC {
        return Err(RecompilerError::Unsupported(
            "DATA.PSAR contém proteção PGD/AMCTRL; a extração exige a camada de descrambling e as chaves correspondentes".into(),
        ));
    }

    let disc_id = parse_psar_disc_id(psar, disc_offset)?;
    let iso_offset = read_u32_le_at(
        psar,
        disc_offset.checked_add(0xBFC).ok_or_else(|| {
            RecompilerError::InvalidFormat("overflow no offset do fluxo ISO no PSAR".into())
        })?,
    )? as u64;
    if iso_offset < PSAR_DATA_OFFSET as u64 {
        return Err(RecompilerError::InvalidFormat(format!(
            "offset da área ISO PSAR inválido: 0x{iso_offset:X}"
        )));
    }
    let data_base = (disc_offset as u64)
        .checked_add(iso_offset)
        .ok_or_else(|| {
            RecompilerError::InvalidFormat("overflow no início dos blocos ISO do PSAR".into())
        })?;

    // A TOC PSAR guarda a posição de lead-out na entrada A2. Ela é a fonte
    // autoritativa da quantidade de setores; não se deve ler bytes fixos do
    // bloco 1 como se fossem o campo Volume Space Size de um PVD cooked ISO.
    let sectors = psar_sector_count(psar, disc_offset)?;
    let logical_bytes = sectors.checked_mul(2352).ok_or_else(|| {
        RecompilerError::InvalidFormat("tamanho lógico da imagem PBP excede u64".into())
    })?;
    if logical_bytes > max_output_bytes {
        return Err(RecompilerError::InvalidConfiguration(format!(
            "imagem PBP descomprimida exigiria {logical_bytes} bytes; limite: {max_output_bytes}"
        )));
    }
    let block_count_u64 = logical_bytes
        .checked_add((PSAR_BLOCK_SIZE - 1) as u64)
        .ok_or_else(|| {
            RecompilerError::InvalidFormat("overflow na contagem de blocos PSAR".into())
        })?
        / PSAR_BLOCK_SIZE as u64;
    let block_count = usize::try_from(block_count_u64).map_err(|_| {
        RecompilerError::InvalidConfiguration("quantidade de blocos PSAR não cabe em usize".into())
    })?;
    if block_count > PSAR_MAX_BLOCKS {
        return Err(RecompilerError::InvalidFormat(format!(
            "imagem PSAR exige {block_count} blocos; máximo do índice: {PSAR_MAX_BLOCKS}"
        )));
    }

    let output_len = usize::try_from(logical_bytes).map_err(|_| {
        RecompilerError::InvalidConfiguration(
            "imagem PBP não cabe no espaço de endereçamento".into(),
        )
    })?;
    let mut output = Vec::new();
    output.try_reserve_exact(output_len).map_err(|error| {
        RecompilerError::InvalidConfiguration(format!(
            "não foi possível reservar {output_len} bytes para DATA.PSAR: {error}"
        ))
    })?;
    for block_index in 0..block_count {
        let entry = read_psar_block_index(psar, disc_offset, block_index)?;
        let remaining = output_len - output.len();
        let expected = remaining.min(PSAR_BLOCK_SIZE);
        let decoded = decode_psar_block(psar, data_base, entry, expected)?;
        output.extend_from_slice(&decoded);
    }
    if output.len() != output_len {
        return Err(RecompilerError::InvalidFormat(format!(
            "DATA.PSAR produziu {} bytes; esperado {output_len}",
            output.len()
        )));
    }

    Ok(PsarDiscImage {
        disc_index,
        disc_id,
        sector_count: sectors,
        data: output,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PsarBlockIndex {
    offset: u32,
    stored_size: u16,
    marker: u16,
}

fn resolve_psar_disc_offsets(psar: &[u8]) -> Result<Vec<usize>, RecompilerError> {
    if psar.starts_with(b"PSISOIMG0000") {
        return Ok(vec![0]);
    }
    if !psar.starts_with(b"PSTITLEIMG000000") {
        if psar.len() >= 4 && read_u32_le_at(psar, 0)? == PSAR_PGD_MAGIC {
            return Err(RecompilerError::Unsupported(
                "DATA.PSAR está protegido por PGD/AMCTRL".into(),
            ));
        }
        return Err(RecompilerError::Unsupported(
            "DATA.PSAR não é PSISOIMG0000 nem PSTITLEIMG000000".into(),
        ));
    }
    let table = slice_at(
        psar,
        PSAR_DISC_TABLE_OFFSET,
        5 * 4,
        "tabela de discos PSTITLEIMG",
    )?;
    if read_u32_le_at(psar, PSAR_DISC_TABLE_OFFSET)? == PSAR_PGD_MAGIC {
        return Err(RecompilerError::Unsupported(
            "tabela PSTITLEIMG indica conteúdo protegido por PGD/AMCTRL".into(),
        ));
    }
    let mut offsets = Vec::new();
    let mut table_ended = false;
    for index in 0..5 {
        let value = u32::from_le_bytes(table[index * 4..index * 4 + 4].try_into().unwrap());
        if value == 0 {
            table_ended = true;
            continue;
        }
        if table_ended {
            return Err(RecompilerError::InvalidFormat(
                "tabela PSTITLEIMG contém disco ativo após um slot vazio".into(),
            ));
        }
        let offset = usize::try_from(value).map_err(|_| {
            RecompilerError::InvalidFormat("offset de disco PSTITLEIMG não cabe em usize".into())
        })?;
        if slice_at(psar, offset, 12, "cabeçalho de disco PSTITLEIMG")? != b"PSISOIMG0000" {
            return Err(RecompilerError::InvalidFormat(format!(
                "slot {index} de PSTITLEIMG não aponta para PSISOIMG0000"
            )));
        }
        offsets.push(offset);
    }
    if offsets.is_empty() {
        return Err(RecompilerError::InvalidFormat(
            "PSTITLEIMG não contém discos ativos".into(),
        ));
    }
    Ok(offsets)
}

fn decode_packed_bcd(value: u8, field: &str) -> Result<u8, RecompilerError> {
    let high = value >> 4;
    let low = value & 0x0F;
    if high > 9 || low > 9 {
        return Err(RecompilerError::InvalidFormat(format!(
            "valor BCD inválido em {field}: 0x{value:02X}"
        )));
    }
    Ok(high * 10 + low)
}

/// Lê o lead-out da TOC (entrada A2) e converte MSF absoluto em LBA.
/// No formato de CD, MSF inclui os 150 frames de lead-in.
fn psar_sector_count(psar: &[u8], disc_offset: usize) -> Result<u64, RecompilerError> {
    const TOC_OFFSET: usize = 0x800;
    const TOC_ENTRY_SIZE: usize = 10;
    let toc = slice_at(
        psar,
        disc_offset.checked_add(TOC_OFFSET).ok_or_else(|| {
            RecompilerError::InvalidFormat("overflow ao localizar TOC PSAR".into())
        })?,
        TOC_ENTRY_SIZE * 3,
        "TOC PSAR",
    )?;
    let a0 = &toc[..TOC_ENTRY_SIZE];
    let a1 = &toc[TOC_ENTRY_SIZE..TOC_ENTRY_SIZE * 2];
    let a2 = &toc[TOC_ENTRY_SIZE * 2..TOC_ENTRY_SIZE * 3];
    if a0[2] != 0xA0 || a1[2] != 0xA1 || a2[2] != 0xA2 {
        return Err(RecompilerError::InvalidFormat(
            "TOC PSAR não contém os pontos A0, A1 e A2 esperados".into(),
        ));
    }
    let first_track = decode_packed_bcd(a0[7], "TOC A0/primeira faixa")?;
    let last_track = decode_packed_bcd(a1[7], "TOC A1/última faixa")?;
    if first_track != 1 || last_track < first_track {
        return Err(RecompilerError::InvalidFormat(format!(
            "faixas inválidas na TOC PSAR: início {first_track}, fim {last_track}"
        )));
    }
    let minutes = u64::from(decode_packed_bcd(a2[7], "TOC A2/minutos")?);
    let seconds = u64::from(decode_packed_bcd(a2[8], "TOC A2/segundos")?);
    let frames = u64::from(decode_packed_bcd(a2[9], "TOC A2/frames")?);
    if seconds >= 60 || frames >= 75 {
        return Err(RecompilerError::InvalidFormat(
            "MSF de lead-out inválido na TOC PSAR".into(),
        ));
    }
    let absolute_frames = minutes
        .checked_mul(60)
        .and_then(|value| value.checked_add(seconds))
        .and_then(|value| value.checked_mul(75))
        .and_then(|value| value.checked_add(frames))
        .ok_or_else(|| RecompilerError::InvalidFormat("overflow no lead-out da TOC PSAR".into()))?;
    let sectors = absolute_frames.checked_sub(150).ok_or_else(|| {
        RecompilerError::InvalidFormat("lead-out da TOC PSAR anterior ao início do disco".into())
    })?;
    if sectors == 0 {
        return Err(RecompilerError::InvalidFormat(
            "TOC PSAR declara zero setores de disco".into(),
        ));
    }
    Ok(sectors)
}

fn parse_psar_disc_id(psar: &[u8], disc_offset: usize) -> Result<Option<String>, RecompilerError> {
    let at = disc_offset
        .checked_add(PSAR_DISC_HEADER_SIZE)
        .ok_or_else(|| {
            RecompilerError::InvalidFormat(
                "overflow ao localizar identificador do disco PSAR".into(),
            )
        })?;
    let raw = slice_at(psar, at, 16, "identificador do disco PSAR")?;
    // Layout habitual: NUL + quatro letras + NUL + cinco dígitos.
    let candidate = if raw[0] == 0 && raw[5] == 0 {
        [&raw[1..5], &raw[6..11]].concat()
    } else {
        raw.iter().copied().take_while(|byte| *byte != 0).collect()
    };
    let value = String::from_utf8_lossy(&candidate).trim().to_owned();
    Ok((!value.is_empty()
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_'))
    .then_some(value))
}

fn read_psar_block_index(
    psar: &[u8],
    disc_offset: usize,
    block_index: usize,
) -> Result<PsarBlockIndex, RecompilerError> {
    if block_index >= PSAR_MAX_BLOCKS {
        return Err(RecompilerError::InvalidFormat(format!(
            "índice de bloco PSAR fora do limite: {block_index}"
        )));
    }
    let entry_offset = disc_offset
        .checked_add(PSAR_BLOCK_TABLE_OFFSET)
        .and_then(|value| value.checked_add(block_index.checked_mul(PSAR_BLOCK_ENTRY_SIZE)?))
        .ok_or_else(|| {
            RecompilerError::InvalidFormat("overflow na tabela de blocos PSAR".into())
        })?;
    let entry = slice_at(
        psar,
        entry_offset,
        PSAR_BLOCK_ENTRY_SIZE,
        "entrada do índice PSAR",
    )?;
    let result = PsarBlockIndex {
        offset: u32::from_le_bytes(entry[0..4].try_into().unwrap()),
        stored_size: u16::from_le_bytes(entry[4..6].try_into().unwrap()),
        marker: u16::from_le_bytes(entry[6..8].try_into().unwrap()),
    };
    if result.stored_size == 0 {
        return Err(RecompilerError::InvalidFormat(format!(
            "bloco PSAR {block_index} não possui dados indexados"
        )));
    }
    if usize::from(result.stored_size) > PSAR_BLOCK_SIZE + 4096 {
        return Err(RecompilerError::InvalidFormat(format!(
            "bloco PSAR {block_index} declara tamanho armazenado excessivo: {}",
            result.stored_size
        )));
    }
    Ok(result)
}

fn decode_psar_block(
    psar: &[u8],
    data_base: u64,
    entry: PsarBlockIndex,
    expected_size: usize,
) -> Result<Vec<u8>, RecompilerError> {
    let absolute = data_base
        .checked_add(u64::from(entry.offset))
        .ok_or_else(|| RecompilerError::InvalidFormat("overflow no offset do bloco PSAR".into()))?;
    let start = usize::try_from(absolute).map_err(|_| {
        RecompilerError::InvalidFormat("offset do bloco PSAR não cabe em usize".into())
    })?;
    let stored_size = usize::from(entry.stored_size);
    let stored = psar
        .get(
            start..start.checked_add(stored_size).ok_or_else(|| {
                RecompilerError::InvalidFormat("overflow no fim do bloco PSAR".into())
            })?,
        )
        .ok_or_else(|| {
            RecompilerError::InvalidFormat("bloco PSAR aponta para fora de DATA.PSAR".into())
        })?;

    if entry.marker & 1 != 0 || stored_size == PSAR_BLOCK_SIZE {
        if stored_size < expected_size || stored_size > PSAR_BLOCK_SIZE {
            return Err(RecompilerError::InvalidFormat(format!(
                "bloco PSAR raw possui {stored_size} bytes; esperado pelo menos {expected_size} e no máximo {PSAR_BLOCK_SIZE}"
            )));
        }
        return Ok(stored[..expected_size].to_vec());
    }

    // Alguns criadores usam DEFLATE com Z_SYNC_FLUSH e não gravam BFINAL.
    // Os adaptadores Read exigem um final de stream completo; o descompressor
    // incremental permite parar assim que o bloco esperado estiver disponível.
    let mut decoded = match inflate_psar_block(stored, false) {
        Ok(decoded) if decoded.len() >= expected_size => decoded,
        Ok(_) | Err(_) => inflate_psar_block(stored, true)?,
    };
    if decoded.len() < expected_size || decoded.len() > PSAR_BLOCK_SIZE {
        return Err(RecompilerError::InvalidFormat(format!(
            "bloco PSAR descomprimido produziu {} bytes; esperado pelo menos {expected_size} e no máximo {PSAR_BLOCK_SIZE}",
            decoded.len()
        )));
    }
    decoded.truncate(expected_size);
    Ok(decoded)
}

fn inflate_psar_block(stored: &[u8], zlib_header: bool) -> Result<Vec<u8>, RecompilerError> {
    let mut decoder = Decompress::new(zlib_header);
    let mut output = vec![0_u8; PSAR_BLOCK_SIZE];
    let mut input_offset = 0usize;

    loop {
        let output_offset = usize::try_from(decoder.total_out()).map_err(|_| {
            RecompilerError::InvalidFormat("saída DEFLATE PSAR excede usize".into())
        })?;
        if output_offset >= PSAR_BLOCK_SIZE {
            break;
        }
        let before_in = decoder.total_in();
        let before_out = decoder.total_out();
        let status = decoder
            .decompress(
                &stored[input_offset..],
                &mut output[output_offset..],
                FlushDecompress::None,
            )
            .map_err(|error| {
                RecompilerError::InvalidFormat(format!(
                    "fluxo {}DEFLATE inválido em DATA.PSAR: {error}",
                    if zlib_header { "zlib/" } else { "raw " }
                ))
            })?;
        let consumed = usize::try_from(decoder.total_in() - before_in).map_err(|_| {
            RecompilerError::InvalidFormat("consumo DEFLATE PSAR excede usize".into())
        })?;
        let produced = decoder.total_out() - before_out;
        input_offset = input_offset.checked_add(consumed).ok_or_else(|| {
            RecompilerError::InvalidFormat("overflow no cursor do fluxo DEFLATE PSAR".into())
        })?;
        if decoder.total_out() >= PSAR_BLOCK_SIZE as u64 || status == Status::StreamEnd {
            break;
        }
        if consumed == 0 && produced == 0 {
            break;
        }
        if input_offset > stored.len() {
            return Err(RecompilerError::InvalidFormat(
                "descompressor PSAR consumiu além do tamanho armazenado".into(),
            ));
        }
    }

    let output_len = usize::try_from(decoder.total_out()).map_err(|_| {
        RecompilerError::InvalidFormat("tamanho de saída DEFLATE PSAR excede usize".into())
    })?;
    output.truncate(output_len);
    Ok(output)
}

fn slice_at<'a>(
    bytes: &'a [u8],
    offset: usize,
    size: usize,
    label: &str,
) -> Result<&'a [u8], RecompilerError> {
    let end = offset.checked_add(size).ok_or_else(|| {
        RecompilerError::InvalidFormat(format!("overflow no intervalo de {label}"))
    })?;
    bytes.get(offset..end).ok_or_else(|| {
        RecompilerError::InvalidFormat(format!("{label} truncado ou fora de DATA.PSAR"))
    })
}

fn read_u32_le_at(bytes: &[u8], offset: usize) -> Result<u32, RecompilerError> {
    let raw = slice_at(bytes, offset, 4, "campo u32")?;
    Ok(u32::from_le_bytes(raw.try_into().unwrap()))
}

fn classify_psar_payload(payload: &[u8]) -> PsarPayloadKind {
    if payload.starts_with(b"PSISOIMG0000") {
        PsarPayloadKind::PsIsoImage
    } else if payload.starts_with(b"PSTITLEIMG000000") {
        PsarPayloadKind::PsTitleImage
    } else if payload.starts_with(b"NPUMDIMG") {
        PsarPayloadKind::NpUmImage
    } else if payload.starts_with(b"PSAR") {
        PsarPayloadKind::PsarArchive
    } else {
        PsarPayloadKind::Unknown
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synthetic_pbp(psar: &[u8]) -> Vec<u8> {
        let mut bytes = vec![0_u8; PBP_HEADER_SIZE];
        bytes[..4].copy_from_slice(PBP_SIGNATURE);
        bytes[4..8].copy_from_slice(&0x0001_0000_u32.to_le_bytes());
        // Os sete primeiros membros estão vazios; DATA.PSAR inicia em 0x28.
        for index in 0..8 {
            let start = 8 + index * 4;
            bytes[start..start + 4].copy_from_slice(&(PBP_HEADER_SIZE as u32).to_le_bytes());
        }
        bytes.extend_from_slice(psar);
        bytes
    }

    #[test]
    fn extracts_raw_data_psar_and_identifies_psiso_image() {
        let psar = b"PSISOIMG0000synthetic-payload";
        let pbp = synthetic_pbp(psar);
        let archive = PbpArchive::parse(&pbp).unwrap();
        assert_eq!(archive.version, 0x0001_0000);
        assert_eq!(
            archive.psar_payload_kind(&pbp).unwrap(),
            PsarPayloadKind::PsIsoImage
        );
        assert_eq!(extract_data_psar_from_bytes(&pbp).unwrap(), psar);
    }

    #[test]
    fn extracts_data_psar_to_writer_without_modifying_source() {
        let psar = b"PSTITLEIMG000000synthetic";
        let pbp = synthetic_pbp(psar);
        let original = pbp.clone();
        let mut output = Vec::new();
        let summary = extract_data_psar_to_writer(&pbp, &mut output).unwrap();
        assert_eq!(output, psar);
        assert_eq!(summary.size_bytes, psar.len() as u64);
        assert_eq!(summary.payload_kind, PsarPayloadKind::PsTitleImage);
        assert_eq!(pbp, original);
    }

    #[test]
    fn rejects_pbp_with_descending_or_out_of_range_offsets() {
        let mut pbp = synthetic_pbp(b"PSARpayload");
        pbp[12..16].copy_from_slice(&0x20_u32.to_le_bytes());
        assert!(PbpArchive::parse(&pbp).is_err());

        let mut pbp = synthetic_pbp(b"PSARpayload");
        pbp[8..12].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(PbpArchive::parse(&pbp).is_err());
    }

    #[test]
    fn rejects_pbp_without_data_psar_payload() {
        let pbp = synthetic_pbp(b"");
        assert!(extract_data_psar_from_bytes(&pbp).is_err());
    }

    fn synthetic_psisoimg() -> Vec<u8> {
        let mut psar = vec![0_u8; PSAR_DATA_OFFSET + PSAR_BLOCK_SIZE * 2];
        psar[..12].copy_from_slice(b"PSISOIMG0000");
        psar[PSAR_DISC_HEADER_SIZE..PSAR_DISC_HEADER_SIZE + 16]
            .copy_from_slice(b"\0SCUS\094163\0\0\0\0\0");
        let toc = 0x800;
        psar[toc + 2] = 0xA0;
        psar[toc + 7] = 0x01;
        psar[toc + 10 + 2] = 0xA1;
        psar[toc + 10 + 7] = 0x01;
        psar[toc + 20 + 2] = 0xA2;
        // 00:02:32 em MSF absoluto corresponde a 32 setores LBA.
        psar[toc + 20 + 7] = 0x00;
        psar[toc + 20 + 8] = 0x02;
        psar[toc + 20 + 9] = 0x32;
        psar[0xBFC..0xC00].copy_from_slice(&(PSAR_DATA_OFFSET as u32).to_le_bytes());
        // Two raw PSAR blocks, each covering sixteen 2352-byte sectors.
        for index in 0..2 {
            let at = PSAR_BLOCK_TABLE_OFFSET + index * PSAR_BLOCK_ENTRY_SIZE;
            psar[at..at + 4].copy_from_slice(&((index * PSAR_BLOCK_SIZE) as u32).to_le_bytes());
            psar[at + 4..at + 6].copy_from_slice(&(PSAR_BLOCK_SIZE as u16).to_le_bytes());
            psar[at + 6..at + 8].copy_from_slice(&1_u16.to_le_bytes());
        }
        psar
    }

    #[test]
    fn extracts_a_synthetic_unprotected_psisoimg_disc() {
        let psar = synthetic_psisoimg();
        let image = extract_psar_disc_image(&psar, 0, 2 * PSAR_BLOCK_SIZE as u64).unwrap();
        assert_eq!(image.disc_index, 0);
        assert_eq!(image.disc_id.as_deref(), Some("SCUS94163"));
        assert_eq!(image.sector_count, 32);
        assert_eq!(image.data.len(), 32 * 2352);
    }

    #[test]
    fn refuses_psar_disc_marked_as_pgd_protected() {
        let mut psar = synthetic_psisoimg();
        psar[PSAR_DISC_HEADER_SIZE..PSAR_DISC_HEADER_SIZE + 4]
            .copy_from_slice(&PSAR_PGD_MAGIC.to_le_bytes());
        assert!(matches!(
            extract_psar_disc_image(&psar, 0, 2 * PSAR_BLOCK_SIZE as u64),
            Err(RecompilerError::Unsupported(message)) if message.contains("PGD/AMCTRL")
        ));
    }

    #[test]
    fn extracts_compressed_psar_blocks_using_raw_deflate() {
        use flate2::{Compression, write::DeflateEncoder};

        let mut psar = synthetic_psisoimg();
        let raw0 = vec![0x11_u8; PSAR_BLOCK_SIZE];
        let raw1 = vec![0x22_u8; PSAR_BLOCK_SIZE];
        let mut encoder0 = DeflateEncoder::new(Vec::new(), Compression::fast());
        encoder0.write_all(&raw0).unwrap();
        let compressed0 = encoder0.finish().unwrap();
        let mut encoder1 = DeflateEncoder::new(Vec::new(), Compression::fast());
        encoder1.write_all(&raw1).unwrap();
        let compressed1 = encoder1.finish().unwrap();

        let second_offset = compressed0.len() as u32;
        for (index, offset, compressed) in [
            (0_usize, 0_u32, &compressed0),
            (1_usize, second_offset, &compressed1),
        ] {
            let table = PSAR_BLOCK_TABLE_OFFSET + index * PSAR_BLOCK_ENTRY_SIZE;
            psar[table..table + 4].copy_from_slice(&offset.to_le_bytes());
            psar[table + 4..table + 6].copy_from_slice(&(compressed.len() as u16).to_le_bytes());
            psar[table + 6..table + 8].copy_from_slice(&0_u16.to_le_bytes());
        }
        let data_start = PSAR_DATA_OFFSET;
        let end0 = data_start + compressed0.len();
        psar[data_start..end0].copy_from_slice(&compressed0);
        psar[end0..end0 + compressed1.len()].copy_from_slice(&compressed1);

        let image = extract_psar_disc_image(&psar, 0, (2 * PSAR_BLOCK_SIZE) as u64).unwrap();
        assert_eq!(&image.data[..PSAR_BLOCK_SIZE], raw0.as_slice());
        assert_eq!(&image.data[PSAR_BLOCK_SIZE..], raw1.as_slice());
    }

    #[test]
    fn resolves_contiguous_disc_offsets_from_multi_disc_title_table() {
        let mut psar = vec![0_u8; PSAR_DISC_TABLE_OFFSET + 5 * 4];
        psar[..16].copy_from_slice(b"PSTITLEIMG000000");
        let first_disc_offset = 0x1000_u32;
        let second_disc_offset = 0x2000_u32;
        psar[PSAR_DISC_TABLE_OFFSET..PSAR_DISC_TABLE_OFFSET + 4]
            .copy_from_slice(&first_disc_offset.to_le_bytes());
        psar[PSAR_DISC_TABLE_OFFSET + 4..PSAR_DISC_TABLE_OFFSET + 8]
            .copy_from_slice(&second_disc_offset.to_le_bytes());
        psar.resize(second_disc_offset as usize + 12, 0);
        psar[first_disc_offset as usize..first_disc_offset as usize + 12]
            .copy_from_slice(b"PSISOIMG0000");
        psar[second_disc_offset as usize..second_disc_offset as usize + 12]
            .copy_from_slice(b"PSISOIMG0000");

        assert_eq!(
            resolve_psar_disc_offsets(&psar).unwrap(),
            vec![first_disc_offset as usize, second_disc_offset as usize]
        );
    }

    #[test]
    fn rejects_a_disc_after_the_first_empty_multi_disc_slot() {
        let mut psar = vec![0_u8; PSAR_DISC_TABLE_OFFSET + 5 * 4];
        psar[..16].copy_from_slice(b"PSTITLEIMG000000");
        psar[PSAR_DISC_TABLE_OFFSET..PSAR_DISC_TABLE_OFFSET + 4]
            .copy_from_slice(&0x1000_u32.to_le_bytes());
        psar[PSAR_DISC_TABLE_OFFSET + 8..PSAR_DISC_TABLE_OFFSET + 12]
            .copy_from_slice(&0x2000_u32.to_le_bytes());
        psar.resize(0x200C, 0);
        psar[0x1000..0x100C].copy_from_slice(b"PSISOIMG0000");
        psar[0x2000..0x200C].copy_from_slice(b"PSISOIMG0000");
        assert!(matches!(
            resolve_psar_disc_offsets(&psar),
            Err(RecompilerError::InvalidFormat(message)) if message.contains("slot vazio")
        ));
    }
}
