use crate::{
    backend::NativeCode,
    error::{io_at, RecompilerError},
    model::{AnalysisReport, ConsoleTarget, IrFunction, Symbol},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PackagedBlock {
    pub guest_entry: u64,
    pub native_offset: u64,
    pub native_entry_offset: u64,
    pub native_size: u64,
    pub block_id: u32,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FallbackBlock {
    pub guest_entry: u64,
    pub block_id: u32,
    pub reason: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PackageManifest {
    pub format: String,
    pub format_version: u32,
    pub target: ConsoleTarget,
    pub source_path: String,
    pub source_sha256: String,
    pub executable_sha256: String,
    pub native_architecture: String,
    pub native_abi: String,
    pub block_count: usize,
    pub fallback_block_count: usize,
    pub native_code_size: u64,
    pub native_code_sha256: String,
    pub runtime_dispatch_required: bool,
    pub supported_pipeline: String,
    pub warnings: Vec<String>,
}

pub struct PackageInput<'a> {
    pub output: &'a Path,
    pub source: &'a Path,
    pub analysis: &'a AnalysisReport,
    pub blocks: &'a [(u32, IrFunction, NativeCode)],
    pub fallback_blocks: &'a [FallbackBlock],
    pub abi_name: &'a str,
    pub pipeline_name: &'a str,
    pub link_report_json: Option<&'a str>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PackageValidationReport {
    pub target: ConsoleTarget,
    pub native_block_count: usize,
    pub fallback_block_count: usize,
    pub native_code_size: u64,
    pub native_code_sha256: String,
    pub checks: Vec<String>,
}

pub fn write_package(input: PackageInput<'_>) -> Result<PathBuf, RecompilerError> {
    if input.blocks.is_empty() {
        return Err(RecompilerError::InvalidConfiguration(
            "não é possível empacotar sem ao menos um bloco nativo".into(),
        ));
    }
    if input.output.exists() {
        return Err(RecompilerError::InvalidConfiguration(format!(
            "diretório de saída já existe; nada foi sobrescrito: {}",
            input.output.display()
        )));
    }

    let source_path = input.source.canonicalize().map_err(|error| io_at(input.source, error))?;
    let original_source_sha256 = sha256_file(&source_path)?;
    let parent = input.output
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent).map_err(|error| io_at(parent, error))?;
    let canonical_parent = parent.canonicalize().map_err(|error| io_at(parent, error))?;
    let output_name = input.output.file_name().ok_or_else(|| {
        RecompilerError::InvalidConfiguration("o diretório de saída precisa ter um nome".into())
    })?;
    let final_output = canonical_parent.join(output_name);
    if final_output.exists() {
        return Err(RecompilerError::InvalidConfiguration(format!(
            "diretório de saída já existe; nada foi sobrescrito: {}",
            final_output.display()
        )));
    }
    if source_path.starts_with(&final_output) {
        return Err(RecompilerError::InvalidConfiguration(
            "a origem não pode ficar dentro do diretório de saída".into(),
        ));
    }

    let staging_name = format!(".{}.ugee-staging-{}", output_name.to_string_lossy(), std::process::id());
    let staging = canonical_parent.join(staging_name);
    if staging.exists() {
        return Err(RecompilerError::InvalidConfiguration(format!(
            "diretório temporário de empacotamento já existe: {}",
            staging.display()
        )));
    }
    fs::create_dir(&staging).map_err(|error| io_at(&staging, error))?;

    let result = (|| {
        let mut native = Vec::new();
        let mut index = Vec::new();
        let mut block_ids = std::collections::HashSet::new();
        let mut entry_points = std::collections::HashSet::new();
        let expected_abi = input.abi_name;

        for (block_id, ir, code) in input.blocks {
            crate::optimize::validate_ir(ir)?;
            if !block_ids.insert(*block_id) {
                return Err(RecompilerError::InvalidFormat(format!(
                    "ID de bloco duplicado no pacote: {block_id}"
                )));
            }
            if ir.entry != code.guest_entry {
                return Err(RecompilerError::InvalidFormat(format!(
                    "entrada da IR 0x{:X} diverge da entrada do código nativo 0x{:X}",
                    ir.entry, code.guest_entry
                )));
            }
            if code.guest_target != input.analysis.target {
                return Err(RecompilerError::InvalidFormat(format!(
                    "bloco {block_id} pertence a {:?}, mas a análise é {:?}",
                    code.guest_target, input.analysis.target
                )));
            }
            if code.architecture != "x86_64" || code.code.is_empty() {
                return Err(RecompilerError::InvalidFormat(format!(
                    "bloco {block_id} não possui código x86-64 válido"
                )));
            }
            if code.entry_offset >= code.code.len() as u64 {
                return Err(RecompilerError::InvalidFormat(format!(
                    "offset de entrada do bloco {block_id} está fora do código nativo"
                )));
            }
            let actual_abi = match code.abi {
                crate::backend::HostAbi::WindowsX64 => "windows_x64",
                crate::backend::HostAbi::SystemV => "system_v",
            };
            if actual_abi != expected_abi {
                return Err(RecompilerError::InvalidFormat(format!(
                    "ABI do bloco {block_id} ({actual_abi}) diverge da ABI do pacote ({expected_abi})"
                )));
            }
            if code.guest_entry > u32::MAX as u64 {
                return Err(RecompilerError::InvalidFormat(format!(
                    "PC convidado 0x{:X} excede o campo de despacho de 32 bits", code.guest_entry
                )));
            }
            if !entry_points.insert(code.guest_entry) {
                return Err(RecompilerError::InvalidFormat(format!(
                    "mais de um bloco possui o PC de entrada 0x{:X}", code.guest_entry
                )));
            }
            let offset = u64::try_from(native.len()).map_err(|_| {
                RecompilerError::InvalidFormat("blob nativo excede 64 bits".into())
            })?;
            native.extend_from_slice(&code.code);
            index.push(PackagedBlock {
                guest_entry: code.guest_entry,
                native_offset: offset,
                native_entry_offset: code.entry_offset,
                native_size: code.code.len() as u64,
                block_id: *block_id,
            });
        }
        index.sort_by_key(|block| block.guest_entry);

        for block in input.fallback_blocks {
            if block.guest_entry > u32::MAX as u64 {
                return Err(RecompilerError::InvalidFormat(format!(
                    "PC de fallback 0x{:X} excede 32 bits", block.guest_entry
                )));
            }
            if !block_ids.insert(block.block_id) {
                return Err(RecompilerError::InvalidFormat(format!(
                    "ID de bloco duplicado entre código nativo e fallback: {}", block.block_id
                )));
            }
            if !entry_points.insert(block.guest_entry) {
                return Err(RecompilerError::InvalidFormat(format!(
                    "mais de um bloco possui o PC de entrada 0x{:X}", block.guest_entry
                )));
            }
        }

        let native_digest = sha256_hex(&native);
        let first_code = input.blocks.first().map(|(_, _, code)| code);
        let architecture = first_code
            .map(|code| code.architecture.clone())
            .unwrap_or_else(|| "x86_64".into());
        let mut warnings: Vec<String> = input.blocks
            .iter()
            .flat_map(|(_, ir, code)| ir.warnings.iter().chain(code.warnings.iter()).cloned())
            .collect();
        warnings.extend(input.fallback_blocks.iter().map(|block| {
            format!(
                "Bloco {} em 0x{:X} será executado pelo interpretador de referência: {}",
                block.block_id, block.guest_entry, block.reason
            )
        }));
        warnings.sort();
        warnings.dedup();

        let manifest = PackageManifest {
            format: "UGEE-NATIVE-BLOCKS".into(),
            format_version: 3,
            target: input.analysis.target,
            source_path: source_path.to_string_lossy().into_owned(),
            source_sha256: original_source_sha256,
            executable_sha256: input.analysis.program_image.source_sha256.clone(),
            native_architecture: architecture,
            native_abi: input.abi_name.into(),
            block_count: index.len(),
            fallback_block_count: input.fallback_blocks.len(),
            native_code_size: native.len() as u64,
            native_code_sha256: native_digest,
            runtime_dispatch_required: true,
            supported_pipeline: input.pipeline_name.into(),
            warnings,
        };

        write_bytes(&staging, "native_blocks.bin", &native)?;
        write_json(&staging, "analysis.json", input.analysis)?;
        let irs: Vec<&IrFunction> = input.blocks.iter().map(|(_, ir, _)| ir).collect();
        write_json(&staging, "ir_functions.json", &irs)?;
        write_json(&staging, "symbols.json", &input.analysis.symbols)?;
        write_json(&staging, "native_blocks.json", &index)?;
        write_json(&staging, "fallback_blocks.json", input.fallback_blocks)?;
        write_json(&staging, "manifest.json", &manifest)?;
        if let Some(link) = input.link_report_json {
            write_text(&staging, "link_report.json", link)?;
        }
        write_text(&staging, "runtime_context.h", RUNTIME_HEADER)?;
        write_text(&staging, "runtime_dispatch.h", RUNTIME_DISPATCH_HEADER)?;
        write_text(&staging, "runtime_dispatch.c", &render_dispatcher(&index))?;
        write_text(&staging, "runtime_loader.h", RUNTIME_LOADER_HEADER)?;
        write_text(&staging, "runtime_loader.c", RUNTIME_LOADER_SOURCE)?;
        write_text(&staging, "LEIA-ME.txt", PACKAGE_README)?;

        validate_package_directory(&staging)?;
        Ok(())
    })();

    if let Err(error) = result {
        let _ = fs::remove_dir_all(&staging);
        return Err(error);
    }
    if let Err(error) = fs::rename(&staging, &final_output) {
        let _ = fs::remove_dir_all(&staging);
        return Err(io_at(&final_output, error));
    }
    Ok(final_output)
}

/// Reabre e valida os artefatos produzidos pelo empacotador antes de liberá-los
/// ao runtime ou ao usuário.
pub fn validate_package_directory(directory: impl AsRef<Path>) -> Result<PackageValidationReport, RecompilerError> {
    let directory = directory.as_ref();
    let read_json = |name: &str| -> Result<serde_json::Value, RecompilerError> {
        let path = directory.join(name);
        let bytes = fs::read(&path).map_err(|error| io_at(&path, error))?;
        serde_json::from_slice(&bytes).map_err(|error| {
            RecompilerError::InvalidFormat(format!("JSON inválido em {name}: {error}"))
        })
    };
    let manifest: PackageManifest = serde_json::from_value(read_json("manifest.json")?)
        .map_err(|error| RecompilerError::InvalidFormat(format!("manifest.json inválido: {error}")))?;
    if manifest.format != "UGEE-NATIVE-BLOCKS" || manifest.format_version != 3 {
        return Err(RecompilerError::InvalidFormat("formato/versão do pacote UGEE não reconhecido".into()));
    }
    let is_sha256 = |value: &str| value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit());
    if manifest.native_architecture != "x86_64"
        || !matches!(manifest.native_abi.as_str(), "windows_x64" | "system_v")
        || !manifest.runtime_dispatch_required
        || !is_sha256(&manifest.source_sha256)
        || !is_sha256(&manifest.executable_sha256)
        || !is_sha256(&manifest.native_code_sha256)
    {
        return Err(RecompilerError::InvalidFormat("arquitetura, ABI ou requisito de dispatcher do manifesto é inválido".into()));
    }

    let analysis: AnalysisReport = serde_json::from_value(read_json("analysis.json")?)
        .map_err(|error| RecompilerError::InvalidFormat(format!("analysis.json inválido: {error}")))?;
    if analysis.target != manifest.target || analysis.program_image.target != manifest.target
        || analysis.program_image.source_sha256 != manifest.executable_sha256
    {
        return Err(RecompilerError::InvalidFormat(
            "alvo ou hash do executável diverge entre manifesto e análise".into(),
        ));
    }
    let symbols: Vec<Symbol> = serde_json::from_value(read_json("symbols.json")?)
        .map_err(|error| RecompilerError::InvalidFormat(format!("symbols.json inválido: {error}")))?;
    if symbols != analysis.symbols {
        return Err(RecompilerError::InvalidFormat(
            "symbols.json diverge da lista de símbolos em analysis.json".into(),
        ));
    }

    let native_path = directory.join("native_blocks.bin");
    let native = fs::read(&native_path).map_err(|error| io_at(&native_path, error))?;
    let native_hash = sha256_hex(&native);
    if native.len() as u64 != manifest.native_code_size || native_hash != manifest.native_code_sha256 {
        return Err(RecompilerError::InvalidFormat("tamanho ou SHA-256 de native_blocks.bin diverge do manifesto".into()));
    }

    let blocks: Vec<PackagedBlock> = serde_json::from_value(read_json("native_blocks.json")?)
        .map_err(|error| RecompilerError::InvalidFormat(format!("native_blocks.json inválido: {error}")))?;
    let fallback: Vec<FallbackBlock> = serde_json::from_value(read_json("fallback_blocks.json")?)
        .map_err(|error| RecompilerError::InvalidFormat(format!("fallback_blocks.json inválido: {error}")))?;
    let irs: Vec<IrFunction> = serde_json::from_value(read_json("ir_functions.json")?)
        .map_err(|error| RecompilerError::InvalidFormat(format!("ir_functions.json inválido: {error}")))?;
    if blocks.len() != manifest.block_count || fallback.len() != manifest.fallback_block_count {
        return Err(RecompilerError::InvalidFormat("contagem de blocos diverge do manifesto".into()));
    }
    if irs.len() != blocks.len() {
        return Err(RecompilerError::InvalidFormat("quantidade de funções IR diverge do índice nativo".into()));
    }
    if blocks.windows(2).any(|pair| pair[0].guest_entry >= pair[1].guest_entry) {
        return Err(RecompilerError::InvalidFormat("índice de blocos nativos não está ordenado ou contém PC duplicado".into()));
    }

    let mut all_entries = std::collections::HashSet::new();
    let mut all_ids = std::collections::HashSet::new();
    let mut ranges = Vec::with_capacity(blocks.len());
    for block in &blocks {
        if block.native_size == 0
            || block.native_entry_offset >= block.native_size
            || block.native_offset.checked_add(block.native_size).is_none_or(|end| end > native.len() as u64)
        {
            return Err(RecompilerError::InvalidFormat(format!(
                "intervalo do bloco {} está fora de native_blocks.bin", block.block_id
            )));
        }
        if !all_entries.insert(block.guest_entry) || !all_ids.insert(block.block_id) {
            return Err(RecompilerError::InvalidFormat("PC ou ID de bloco duplicado no pacote".into()));
        }
        ranges.push((block.native_offset, block.native_offset + block.native_size));
    }
    ranges.sort_unstable();
    if ranges.windows(2).any(|pair| pair[0].1 > pair[1].0) {
        return Err(RecompilerError::InvalidFormat("intervalos de código nativo se sobrepõem".into()));
    }
    for block in &fallback {
        if block.guest_entry > u32::MAX as u64 {
            return Err(RecompilerError::InvalidFormat(format!(
                "PC de fallback excede 32 bits: 0x{:X}", block.guest_entry
            )));
        }
        if !all_entries.insert(block.guest_entry) || !all_ids.insert(block.block_id) {
            return Err(RecompilerError::InvalidFormat("PC ou ID de bloco duplicado entre nativo e fallback".into()));
        }
    }
    let block_ids_by_entry: std::collections::HashMap<u64, u32> = blocks
        .iter()
        .map(|block| (block.guest_entry, block.block_id))
        .collect();
    let block_entries: std::collections::HashSet<u64> = block_ids_by_entry.keys().copied().collect();
    let mut ir_entries = std::collections::HashSet::new();
    for ir in &irs {
        crate::optimize::validate_ir(ir)?;
        let block_id_matches = block_ids_by_entry
            .get(&ir.entry)
            .is_some_and(|block_id| ir.block_ids.contains(block_id));
        if !block_entries.contains(&ir.entry) || !block_id_matches || !ir_entries.insert(ir.entry) {
            return Err(RecompilerError::InvalidFormat(format!(
                "função IR '{}' não possui entrada única no índice nativo", ir.name
            )));
        }
    }
    if ir_entries != block_entries {
        return Err(RecompilerError::InvalidFormat(
            "as entradas das funções IR não correspondem exatamente ao índice nativo".into()
        ));
    }

    // Os demais documentos e fontes C também precisam existir e ser legíveis.
    for name in [
        "analysis.json", "symbols.json", "runtime_context.h", "runtime_dispatch.h",
        "runtime_dispatch.c", "runtime_loader.h", "runtime_loader.c", "LEIA-ME.txt",
    ] {
        let path = directory.join(name);
        let bytes = fs::read(&path).map_err(|error| io_at(&path, error))?;
        if bytes.is_empty() {
            return Err(RecompilerError::InvalidFormat(format!("artefato obrigatório vazio: {name}")));
        }
        if name.ends_with(".json") {
            serde_json::from_slice::<serde_json::Value>(&bytes).map_err(|error| {
                RecompilerError::InvalidFormat(format!("JSON inválido em {name}: {error}"))
            })?;
        }
    }

    let link_report_path = directory.join("link_report.json");
    if link_report_path.exists() {
        let bytes = fs::read(&link_report_path).map_err(|error| io_at(&link_report_path, error))?;
        serde_json::from_slice::<serde_json::Value>(&bytes).map_err(|error| {
            RecompilerError::InvalidFormat(format!("JSON inválido em link_report.json: {error}"))
        })?;
    }

    Ok(PackageValidationReport {
        target: manifest.target,
        native_block_count: blocks.len(),
        fallback_block_count: fallback.len(),
        native_code_size: native.len() as u64,
        native_code_sha256: native_hash,
        checks: vec![
            "manifesto e versão conferidos".into(),
            "alvo, análise e símbolos consistentes".into(),
            "SHA-256 e tamanho do blob nativo conferidos".into(),
            "índice de blocos, offsets e intervalos conferidos".into(),
            "funções IR validadas".into(),
            "arquivos do runtime e documentos conferidos".into(),
        ],
    })
}

pub(crate) fn sha256_file(path: &Path) -> Result<String, RecompilerError> {
    let mut file = fs::File::open(path).map_err(|error| io_at(path, error))?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 1024 * 1024];
    loop {
        let read = file.read(&mut buffer).map_err(|error| io_at(path, error))?;
        if read == 0 { break; }
        hasher.update(&buffer[..read]);
    }
    Ok(hasher.finalize().iter().map(|byte| format!("{byte:02x}")).collect())
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn render_dispatcher(blocks: &[PackagedBlock]) -> String {
    let mut table = String::new();
    if blocks.is_empty() {
        table.push_str("    { 0u, 0u, 0u, 0u, 0u },\n");
    } else {
        // A tabela C precisa ser ordenada mesmo quando a função é chamada
        // diretamente por testes ou por outros consumidores internos.
        let mut ordered: Vec<&PackagedBlock> = blocks.iter().collect();
        ordered.sort_by_key(|block| block.guest_entry);
        for block in ordered {
            table.push_str(&format!(
                "    {{ UINT32_C(0x{:08X}), UINT64_C({}), UINT64_C({}), UINT64_C({}), UINT32_C({}) }},\n",
                block.guest_entry as u32, block.native_offset, block.native_entry_offset, block.native_size, block.block_id
            ));
        }
    }
    DISPATCHER_TEMPLATE
        .replace("@BLOCK_TABLE@", &table)
        .replace("@BLOCK_COUNT@", &blocks.len().to_string())
}

fn write_bytes(directory: &Path, name: &str, bytes: &[u8]) -> Result<(), RecompilerError> {
    let path = directory.join(name);
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .map_err(|error| io_at(&path, error))?;
    file.write_all(bytes).map_err(|error| io_at(&path, error))?;
    file.sync_all().map_err(|error| io_at(&path, error))?;
    Ok(())
}

fn write_text(directory: &Path, name: &str, text: &str) -> Result<(), RecompilerError> {
    write_bytes(directory, name, text.as_bytes())
}

fn write_json<T: Serialize + ?Sized>(directory: &Path, name: &str, value: &T) -> Result<(), RecompilerError> {
    let json = serde_json::to_vec_pretty(value).map_err(|error| {
        RecompilerError::InvalidFormat(format!("falha ao serializar {name}: {error}"))
    })?;
    write_bytes(directory, name, &json)
}

const RUNTIME_HEADER: &str = r#"#ifndef UGEE_GUEST_CONTEXT_H
#define UGEE_GUEST_CONTEXT_H
#include <stdint.h>
#include <stddef.h>

#define UGEE_NATIVE_FALLBACK_SENTINEL UINT32_MAX
#define UGEE_RUNTIME_RESERVED_REGISTER 39u

typedef struct UgeeGuestContext {
    uint8_t *memory;          /* offset 0: memória convidada */
    uint64_t memory_length;   /* offset 8: tamanho acessível */
    uint64_t registers[40];   /* offset 16: registradores definidos pelo manifesto */
} UgeeGuestContext;

typedef uint32_t (*UgeeNativeBlock)(UgeeGuestContext *context);

#endif
"#;

const RUNTIME_DISPATCH_HEADER: &str = r#"#ifndef UGEE_RUNTIME_DISPATCH_H
#define UGEE_RUNTIME_DISPATCH_H
#include <stddef.h>
#include <stdint.h>
#include "runtime_context.h"

typedef enum UgeeFallbackAction {
    UGEE_FALLBACK_UNHANDLED = 0,
    UGEE_FALLBACK_CONTINUE = 1,
    UGEE_FALLBACK_HALT = 2
} UgeeFallbackAction;

typedef enum UgeeRunStatus {
    UGEE_RUN_STEP_LIMIT = 0,
    UGEE_RUN_HALTED = 1,
    UGEE_RUN_FALLBACK_REQUIRED = 2,
    UGEE_RUN_INVALID_NATIVE_IMAGE = 3
} UgeeRunStatus;

typedef UgeeFallbackAction (*UgeeReferenceStep)(
    UgeeGuestContext *context,
    uint32_t guest_pc,
    uint32_t *next_pc,
    void *user_data
);

typedef struct UgeeRunResult {
    UgeeRunStatus status;
    uint32_t guest_pc;
    uint64_t steps;
} UgeeRunResult;

UgeeRunResult ugee_run_native_blocks(
    UgeeGuestContext *context,
    const uint8_t *native_image,
    size_t native_image_size,
    uint32_t initial_pc,
    uint64_t maximum_steps,
    UgeeReferenceStep reference_step,
    void *user_data
);

#endif
"#;

const DISPATCHER_TEMPLATE: &str = r#"#include "runtime_dispatch.h"
#include <limits.h>
#include <stdint.h>

typedef struct UgeeDispatchEntry {
    uint32_t guest_pc;
    uint64_t native_offset;
    uint64_t native_entry_offset;
    uint64_t native_size;
    uint32_t block_id;
} UgeeDispatchEntry;

static const UgeeDispatchEntry g_ugee_blocks[] = {
@BLOCK_TABLE@};
static const size_t g_ugee_block_count = @BLOCK_COUNT@u;

static const UgeeDispatchEntry *ugee_find_block(uint32_t guest_pc) {
    size_t low = 0;
    size_t high = g_ugee_block_count;
    while (low < high) {
        const size_t middle = low + (high - low) / 2;
        if (g_ugee_blocks[middle].guest_pc < guest_pc) {
            low = middle + 1;
        } else {
            high = middle;
        }
    }
    if (low < g_ugee_block_count && g_ugee_blocks[low].guest_pc == guest_pc) {
        return &g_ugee_blocks[low];
    }
    return NULL;
}

static UgeeRunResult ugee_result(UgeeRunStatus status, uint32_t pc, uint64_t steps) {
    UgeeRunResult result;
    result.status = status;
    result.guest_pc = pc;
    result.steps = steps;
    return result;
}

static int ugee_run_reference(
    UgeeGuestContext *context,
    uint32_t pc,
    uint32_t *next_pc,
    UgeeReferenceStep reference_step,
    void *user_data,
    UgeeRunResult *result,
    uint64_t steps
) {
    if (reference_step == NULL) {
        *result = ugee_result(UGEE_RUN_FALLBACK_REQUIRED, pc, steps);
        return 0;
    }
    const UgeeFallbackAction action = reference_step(context, pc, next_pc, user_data);
    if (action == UGEE_FALLBACK_CONTINUE) {
        return 1;
    }
    if (action == UGEE_FALLBACK_HALT) {
        *result = ugee_result(UGEE_RUN_HALTED, pc, steps + 1);
        return 0;
    }
    *result = ugee_result(UGEE_RUN_FALLBACK_REQUIRED, pc, steps);
    return 0;
}

UgeeRunResult ugee_run_native_blocks(
    UgeeGuestContext *context,
    const uint8_t *native_image,
    size_t native_image_size,
    uint32_t initial_pc,
    uint64_t maximum_steps,
    UgeeReferenceStep reference_step,
    void *user_data
) {
    if (context == NULL) {
        return ugee_result(UGEE_RUN_INVALID_NATIVE_IMAGE, initial_pc, 0);
    }
    uint32_t pc = initial_pc;
    uint64_t steps = 0;
    while (steps < maximum_steps) {
        const UgeeDispatchEntry *entry = ugee_find_block(pc);
        if (entry == NULL) {
            uint32_t next_pc = pc;
            UgeeRunResult result;
            if (!ugee_run_reference(context, pc, &next_pc, reference_step, user_data, &result, steps)) {
                return result;
            }
            pc = next_pc;
            ++steps;
            continue;
        }
        if (native_image == NULL || entry->native_offset > (uint64_t)native_image_size
            || entry->native_size > (uint64_t)native_image_size - entry->native_offset
            || entry->native_entry_offset >= entry->native_size) {
            return ugee_result(UGEE_RUN_INVALID_NATIVE_IMAGE, pc, steps);
        }
        const uintptr_t address = (uintptr_t)native_image + (uintptr_t)entry->native_offset
                                + (uintptr_t)entry->native_entry_offset;
        UgeeNativeBlock block = (UgeeNativeBlock)address;
        const uint32_t next_pc = block(context);
        ++steps;
        if (next_pc == UGEE_NATIVE_FALLBACK_SENTINEL) {
            uint32_t reference_pc = pc;
            uint32_t reference_next_pc = pc;
            UgeeRunResult result;
            if (!ugee_run_reference(context, reference_pc, &reference_next_pc,
                                    reference_step, user_data, &result, steps)) {
                return result;
            }
            pc = reference_next_pc;
            ++steps;
        } else {
            pc = next_pc;
        }
    }
    return ugee_result(UGEE_RUN_STEP_LIMIT, pc, steps);
}
"#;

const RUNTIME_LOADER_HEADER: &str = r#"#ifndef UGEE_RUNTIME_LOADER_H
#define UGEE_RUNTIME_LOADER_H
#include <stddef.h>
#include <stdint.h>

typedef struct UgeeExecutableImage {
    void *base;
    size_t image_size;
    size_t allocation_size;
} UgeeExecutableImage;

/* Carrega o blob usando páginas RW durante a cópia e RX durante a execução. */
int ugee_load_native_image(const char *path, UgeeExecutableImage *image);
void ugee_release_native_image(UgeeExecutableImage *image);

#endif
"#;

const RUNTIME_LOADER_SOURCE: &str = r#"#define _DEFAULT_SOURCE 1
#define _LARGEFILE_SOURCE 1
#include "runtime_loader.h"
#include <stdio.h>
#include <string.h>
#ifdef _WIN32
#include <windows.h>
#else
#include <sys/mman.h>
#include <sys/types.h>
#include <unistd.h>
#endif

int ugee_load_native_image(const char *path, UgeeExecutableImage *image) {
    if (path == NULL || image == NULL) return 0;
    image->base = NULL;
    image->image_size = 0;
    image->allocation_size = 0;
    FILE *file = fopen(path, "rb");
    if (file == NULL) return 0;
#ifdef _WIN32
    if (_fseeki64(file, 0, SEEK_END) != 0) { fclose(file); return 0; }
    const __int64 file_length = _ftelli64(file);
    if (file_length <= 0 || _fseeki64(file, 0, SEEK_SET) != 0) { fclose(file); return 0; }
    const size_t image_size = (size_t)file_length;
    if ((uint64_t)image_size != (uint64_t)file_length) { fclose(file); return 0; }
    void *memory = VirtualAlloc(NULL, image_size, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE);
    if (memory == NULL) { fclose(file); return 0; }
    if (fread(memory, 1, image_size, file) != image_size) {
        VirtualFree(memory, 0, MEM_RELEASE); fclose(file); return 0;
    }
    fclose(file);
    DWORD old_protection = 0;
    if (!VirtualProtect(memory, image_size, PAGE_EXECUTE_READ, &old_protection)) {
        VirtualFree(memory, 0, MEM_RELEASE); return 0;
    }
    FlushInstructionCache(GetCurrentProcess(), memory, image_size);
    image->base = memory;
    image->image_size = image_size;
    image->allocation_size = image_size;
    return 1;
#else
    if (fseeko(file, 0, SEEK_END) != 0) { fclose(file); return 0; }
    const off_t file_length = ftello(file);
    if (file_length <= 0 || fseeko(file, 0, SEEK_SET) != 0) { fclose(file); return 0; }
    if ((uint64_t)file_length > (uint64_t)SIZE_MAX) { fclose(file); return 0; }
    const size_t image_size = (size_t)file_length;
    const long page_size_value = sysconf(_SC_PAGESIZE);
    if (page_size_value <= 0) { fclose(file); return 0; }
    const size_t page_size = (size_t)page_size_value;
    if (image_size > SIZE_MAX - (page_size - 1)) { fclose(file); return 0; }
    const size_t allocation_size = ((image_size + page_size - 1) / page_size) * page_size;
    void *memory = mmap(NULL, allocation_size, PROT_READ | PROT_WRITE,
                        MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    if (memory == MAP_FAILED) { fclose(file); return 0; }
    if (fread(memory, 1, image_size, file) != image_size) {
        munmap(memory, allocation_size); fclose(file); return 0;
    }
    fclose(file);
    if (mprotect(memory, allocation_size, PROT_READ | PROT_EXEC) != 0) {
        munmap(memory, allocation_size); return 0;
    }
#if defined(__GNUC__) || defined(__clang__)
    __builtin___clear_cache((char *)memory, (char *)memory + image_size);
#endif
    image->base = memory;
    image->image_size = image_size;
    image->allocation_size = allocation_size;
    return 1;
#endif
}

void ugee_release_native_image(UgeeExecutableImage *image) {
    if (image == NULL || image->base == NULL) return;
#ifdef _WIN32
    VirtualFree(image->base, 0, MEM_RELEASE);
#else
    munmap(image->base, image->allocation_size);
#endif
    memset(image, 0, sizeof(*image));
}
"#;

const PACKAGE_README: &str = r#"UGEE — pacote de recompilação híbrida

Arquivos principais:
- native_blocks.bin: blocos de código x86-64 concatenados.
- native_blocks.json: índice ordenado de PC convidado, offset do blob, offset de entrada e tamanho nativo.
- fallback_blocks.json: blocos que devem ser executados pelo interpretador de referência.
- manifest.json: alvo, ABI, hashes, contagens e avisos.
- analysis.json, ir_functions.json e symbols.json: evidências e resultados da análise.
- runtime_context.h, runtime_dispatch.h/.c e runtime_loader.h/.c: ABI, dispatcher e carregador W^X.

Integração do runtime:
1. Compile runtime_loader.c e runtime_dispatch.c junto ao runtime da plataforma.
2. Carregue native_blocks.bin com ugee_load_native_image; o loader copia para páginas RW e depois as protege como RX.
3. Prepare UgeeGuestContext conforme o alvo. O buffer de memória deve refletir o mapa do console; registradores e flags usam os índices documentados no código do alvo.
4. Chame ugee_run_native_blocks com o PC inicial, limite de passos e callback de referência.
5. O callback deve interpretar a instrução atual quando não houver bloco nativo ou quando um bloco retornar UGEE_NATIVE_FALLBACK_SENTINEL. Deve atualizar next_pc e devolver CONTINUE ou HALT.
6. Libere a imagem com ugee_release_native_image.

O manifesto usa formato versão 3. O índice registra separadamente o início do bloco no blob e o offset de entrada dentro do bloco. O dispatcher procura cada PC em uma tabela ordenada. Blocos nativos retornam o próximo PC convidado; blocos ausentes e acessos fora do buffer são enviados ao callback de referência. O limite de passos impede laços infinitos no host.

A recompilação é híbrida: instruções sem lowering nativo permanecem no interpretador de referência. O pacote não substitui o núcleo de hardware do console (vídeo, áudio, DMA, CD-ROM, GTE, timers, interrupções, BIOS e periféricos). O callback precisa implementar essas semânticas e respeitar o estado compartilhado.

A ABI deve corresponder ao compilador usado para o runtime: windows_x64 no Windows x64 e system_v nos sistemas Unix x86-64. O blob só é executável em host x86-64 com ABI correspondente.

Nenhuma ROM de origem é alterada. O diretório de saída é criado sem sobrescrever artefatos existentes. A origem deve ser mantida separada do diretório de saída.
"#;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{
        AnalysisReport, ControlFlowSummary, Isa, IsaDescriptor, MemoryMap, ProgramImage,
    };

    fn synthetic_analysis() -> AnalysisReport {
        AnalysisReport {
            target: ConsoleTarget::Psx,
            container: None,
            source: "fixture.exe".into(),
            binary_identification: None,
            detected_mapping: None,
            program_image: ProgramImage {
                target: ConsoleTarget::Psx,
                entry_point: 0x8001_0000,
                sections: vec![],
                warnings: vec![],
                source_sha256: sha256_hex(b"synthetic executable"),
            },
            section_analysis: crate::sections::SectionAnalysisReport::default(),
            control_flow: ControlFlowSummary::default(),
            memory_map: MemoryMap {
                target: ConsoleTarget::Psx,
                profile: "psx_test".into(),
                regions: vec![],
                notes: vec![],
            },
            isa: IsaDescriptor {
                isa: Isa::MipsR3000A,
                name: "MIPS R3000A".into(),
                word_bits: 32,
                address_bits: 32,
                endianness: "little".into(),
                features: vec!["delay_slots".into()],
                notes: vec![],
            },
            instructions: vec![],
            basic_blocks: vec![],
            symbols: vec![],
            ir_functions: vec![],
            warnings: vec![],
        }
    }

    #[test]
    fn hashes_source_files_without_loading_the_entire_file() {
        let path=std::env::temp_dir().join(format!("ugee-hash-test-{}",std::process::id()));
        fs::write(&path,b"UGEE source hash fixture").unwrap();
        assert_eq!(sha256_file(&path).unwrap(),sha256_hex(b"UGEE source hash fixture"));
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn manifest_documents_hybrid_execution_and_runtime() {
        assert!(PACKAGE_README.contains("callback de referência"));
        assert!(RUNTIME_HEADER.contains("UGEE_NATIVE_FALLBACK_SENTINEL"));
        assert!(RUNTIME_DISPATCH_HEADER.contains("UgeeReferenceStep"));
        assert!(RUNTIME_LOADER_SOURCE.contains("PAGE_EXECUTE_READ"));
        assert!(RUNTIME_LOADER_SOURCE.contains("PROT_READ | PROT_EXEC"));
        assert!(DISPATCHER_TEMPLATE.contains("entry->native_entry_offset"));
        assert!(DISPATCHER_TEMPLATE.contains("entry->native_entry_offset >= entry->native_size"));
    }


    #[test]
    fn writes_atomically_and_validates_the_complete_package() {
        let root = std::env::temp_dir().join(format!("ugee-package-validation-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let source = root.join("fixture.exe");
        let output = root.join("package");
        fs::write(&source, b"synthetic PS-X EXE source").unwrap();

        let analysis = synthetic_analysis();
        let ir = IrFunction {
            name: "block_80010000".into(),
            entry: 0x8001_0000,
            fallthrough_pc: 0x8001_0004,
            values: vec![],
            block_ids: vec![0],
            warnings: vec![],
        };
        let native = NativeCode {
            architecture: "x86_64".into(),
            abi: crate::backend::HostAbi::SystemV,
            guest_target: ConsoleTarget::Psx,
            entry_offset: 1,
            guest_entry: 0x8001_0000,
            code: vec![0x90, 0xB8, 0x04, 0x00, 0x01, 0x80, 0xC3],
            context_register_count: crate::backend::CONTEXT_REGISTER_COUNT,
            memory_pointer_offset: crate::backend::CONTEXT_MEMORY_POINTER_OFFSET,
            memory_length_offset: crate::backend::CONTEXT_MEMORY_LENGTH_OFFSET,
            register_array_offset: crate::backend::CONTEXT_REGISTERS_OFFSET,
            flags_register_index: None,
            warnings: vec![],
        };
        let blocks = vec![(0, ir, native)];
        write_package(PackageInput {
            output: &output,
            source: &source,
            analysis: &analysis,
            blocks: &blocks,
            fallback_blocks: &[],
            abi_name: "system_v",
            pipeline_name: "MIPS_R3000A->IR->x86_64",
            link_report_json: Some("{\n  \"applied\": [], \"unresolved\": [], \"warnings\": []\n}"),
        }).unwrap();

        let report = validate_package_directory(&output).unwrap();
        assert_eq!(report.target, ConsoleTarget::Psx);
        assert_eq!(report.native_block_count, 1);
        assert_eq!(report.fallback_block_count, 0);
        assert_eq!(report.native_code_size, 7);
        assert_eq!(report.checks.len(), 6);
        let index: Vec<PackagedBlock> = serde_json::from_slice(
            &fs::read(output.join("native_blocks.json")).unwrap()
        ).unwrap();
        assert_eq!(index[0].native_entry_offset, 1);
        let dispatcher = fs::read_to_string(output.join("runtime_dispatch.c")).unwrap();
        assert!(dispatcher.contains("UINT64_C(1)"));

        fs::write(output.join("native_blocks.bin"), b"tampered").unwrap();
        assert!(validate_package_directory(&output).unwrap_err().to_string().contains("SHA-256"));
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn package_rejects_ir_entry_that_diverges_from_native_entry_without_leaving_partial_output() {
        let root = std::env::temp_dir().join(format!("ugee-package-reject-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let source = root.join("fixture.exe");
        let output = root.join("package");
        fs::write(&source, b"synthetic source").unwrap();
        let analysis = synthetic_analysis();
        let ir = IrFunction {
            name: "wrong_entry".into(), entry: 0x8001_0004, fallthrough_pc: 0x8001_0008,
            values: vec![], block_ids: vec![0], warnings: vec![],
        };
        let native = NativeCode {
            architecture: "x86_64".into(), abi: crate::backend::HostAbi::SystemV,
            guest_target: ConsoleTarget::Psx, entry_offset: 0, guest_entry: 0x8001_0000,
            code: vec![0xC3], context_register_count: crate::backend::CONTEXT_REGISTER_COUNT,
            memory_pointer_offset: crate::backend::CONTEXT_MEMORY_POINTER_OFFSET,
            memory_length_offset: crate::backend::CONTEXT_MEMORY_LENGTH_OFFSET,
            register_array_offset: crate::backend::CONTEXT_REGISTERS_OFFSET,
            flags_register_index: None, warnings: vec![],
        };
        let blocks = vec![(0, ir, native)];
        assert!(write_package(PackageInput {
            output: &output, source: &source, analysis: &analysis, blocks: &blocks,
            fallback_blocks: &[], abi_name: "system_v", pipeline_name: "test", link_report_json: None,
        }).is_err());
        assert!(!output.exists());
        let staging = root.join(format!(".package.ugee-staging-{}", std::process::id()));
        assert!(!staging.exists());
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn dispatcher_table_is_sorted_and_handles_empty_output() {
        let blocks = vec![
            PackagedBlock { guest_entry: 0x2000, native_offset: 32, native_entry_offset: 0, native_size: 8, block_id: 2 },
            PackagedBlock { guest_entry: 0x1000, native_offset: 0, native_entry_offset: 4, native_size: 32, block_id: 1 },
        ];
        let rendered = render_dispatcher(&blocks);
        assert!(rendered.find("0x00001000").unwrap() < rendered.find("0x00002000").unwrap());
        let empty = render_dispatcher(&[]);
        assert!(empty.contains("g_ugee_block_count = 0u"));
    }
}
