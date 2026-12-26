use crate::{
    error::{RecompilerError, io_at},
    model::ConsoleTarget,
    platforms::psx::pbp::PbpArchive,
};
use serde::{Deserialize, Serialize};
use std::{fs, path::Path};

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ContainerKind {
    Cue,
    Iso9660,
    Raw2352,
    ChdV4,
    ChdV5,
    Pbp,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ContainerTrack {
    pub number: u8,
    pub mode: String,
    pub file: String,
    pub file_exists: bool,
    pub index01_frames: Option<u64>,
    pub pregap_frames: Option<u64>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct IsoFileEntry {
    pub path: String,
    pub extent_lba: u32,
    pub size_bytes: u32,
    pub is_directory: bool,
    pub flags: u8,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ContainerReport {
    pub source: String,
    pub kind: ContainerKind,
    pub file_size: u64,
    pub logical_sector_size: Option<u32>,
    pub tracks: Vec<ContainerTrack>,
    pub files: Vec<IsoFileEntry>,
    pub sections: Vec<(String, u64, u64)>,
    pub metadata: Vec<String>,
    pub warnings: Vec<String>,
    pub target_hint: Option<ConsoleTarget>,
}

/// Limite de segurança para inspeção integral em memória. 1 GiB permite
/// imagens de CD do PlayStation sem aceitar tamanhos ilimitados.
pub const MAX_CONTAINER_BYTES: u64 = 1024 * 1024 * 1024;

pub fn inspect_container(path: impl AsRef<Path>) -> Result<ContainerReport, RecompilerError> {
    let path = path.as_ref();
    let metadata = fs::metadata(path).map_err(|error| io_at(path, error))?;
    if !metadata.is_file() {
        return Err(RecompilerError::InvalidFormat(format!(
            "'{}' não é arquivo regular",
            path.display()
        )));
    }
    if metadata.len() > MAX_CONTAINER_BYTES {
        return Err(RecompilerError::InvalidConfiguration(format!(
            "container de {} bytes excede o limite de inspeção de {} bytes",
            metadata.len(),
            MAX_CONTAINER_BYTES
        )));
    }
    let bytes = fs::read(path).map_err(|error| io_at(path, error))?;
    inspect_container_bytes(path, &bytes)
}

pub fn inspect_container_bytes(
    path: impl AsRef<Path>,
    bytes: &[u8],
) -> Result<ContainerReport, RecompilerError> {
    let path = path.as_ref();
    if bytes.len() as u64 > MAX_CONTAINER_BYTES {
        return Err(RecompilerError::InvalidConfiguration(format!(
            "container de {} bytes excede o limite de inspeção de {} bytes",
            bytes.len(),
            MAX_CONTAINER_BYTES
        )));
    }
    let name = path
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or("arquivo")
        .to_owned();
    if bytes.starts_with(b"MComprHD") {
        return inspect_chd(path, bytes);
    }
    if bytes.starts_with(b"\0PBP") {
        return inspect_pbp(path, bytes);
    }
    if looks_like_cue(bytes, path) {
        return inspect_cue(path, bytes);
    }
    if let Some(report) = inspect_iso_bytes(path, bytes)? {
        return Ok(report);
    }
    let extension = path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if matches!(extension.as_str(), "bin" | "img" | "raw")
        && bytes.len() % 2352 == 0
        && bytes.len() >= 2352
        && bytes.get(0..12).is_some_and(|sync| {
            sync == [
                0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x00,
            ]
        })
    {
        return Ok(ContainerReport {
            source: path.to_string_lossy().into_owned(),
            kind: ContainerKind::Raw2352,
            file_size: bytes.len() as u64,
            logical_sector_size: Some(2048),
            tracks: vec![],
            files: vec![],
            sections: vec![],
            metadata: vec![format!(
                "Imagem raw com {} setores de 2352 bytes",
                bytes.len() / 2352
            )],
            warnings: vec![
                "Imagem raw detectada; a interpretação de trilhas depende do CUE correspondente."
                    .into(),
            ],
            target_hint: Some(ConsoleTarget::Psx),
        });
    }
    Err(RecompilerError::InvalidFormat(format!(
        "'{}' não corresponde a um container suportado (CUE, ISO9660, CHD ou PBP)",
        name
    )))
}

fn looks_like_cue(bytes: &[u8], path: &Path) -> bool {
    path.extension()
        .and_then(|x| x.to_str())
        .is_some_and(|x| x.eq_ignore_ascii_case("cue"))
        && bytes.iter().take(4096).any(|b| *b == b'\n')
        && bytes.windows(5).any(|w| w.eq_ignore_ascii_case(b"FILE "))
}

fn inspect_cue(path: &Path, bytes: &[u8]) -> Result<ContainerReport, RecompilerError> {
    let text = String::from_utf8_lossy(bytes);
    let base = path.parent().unwrap_or_else(|| Path::new("."));
    let mut tracks = Vec::new();
    let mut current_file = String::new();
    let mut current_track: Option<ContainerTrack> = None;
    for (line_no, raw) in text.lines().enumerate() {
        let line = raw.trim();
        let upper = line.to_ascii_uppercase();
        if upper.starts_with("FILE ") {
            if let Some(track) = current_track.take() {
                tracks.push(track);
            }
            current_file = parse_quoted_or_token(line.get(5..).unwrap_or(""));
        } else if upper.starts_with("TRACK ") {
            if let Some(track) = current_track.take() {
                tracks.push(track);
            }
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() < 3 {
                return Err(RecompilerError::InvalidFormat(format!(
                    "TRACK inválido na linha {}",
                    line_no + 1
                )));
            }
            let number = parts[1].parse::<u8>().map_err(|_| {
                RecompilerError::InvalidFormat(format!(
                    "número de TRACK inválido na linha {}",
                    line_no + 1
                ))
            })?;
            current_track = Some(ContainerTrack {
                number,
                mode: parts[2].to_ascii_uppercase(),
                file: current_file.clone(),
                file_exists: safe_track_path(base, &current_file).is_some(),
                index01_frames: None,
                pregap_frames: None,
            });
        } else if upper.starts_with("INDEX 01 ")
            || upper.starts_with("INDEX 00 ")
            || upper.starts_with("PREGAP ")
        {
            if let Some(track) = current_track.as_mut() {
                let value = line.split_whitespace().last().unwrap_or("");
                let frames = parse_msf(value);
                if upper.starts_with("INDEX 01") {
                    track.index01_frames = frames;
                } else if upper.starts_with("INDEX 00") || upper.starts_with("PREGAP") {
                    track.pregap_frames = frames;
                }
            }
        }
    }
    if let Some(track) = current_track {
        tracks.push(track);
    }
    if tracks.is_empty() {
        return Err(RecompilerError::InvalidFormat(
            "CUE sem faixas TRACK válidas".into(),
        ));
    }
    let missing: Vec<String> = tracks
        .iter()
        .filter(|t| !t.file_exists)
        .map(|t| t.file.clone())
        .collect();
    let mut warnings = Vec::new();
    if !missing.is_empty() {
        warnings.push(format!(
            "Arquivos ausentes ou referências fora do diretório da CUE: {}",
            missing.join(", ")
        ));
    }
    if tracks.iter().any(|t| t.mode.contains("2352")) {
        warnings.push(
            "Faixas raw de 2352 bytes exigem extração por setor conforme o modo de cada faixa."
                .into(),
        );
    }
    Ok(ContainerReport {
        source: path.to_string_lossy().into_owned(),
        kind: ContainerKind::Cue,
        file_size: bytes.len() as u64,
        logical_sector_size: Some(2048),
        tracks,
        files: vec![],
        sections: vec![],
        metadata: vec!["Folha CUE analisada sem alterar os arquivos associados".into()],
        warnings,
        target_hint: Some(ConsoleTarget::Psx),
    })
}

fn parse_quoted_or_token(value: &str) -> String {
    let value = value.trim();
    if let Some(rest) = value.strip_prefix('"') {
        rest.split('"').next().unwrap_or("").to_owned()
    } else {
        value.split_whitespace().next().unwrap_or("").to_owned()
    }
}
fn parse_msf(value: &str) -> Option<u64> {
    let mut p = value.split(':');
    let m = p.next()?.parse::<u64>().ok()?;
    let s = p.next()?.parse::<u64>().ok()?;
    let f = p.next()?.parse::<u64>().ok()?;
    if p.next().is_some() || s >= 60 || f >= 75 {
        return None;
    }
    Some(
        m.checked_mul(60)?
            .checked_add(s)?
            .checked_mul(75)?
            .checked_add(f)?,
    )
}

/// Resolve referências de trilha sem permitir caminhos absolutos, `..` ou
/// links simbólicos que escapem do diretório da folha CUE.
fn safe_track_path(base: &Path, referenced: &str) -> Option<std::path::PathBuf> {
    use std::path::Component;
    let relative = Path::new(referenced);
    let base = if base.as_os_str().is_empty() {
        Path::new(".")
    } else {
        base
    };
    if referenced.trim().is_empty()
        || relative.is_absolute()
        || relative.components().any(|part| {
            matches!(
                part,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        })
    {
        return None;
    }
    let canonical_base = fs::canonicalize(base).ok()?;
    let canonical_track = fs::canonicalize(canonical_base.join(relative)).ok()?;
    if !canonical_track.starts_with(&canonical_base) || !canonical_track.is_file() {
        return None;
    }
    Some(canonical_track)
}

fn inspect_chd(path: &Path, b: &[u8]) -> Result<ContainerReport, RecompilerError> {
    if b.len() < 16 {
        return Err(RecompilerError::InvalidFormat(
            "cabeçalho CHD truncado".into(),
        ));
    }
    let header_len = u32::from_be_bytes(b[8..12].try_into().unwrap()) as usize;
    let version = u32::from_be_bytes(b[12..16].try_into().unwrap());
    if header_len > b.len() || header_len < 16 {
        return Err(RecompilerError::InvalidFormat(
            "tamanho de cabeçalho CHD impossível".into(),
        ));
    }
    let (logical_bytes, hunk_bytes, unit_bytes) = match version {
        5 if header_len >= 124 => (
            u64::from_be_bytes(b[32..40].try_into().unwrap()),
            u32::from_be_bytes(b[56..60].try_into().unwrap()),
            u32::from_be_bytes(b[60..64].try_into().unwrap()),
        ),
        4 if header_len >= 108 => (
            u64::from_be_bytes(b[28..36].try_into().unwrap()),
            u32::from_be_bytes(b[44..48].try_into().unwrap()),
            0,
        ),
        _ => {
            return Err(RecompilerError::Unsupported(format!(
                "versão CHD {version} ainda não implementada"
            )));
        }
    };
    let warnings = vec![
        "CHD v4/v5 reconhecido; a descompressão integral é executada no fluxo de análise PSX."
            .into(),
    ];
    Ok(ContainerReport {
        source: path.to_string_lossy().into_owned(),
        kind: if version == 5 {
            ContainerKind::ChdV5
        } else {
            ContainerKind::ChdV4
        },
        file_size: b.len() as u64,
        logical_sector_size: if unit_bytes > 0 {
            Some(unit_bytes)
        } else {
            None
        },
        tracks: vec![],
        files: vec![],
        sections: vec![],
        metadata: vec![format!(
            "CHD v{version}; cabeçalho={header_len} bytes; dados lógicos={logical_bytes} bytes; hunk={hunk_bytes} bytes; unidade={unit_bytes} bytes"
        )],
        warnings,
        target_hint: Some(ConsoleTarget::Psx),
    })
}

fn inspect_pbp(path: &Path, bytes: &[u8]) -> Result<ContainerReport, RecompilerError> {
    let archive = PbpArchive::parse(bytes)?;
    let sections = archive
        .sections
        .iter()
        .map(|section| {
            (
                section.member.name().to_ascii_lowercase(),
                section.offset,
                section.size,
            )
        })
        .collect::<Vec<_>>();
    let payload_kind = archive.psar_payload_kind(bytes)?;
    let mut warnings = Vec::new();
    if archive.data_psar(bytes)?.is_empty() {
        warnings.push("PBP não contém dados em DATA.PSAR.".into());
    }
    Ok(ContainerReport {
        source: path.to_string_lossy().into_owned(),
        kind: ContainerKind::Pbp,
        file_size: bytes.len() as u64,
        logical_sector_size: None,
        tracks: vec![],
        files: vec![],
        sections,
        metadata: vec![
            format!(
                "PBP versão 0x{:08X}; oito membros indexados",
                archive.version
            ),
            format!("DATA.PSAR identificado como {payload_kind:?}"),
        ],
        warnings,
        target_hint: Some(ConsoleTarget::Psx),
    })
}

#[derive(Clone, Copy, Debug)]
struct IsoLayout {
    sector_size: usize,
    user_offset: usize,
    base_sector: usize,
}

fn detect_iso_layout_at(bytes: &[u8], base_sector: usize) -> Option<IsoLayout> {
    let pvd_sector = base_sector.checked_add(16)?;
    let cooked_pvd = pvd_sector.checked_mul(2048)?;
    if bytes.get(cooked_pvd) == Some(&1)
        && bytes
            .get(cooked_pvd + 1..cooked_pvd + 6)
            .is_some_and(|signature| signature == b"CD001")
        && bytes.get(cooked_pvd + 6) == Some(&1)
    {
        return Some(IsoLayout {
            sector_size: 2048,
            user_offset: 0,
            base_sector,
        });
    }

    // CHD de CD pode preservar 96 bytes de subcanal por frame (2448 bytes).
    // O conteúdo ISO fica nos mesmos offsets dos frames raw de 2352 bytes;
    // os bytes de subcanal são ignorados ao atravessar os setores.
    for sector_size in [2352usize, 2448usize] {
        let Some(raw_pvd) = pvd_sector.checked_mul(sector_size) else {
            continue;
        };
        let Some(raw_end) = raw_pvd.checked_add(sector_size) else {
            continue;
        };
        let Some(sector) = bytes.get(raw_pvd..raw_end) else {
            continue;
        };
        let sync_ok = sector.get(0..12).is_some_and(|sync| {
            sync == [
                0, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0,
            ]
        });
        if !sync_ok {
            continue;
        }
        let user_offset = match sector.get(15).copied()? {
            1 => 16, // Mode 1
            2 => {
                if sector.get(18).is_some_and(|submode| submode & 0x20 != 0) {
                    continue; // Mode 2 Form 2 não contém setor ISO de 2048 bytes.
                }
                24 // Mode 2 Form 1
            }
            _ => continue,
        };
        let descriptor = sector.get(user_offset..user_offset + 7)?;
        if descriptor[0] == 1 && &descriptor[1..6] == b"CD001" && descriptor[6] == 1 {
            return Some(IsoLayout {
                sector_size,
                user_offset,
                base_sector,
            });
        }
    }
    None
}

fn read_iso_extent(
    bytes: &[u8],
    layout: IsoLayout,
    lba: u32,
    size: u32,
) -> Result<Vec<u8>, RecompilerError> {
    if size == 0 {
        return Ok(Vec::new());
    }
    let sectors = (size as u64 + 2047) / 2048;
    let last_sector = (layout.base_sector as u64)
        .checked_add(lba as u64)
        .and_then(|value| value.checked_add(sectors - 1))
        .ok_or_else(|| {
            RecompilerError::InvalidFormat("extent ISO excede o limite de setores".into())
        })?;
    let physical_end = last_sector
        .checked_mul(layout.sector_size as u64)
        .and_then(|value| value.checked_add(layout.user_offset as u64))
        .and_then(|value| value.checked_add(((size as u64 - 1) % 2048) + 1))
        .ok_or_else(|| {
            RecompilerError::InvalidFormat("extent ISO excede o limite de bytes".into())
        })?;
    if physical_end > bytes.len() as u64 {
        return Err(RecompilerError::InvalidFormat(format!(
            "extent ISO fora da imagem: LBA {lba}, tamanho {size}"
        )));
    }
    let mut output = Vec::with_capacity(size as usize);
    let mut remaining = size as usize;
    let mut sector_number = lba as usize;
    while remaining > 0 {
        let amount = remaining.min(2048);
        let start = layout
            .base_sector
            .checked_add(sector_number)
            .and_then(|sector| sector.checked_mul(layout.sector_size))
            .and_then(|v| v.checked_add(layout.user_offset))
            .ok_or_else(|| {
                RecompilerError::InvalidFormat(
                    "offset de setor ISO excede o limite do sistema".into(),
                )
            })?;
        let end = start.checked_add(amount).ok_or_else(|| {
            RecompilerError::InvalidFormat("tamanho de setor ISO excede o limite do sistema".into())
        })?;
        let data = bytes.get(start..end).ok_or_else(|| {
            RecompilerError::InvalidFormat(format!("extent ISO truncado: LBA {sector_number}"))
        })?;
        output.extend_from_slice(data);
        remaining -= amount;
        sector_number += 1;
    }
    Ok(output)
}

fn inspect_iso_bytes(
    path: &Path,
    bytes: &[u8],
) -> Result<Option<ContainerReport>, RecompilerError> {
    inspect_iso_bytes_at(path, bytes, 0)
}

fn inspect_iso_bytes_at(
    path: &Path,
    bytes: &[u8],
    base_sector: usize,
) -> Result<Option<ContainerReport>, RecompilerError> {
    let Some(layout) = detect_iso_layout_at(bytes, base_sector) else {
        return Ok(None);
    };
    let pvd = read_iso_extent(bytes, layout, 16, 2048)?;
    let root = pvd
        .get(156..190)
        .ok_or_else(|| RecompilerError::InvalidFormat("registro raiz ISO9660 incompleto".into()))?;
    let extent = u32::from_le_bytes(root[2..6].try_into().unwrap());
    let size = u32::from_le_bytes(root[10..14].try_into().unwrap());
    let volume_bytes = u32::from_le_bytes(pvd[80..84].try_into().unwrap());
    let mut report = ContainerReport {
        source: path.to_string_lossy().into_owned(),
        kind: ContainerKind::Iso9660,
        file_size: bytes.len() as u64,
        logical_sector_size: Some(2048),
        tracks: vec![],
        files: vec![],
        sections: vec![],
        metadata: vec![format!(
            "ISO9660; volume={volume_bytes} setores; root LBA={extent}; setor físico={} bytes; dados em +{}",
            layout.sector_size, layout.user_offset
        )],
        warnings: vec![],
        target_hint: Some(ConsoleTarget::Psx),
    };
    let mut visited = std::collections::HashSet::new();
    let mut pending = vec![(String::new(), extent, size, 0usize)];
    while let Some((parent, lba, dir_size, depth)) = pending.pop() {
        if depth > 16 {
            report
                .warnings
                .push("Limite de profundidade de diretórios ISO9660 atingido.".into());
            continue;
        }
        if !visited.insert((lba, dir_size)) {
            continue;
        }
        let directory = match read_iso_extent(bytes, layout, lba, dir_size) {
            Ok(data) => data,
            Err(error) => {
                report.warnings.push(error.to_string());
                continue;
            }
        };
        let mut cursor = 0usize;
        while cursor < directory.len() {
            let record_len = directory[cursor] as usize;
            if record_len == 0 {
                cursor = ((cursor / 2048) + 1) * 2048;
                continue;
            }
            let Some(record_end) = cursor.checked_add(record_len) else {
                break;
            };
            if record_len < 34 || record_end > directory.len() {
                report.warnings.push(format!(
                    "Registro ISO inválido no diretório {parent:?}, deslocamento 0x{cursor:X}"
                ));
                break;
            }
            let record = &directory[cursor..record_end];
            let extent_lba = u32::from_le_bytes(record[2..6].try_into().unwrap());
            let data_len = u32::from_le_bytes(record[10..14].try_into().unwrap());
            let flags = record[25];
            let id_len = record[32] as usize;
            if 33 + id_len > record_len {
                report
                    .warnings
                    .push("Identificador de diretório ISO inválido.".into());
                break;
            }
            let identifier = &record[33..33 + id_len];
            if identifier != [0] && identifier != [1] {
                let name = String::from_utf8_lossy(identifier)
                    .trim_end_matches(";1")
                    .to_owned();
                let full_path = if parent.is_empty() {
                    name.clone()
                } else {
                    format!("{parent}/{name}")
                };
                let is_directory = flags & 0x02 != 0;
                report.files.push(IsoFileEntry {
                    path: full_path.clone(),
                    extent_lba,
                    size_bytes: data_len,
                    is_directory,
                    flags,
                });
                if is_directory && report.files.len() < 100_000 {
                    pending.push((full_path, extent_lba, data_len, depth + 1));
                }
            }
            cursor = record_end;
        }
    }
    Ok(Some(report))
}

/// Extrai o executável indicado por SYSTEM.CNF de uma imagem ISO9660.
/// A extração é somente em memória; nenhum arquivo da imagem é modificado.
pub fn extract_psx_boot_executable(
    path: impl AsRef<Path>,
) -> Result<Option<(String, Vec<u8>)>, RecompilerError> {
    let path = path.as_ref();
    let bytes = fs::read(path).map_err(|error| io_at(path, error))?;
    extract_psx_boot_executable_from_bytes(path, &bytes)
}

pub fn extract_psx_boot_executable_from_bytes(
    path: &Path,
    bytes: &[u8],
) -> Result<Option<(String, Vec<u8>)>, RecompilerError> {
    extract_psx_boot_executable_from_bytes_at(path, bytes, 0)
}

fn extract_psx_boot_executable_from_bytes_at(
    path: &Path,
    bytes: &[u8],
    base_sector: usize,
) -> Result<Option<(String, Vec<u8>)>, RecompilerError> {
    let Some(layout) = detect_iso_layout_at(bytes, base_sector) else {
        return Ok(None);
    };
    let Some(report) = inspect_iso_bytes_at(path, bytes, base_sector)? else {
        return Ok(None);
    };
    let Some(system_cnf) = report
        .files
        .iter()
        .find(|file| !file.is_directory && file.path.eq_ignore_ascii_case("SYSTEM.CNF"))
    else {
        return Ok(None);
    };
    let system_bytes =
        read_iso_extent(bytes, layout, system_cnf.extent_lba, system_cnf.size_bytes)?;
    let system_text = String::from_utf8_lossy(&system_bytes);
    let boot_path = system_text.lines().find_map(|line| {
        let (key, value) = line.split_once('=')?;
        if !key.trim().eq_ignore_ascii_case("BOOT") && !key.trim().eq_ignore_ascii_case("BOOT2") {
            return None;
        }
        let mut value = value.trim().trim_matches('"').trim().to_owned();
        if let Some((_, tail)) = value.split_once(':') {
            value = tail.to_owned();
        }
        value = value.replace('\\', "/");
        Some(
            value
                .trim_start_matches('/')
                .trim_end_matches(";1")
                .to_ascii_uppercase(),
        )
    });
    let candidate = boot_path
        .as_deref()
        .and_then(|boot| {
            report
                .files
                .iter()
                .find(|file| !file.is_directory && file.path.to_ascii_uppercase() == boot)
                .or_else(|| {
                    report.files.iter().find(|file| {
                        !file.is_directory
                            && file
                                .path
                                .rsplit('/')
                                .next()
                                .is_some_and(|name| name.eq_ignore_ascii_case(boot))
                    })
                })
        })
        .or_else(|| {
            report
                .files
                .iter()
                .find(|file| !file.is_directory && file.path.to_ascii_uppercase().ends_with(".EXE"))
        });
    let Some(candidate) = candidate else {
        return Ok(None);
    };
    let executable = read_iso_extent(bytes, layout, candidate.extent_lba, candidate.size_bytes)?;
    if !executable.starts_with(b"PS-X EXE") {
        return Ok(None);
    }
    Ok(Some((candidate.path.clone(), executable)))
}

/// Localiza a faixa de dados de uma folha CUE e extrai o executável indicado por SYSTEM.CNF.
/// A faixa e a imagem referenciada são lidas sem alterar a mídia original.
pub fn extract_psx_boot_executable_from_cue(
    cue_path: impl AsRef<Path>,
) -> Result<Option<(String, Vec<u8>)>, RecompilerError> {
    let cue_path = cue_path.as_ref();
    let cue_bytes = fs::read(cue_path).map_err(|error| io_at(cue_path, error))?;
    let cue = inspect_cue(cue_path, &cue_bytes)?;
    let parent = cue_path.parent().unwrap_or_else(|| Path::new("."));
    for track in cue.tracks.iter().filter(|track| {
        track.file_exists && (track.mode.contains("MODE1") || track.mode.contains("MODE2"))
    }) {
        let image_path = safe_track_path(parent, &track.file).ok_or_else(|| {
            RecompilerError::InvalidFormat(format!(
                "referência de trilha insegura ou ausente na CUE: {}",
                track.file
            ))
        })?;
        let image_metadata =
            fs::metadata(&image_path).map_err(|error| io_at(&image_path, error))?;
        if image_metadata.len() > MAX_CONTAINER_BYTES {
            return Err(RecompilerError::InvalidConfiguration(format!(
                "faixa {} excede o limite de leitura de {} bytes",
                track.file, MAX_CONTAINER_BYTES
            )));
        }
        let image_bytes = fs::read(&image_path).map_err(|error| io_at(&image_path, error))?;
        let base_sector = track.index01_frames.unwrap_or(0) as usize;
        if let Some(executable) =
            extract_psx_boot_executable_from_bytes_at(&image_path, &image_bytes, base_sector)?
        {
            return Ok(Some((
                format!("{} (track {:02})", executable.0, track.number),
                executable.1,
            )));
        }
    }
    Ok(None)
}

pub fn detect_target_from_files(files: &[IsoFileEntry]) -> Option<ConsoleTarget> {
    let has_system_cnf = files
        .iter()
        .any(|f| f.path.eq_ignore_ascii_case("SYSTEM.CNF"));
    let has_psx_exe = files
        .iter()
        .any(|f| f.path.to_ascii_uppercase().ends_with(".EXE;1"));
    if has_system_cnf || has_psx_exe {
        Some(ConsoleTarget::Psx)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_msf_without_accepting_invalid_seconds_or_frames() {
        assert_eq!(parse_msf("00:02:15"), Some(165));
        assert_eq!(parse_msf("00:60:00"), None);
        assert_eq!(parse_msf("00:00:75"), None);
    }
    #[test]
    fn parses_quoted_file_names() {
        assert_eq!(
            parse_quoted_or_token("\"disc one.bin\" BINARY"),
            "disc one.bin"
        );
        assert_eq!(parse_quoted_or_token("disc.bin BINARY"), "disc.bin");
    }
    #[test]
    fn cue_track_paths_reject_parent_directory_escape() {
        assert!(safe_track_path(Path::new("."), "../outside.bin").is_none());
        assert!(safe_track_path(Path::new("."), "/tmp/outside.bin").is_none());
    }
    #[test]
    fn inspects_chd_v5_header_without_claiming_to_decompress_hunks() {
        let mut bytes = vec![0_u8; 124];
        bytes[..8].copy_from_slice(b"MComprHD");
        bytes[8..12].copy_from_slice(&124_u32.to_be_bytes());
        bytes[12..16].copy_from_slice(&5_u32.to_be_bytes());
        bytes[32..40].copy_from_slice(&(700_u64 * 1024 * 1024).to_be_bytes());
        bytes[56..60].copy_from_slice(&4096_u32.to_be_bytes());
        bytes[60..64].copy_from_slice(&2048_u32.to_be_bytes());

        let report = inspect_container_bytes("fixture.chd", &bytes).expect("CHD v5 válido");
        assert_eq!(report.kind, ContainerKind::ChdV5);
        assert_eq!(report.logical_sector_size, Some(2048));
        assert!(
            report
                .metadata
                .iter()
                .any(|item| item.contains("734003200"))
        );
        assert!(report.warnings.iter().any(|item| {
            item.contains("descompressão integral é executada no fluxo de análise PSX")
        }));
    }

    #[test]
    fn indexes_all_eight_pbp_sections_with_monotonic_offsets() {
        let mut bytes = vec![0_u8; 0x40];
        bytes[..4].copy_from_slice(b"\0PBP");
        bytes[4..8].copy_from_slice(&0x0001_0000_u32.to_le_bytes());
        for index in 0..8 {
            let offset = 0x28_u32;
            let start = 8 + index * 4;
            bytes[start..start + 4].copy_from_slice(&offset.to_le_bytes());
        }

        let report = inspect_container_bytes("fixture.pbp", &bytes).expect("PBP válido");
        assert_eq!(report.kind, ContainerKind::Pbp);
        assert_eq!(report.sections.len(), 8);
        assert_eq!(report.sections[0].0, "param.sfo");
        assert_eq!(report.sections[7].0, "data.psar");
    }

    #[test]
    fn psx_container_limit_covers_typical_cd_images() {
        assert!(MAX_CONTAINER_BYTES >= 700 * 1024 * 1024);
    }

    #[test]
    fn rejects_pbp_with_decreasing_or_out_of_range_offsets() {
        let mut b = vec![0u8; 0x28];
        b[..4].copy_from_slice(b"\0PBP");
        for i in 0..8 {
            let o = (0x28 + i * 4) as u32;
            b[8 + i * 4..12 + i * 4].copy_from_slice(&o.to_le_bytes());
        }
        assert!(inspect_pbp(Path::new("synthetic.PBP"), &b).is_err());
    }

    fn iso_record(extent: u32, size: u32, flags: u8, identifier: &[u8]) -> Vec<u8> {
        let padding = usize::from(identifier.len() % 2 == 0);
        let length = 33 + identifier.len() + padding;
        let mut record = vec![0u8; length];
        record[0] = length as u8;
        record[2..6].copy_from_slice(&extent.to_le_bytes());
        record[6..10].copy_from_slice(&extent.to_be_bytes());
        record[10..14].copy_from_slice(&size.to_le_bytes());
        record[14..18].copy_from_slice(&size.to_be_bytes());
        record[25] = flags;
        record[28..30].copy_from_slice(&1u16.to_le_bytes());
        record[30..32].copy_from_slice(&1u16.to_be_bytes());
        record[32] = identifier.len() as u8;
        record[33..33 + identifier.len()].copy_from_slice(identifier);
        record
    }

    fn synthetic_iso_with_psx_exe() -> (Vec<u8>, Vec<u8>) {
        let sector = 2048usize;
        let mut image = vec![0u8; 24 * sector];
        let pvd = 16 * sector;
        image[pvd] = 1;
        image[pvd + 1..pvd + 6].copy_from_slice(b"CD001");
        image[pvd + 6] = 1;
        image[pvd + 80..pvd + 84].copy_from_slice(&24u32.to_le_bytes());
        image[pvd + 84..pvd + 88].copy_from_slice(&24u32.to_be_bytes());
        image[pvd + 128..pvd + 130].copy_from_slice(&2048u16.to_le_bytes());
        image[pvd + 130..pvd + 132].copy_from_slice(&2048u16.to_be_bytes());
        let root_record = iso_record(20, 2048, 2, &[0]);
        image[pvd + 156..pvd + 156 + root_record.len()].copy_from_slice(&root_record);

        let mut system = b"BOOT = cdrom:\\GAME.EXE;1\r\n".to_vec();
        if system.is_empty() {
            system.push(0);
        }
        let mut exe = vec![0u8; 0x804];
        exe[..8].copy_from_slice(b"PS-X EXE");
        exe[0x10..0x14].copy_from_slice(&0x80010000u32.to_le_bytes());
        exe[0x18..0x1C].copy_from_slice(&0x80010000u32.to_le_bytes());
        exe[0x1C..0x20].copy_from_slice(&4u32.to_le_bytes());
        exe[0x800..0x804].copy_from_slice(&0u32.to_le_bytes()); // NOP

        let root = 20 * sector;
        let mut cursor = root;
        for record in [
            iso_record(20, 2048, 2, &[0]),
            iso_record(20, 2048, 2, &[1]),
            iso_record(21, system.len() as u32, 0, b"SYSTEM.CNF;1"),
            iso_record(22, exe.len() as u32, 0, b"GAME.EXE;1"),
        ] {
            image[cursor..cursor + record.len()].copy_from_slice(&record);
            cursor += record.len();
        }
        image[21 * sector..21 * sector + system.len()].copy_from_slice(&system);
        image[22 * sector..22 * sector + exe.len()].copy_from_slice(&exe);
        (image, exe)
    }

    #[test]
    fn extracts_boot_psx_executable_from_iso9660_system_cnf() {
        let (iso, expected) = synthetic_iso_with_psx_exe();
        let report = inspect_container_bytes(Path::new("disc.iso"), &iso).unwrap();
        assert_eq!(report.kind, ContainerKind::Iso9660);
        let extracted =
            extract_psx_boot_executable_from_bytes(Path::new("disc.iso"), &iso).unwrap();
        assert_eq!(extracted, Some(("GAME.EXE".into(), expected)));
    }

    #[test]
    fn detects_iso9660_in_2448_byte_cd_sectors_with_subchannel() {
        let sector_size = 2448usize;
        let mut image = vec![0_u8; 17 * sector_size];
        let sector = &mut image[16 * sector_size..17 * sector_size];
        sector[..12].copy_from_slice(&[
            0, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0,
        ]);
        sector[15] = 2;
        sector[24] = 1;
        sector[25..30].copy_from_slice(b"CD001");
        sector[30] = 1;

        let layout = detect_iso_layout_at(&image, 0).expect("ISO raw 2448");
        assert_eq!(layout.sector_size, 2448);
        assert_eq!(layout.user_offset, 24);
    }

    #[test]
    fn rejects_mode2_form2_as_iso_2048_byte_sector_layout() {
        let mut image = vec![0u8; 17 * 2352];
        let sector = &mut image[16 * 2352..17 * 2352];
        sector[..12].copy_from_slice(&[
            0, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0,
        ]);
        sector[15] = 2;
        sector[18] = 0x20;
        assert!(detect_iso_layout_at(&image, 0).is_none());
    }
}
