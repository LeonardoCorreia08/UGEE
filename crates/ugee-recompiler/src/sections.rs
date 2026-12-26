use crate::model::{ConsoleTarget, ProgramImage};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SectionDiagnosticSeverity {
    Warning,
    Error,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SectionDiagnostic {
    pub code: String,
    pub severity: SectionDiagnosticSeverity,
    pub section: Option<String>,
    pub message: String,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SectionAnalysisReport {
    pub file_size: u64,
    pub section_count: usize,
    pub executable_sections: usize,
    pub writable_sections: usize,
    pub file_backed_bytes: u64,
    pub memory_bytes: u64,
    pub diagnostics: Vec<SectionDiagnostic>,
}

/// Valida os intervalos de arquivo/memória e as permissões declaradas pelas
/// seções sem tentar reinterpretar os mapeamentos específicos de cada console.
pub fn analyze_sections(image: &ProgramImage, file_size: u64) -> SectionAnalysisReport {
    let mut report = SectionAnalysisReport {
        file_size,
        section_count: image.sections.len(),
        ..SectionAnalysisReport::default()
    };
    let mut file_ranges: Vec<(u64, u64, String)> = Vec::new();
    let mut memory_ranges: Vec<(u64, u64, String)> = Vec::new();
    let mut entry_is_executable = false;

    for section in &image.sections {
        let name = section.name.clone();
        if section.executable {
            report.executable_sections += 1;
            if image.target == ConsoleTarget::Psx {
                let entry_physical = u32::try_from(image.entry_point)
                    .ok()
                    .and_then(crate::platforms::psx::memory::psx_virtual_to_physical)
                    .map(u64::from);
                let section_physical = u32::try_from(section.virtual_address)
                    .ok()
                    .and_then(crate::platforms::psx::memory::psx_virtual_to_physical)
                    .map(u64::from);
                let entry_matches = match (entry_physical, section_physical) {
                    (Some(entry), Some(start)) => start
                        .checked_add(section.memory_size)
                        .is_some_and(|end| entry >= start && entry < end),
                    _ => section
                        .virtual_address
                        .checked_add(section.memory_size)
                        .is_some_and(|end| {
                            image.entry_point >= section.virtual_address && image.entry_point < end
                        }),
                };
                entry_is_executable |= entry_matches;
            } else if image.target == ConsoleTarget::Atari2600 {
                entry_is_executable |= section
                    .virtual_address
                    .checked_add(section.memory_size)
                    .is_some_and(|end| {
                        image.entry_point >= section.virtual_address && image.entry_point < end
                    });
            }
        }
        if section.writable {
            report.writable_sections += 1;
        }
        report.file_backed_bytes = report.file_backed_bytes.saturating_add(section.file_size);
        report.memory_bytes = report.memory_bytes.saturating_add(section.memory_size);

        if name.trim().is_empty() {
            report.diagnostics.push(SectionDiagnostic {
                code: "SECTION_EMPTY_NAME".into(),
                severity: SectionDiagnosticSeverity::Warning,
                section: None,
                message: "Seção sem nome identificável.".into(),
            });
        }
        if section.file_size > 0 {
            match section.file_offset.checked_add(section.file_size) {
                None => report.diagnostics.push(SectionDiagnostic {
                    code: "SECTION_FILE_RANGE_OVERFLOW".into(),
                    severity: SectionDiagnosticSeverity::Error,
                    section: Some(name.clone()),
                    message: "Intervalo da seção excede o limite numérico de offsets.".into(),
                }),
                Some(end) => {
                    if end > file_size {
                        report.diagnostics.push(SectionDiagnostic {
                            code: "SECTION_FILE_RANGE_OUT_OF_BOUNDS".into(), severity: SectionDiagnosticSeverity::Error,
                            section: Some(name.clone()), message: format!("A seção termina em 0x{end:X}, além do arquivo de 0x{file_size:X} bytes."),
                        });
                    }
                    file_ranges.push((section.file_offset, end, name.clone()));
                }
            }
            if section.file_size > section.memory_size {
                report.diagnostics.push(SectionDiagnostic {
                    code: "SECTION_FILE_SIZE_EXCEEDS_MEMORY".into(),
                    severity: SectionDiagnosticSeverity::Warning,
                    section: Some(name.clone()),
                    message:
                        "Tamanho inicializado no arquivo supera o tamanho declarado em memória."
                            .into(),
                });
            }
        }
        if section.memory_size > 0 {
            match section.virtual_address.checked_add(section.memory_size) {
                None => report.diagnostics.push(SectionDiagnostic {
                    code: "SECTION_MEMORY_RANGE_OVERFLOW".into(),
                    severity: SectionDiagnosticSeverity::Error,
                    section: Some(name.clone()),
                    message: "Intervalo virtual da seção excede o limite numérico de endereços."
                        .into(),
                }),
                Some(end) => {
                    let (start, end) = if image.target == ConsoleTarget::Psx {
                        if let Some(physical) = u32::try_from(section.virtual_address)
                            .ok()
                            .and_then(crate::platforms::psx::memory::psx_virtual_to_physical)
                            .map(u64::from)
                        {
                            match physical.checked_add(section.memory_size) {
                                Some(physical_end) => (physical, physical_end),
                                None => (section.virtual_address, end),
                            }
                        } else {
                            (section.virtual_address, end)
                        }
                    } else {
                        (section.virtual_address, end)
                    };
                    memory_ranges.push((start, end, name.clone()));
                }
            }
        }
        if section.executable && section.writable {
            report.diagnostics.push(SectionDiagnostic {
                code: "SECTION_WRITE_EXECUTE".into(),
                severity: SectionDiagnosticSeverity::Warning,
                section: Some(name.clone()),
                message: "Seção declarada simultaneamente gravável e executável.".into(),
            });
        }
        if section.file_size == 0 && section.memory_size == 0 {
            report.diagnostics.push(SectionDiagnostic {
                code: "SECTION_EMPTY_RANGE".into(),
                severity: SectionDiagnosticSeverity::Warning,
                section: Some(name),
                message: "Seção não ocupa espaço no arquivo nem em memória.".into(),
            });
        }
    }

    file_ranges.sort_by_key(|range| (range.0, range.1));
    for left_index in 0..file_ranges.len() {
        let (left_start, left_end, left_name) = &file_ranges[left_index];
        for (right_start, right_end, right_name) in file_ranges.iter().skip(left_index + 1) {
            if right_start >= left_end {
                break;
            }
            if right_start < left_end && left_start < right_end {
                report.diagnostics.push(SectionDiagnostic {
                    code: "SECTION_FILE_OVERLAP".into(),
                    severity: SectionDiagnosticSeverity::Warning,
                    section: Some(right_name.clone()),
                    message: format!(
                        "A seção '{right_name}' sobrepõe o intervalo de arquivo de '{left_name}'."
                    ),
                });
            }
        }
    }

    memory_ranges.sort_by_key(|range| (range.0, range.1));
    for left_index in 0..memory_ranges.len() {
        let (left_start, left_end, left_name) = &memory_ranges[left_index];
        for (right_start, right_end, right_name) in memory_ranges.iter().skip(left_index + 1) {
            if right_start >= left_end {
                break;
            }
            if right_start < left_end && left_start < right_end {
                report.diagnostics.push(SectionDiagnostic {
                    code: "SECTION_MEMORY_OVERLAP".into(),
                    severity: SectionDiagnosticSeverity::Warning,
                    section: Some(right_name.clone()),
                    message: format!(
                        "A seção '{right_name}' sobrepõe o intervalo virtual de '{left_name}'."
                    ),
                });
            }
        }
    }

    // O endereço SNES é mapeado por bancos/janelas e não é linear em relação
    // ao único segmento de ROM. A checagem direta de entrada vale para PS-X EXE.
    if matches!(image.target, ConsoleTarget::Psx | ConsoleTarget::Atari2600)
        && image.entry_point != 0
        && !entry_is_executable
    {
        report.diagnostics.push(SectionDiagnostic {
            code: "ENTRY_POINT_NOT_EXECUTABLE".into(),
            severity: SectionDiagnosticSeverity::Warning,
            section: None,
            message: format!(
                "O ponto de entrada 0x{:08X} não pertence a uma seção executável declarada.",
                image.entry_point
            ),
        });
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ExecutableSection, ProgramImage};

    fn image(sections: Vec<ExecutableSection>, entry: u64) -> ProgramImage {
        ProgramImage {
            target: ConsoleTarget::Psx,
            entry_point: entry,
            sections,
            warnings: Vec::new(),
            source_sha256: String::new(),
        }
    }
    fn section(
        name: &str,
        file_offset: u64,
        file_size: u64,
        address: u64,
        memory_size: u64,
        executable: bool,
        writable: bool,
    ) -> ExecutableSection {
        ExecutableSection {
            name: name.into(),
            file_offset,
            file_size,
            virtual_address: address,
            memory_size,
            executable,
            writable,
            notes: Vec::new(),
        }
    }

    #[test]
    fn accepts_a_well_formed_text_and_bss_layout() {
        let report = analyze_sections(
            &image(
                vec![
                    section("text", 0x800, 0x100, 0x8001_0000, 0x100, true, false),
                    section("bss", 0, 0, 0x8002_0000, 0x80, false, true),
                ],
                0x8001_0000,
            ),
            0x900,
        );
        assert!(report.diagnostics.is_empty());
        assert_eq!(report.executable_sections, 1);
        assert_eq!(report.memory_bytes, 0x180);
    }

    #[test]
    fn reports_file_and_memory_overflows() {
        let report = analyze_sections(
            &image(
                vec![section("text", 0x80, 0x100, u64::MAX - 3, 16, true, false)],
                0,
            ),
            0x100,
        );
        assert!(
            report
                .diagnostics
                .iter()
                .any(|item| item.code == "SECTION_FILE_RANGE_OUT_OF_BOUNDS")
        );
        assert!(
            report
                .diagnostics
                .iter()
                .any(|item| item.code == "SECTION_MEMORY_RANGE_OVERFLOW")
        );
    }

    #[test]
    fn reports_overlapping_file_ranges() {
        let report = analyze_sections(
            &image(
                vec![
                    section("text", 0x100, 0x80, 0x8001_0000, 0x80, true, false),
                    section("data", 0x140, 0x40, 0x8002_0000, 0x40, false, true),
                ],
                0x8001_0000,
            ),
            0x300,
        );
        assert!(
            report
                .diagnostics
                .iter()
                .any(|item| item.code == "SECTION_FILE_OVERLAP")
        );
    }

    #[test]
    fn reports_overlapping_sections_and_non_executable_entry() {
        let report = analyze_sections(
            &image(
                vec![
                    section("text", 0, 0x20, 0x8001_0000, 0x40, true, false),
                    section("data", 0x20, 0x20, 0x8001_0020, 0x40, false, true),
                ],
                0x8002_0000,
            ),
            0x40,
        );
        assert!(
            report
                .diagnostics
                .iter()
                .any(|item| item.code == "SECTION_MEMORY_OVERLAP")
        );
        assert!(
            report
                .diagnostics
                .iter()
                .any(|item| item.code == "ENTRY_POINT_NOT_EXECUTABLE")
        );
    }
}
