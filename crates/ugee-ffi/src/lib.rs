//! Fronteira estável de interoperabilidade C/C++ do UGEE.
//!
//! Regras da ABI:
//! - estruturas públicas usam `repr(C)` e começam com `struct_size`/`abi_version`;
//! - strings de entrada são UTF-8 terminadas em NUL;
//! - saídas JSON usam buffers pertencentes ao chamador (sem alocação cruzada);
//! - handles opacos são criados e destruídos pela própria biblioteca;
//! - nenhum panic Rust deve atravessar a fronteira C.

use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    ffi::{CStr, c_char, c_void},
    fs,
    mem::size_of,
    path::Path,
    ptr, slice,
    sync::Mutex,
};
use ugee_binary::{BinaryInspector, identify_bytes};
use ugee_launch::LaunchPlan;
use ugee_recompiler::{
    AnalysisOptions, ConsoleTarget, DispatchOutcome, HostAbi, NativeContextHandle, NativeMemoryBus,
    NativeProgram, RecompileOptions, analyze_bytes, analyze_file, recompile_file,
};
use ugee_runtime::{LaunchRuntime, RuntimeBindings};

pub const UGEE_ABI_VERSION: u32 = 1;
pub const UGEE_DEFAULT_MAX_INPUT_BYTES: u64 = 1024 * 1024 * 1024;
pub const UGEE_MAX_INPUT_BYTES: u64 = 4 * 1024 * 1024 * 1024;
pub const UGEE_GUEST_REGISTER_COUNT: usize = 40;

pub const UGEE_STATUS_OK: u32 = 0;
pub const UGEE_STATUS_INVALID_ARGUMENT: u32 = 1;
pub const UGEE_STATUS_ABI_MISMATCH: u32 = 2;
pub const UGEE_STATUS_BUFFER_TOO_SMALL: u32 = 3;
pub const UGEE_STATUS_IO_ERROR: u32 = 4;
pub const UGEE_STATUS_OPERATION_FAILED: u32 = 5;
pub const UGEE_STATUS_UNSUPPORTED: u32 = 6;
pub const UGEE_STATUS_CALLBACK_ERROR: u32 = 7;
pub const UGEE_STATUS_INTERNAL_PANIC: u32 = 255;

pub const UGEE_TARGET_SNES: u32 = 1;
pub const UGEE_TARGET_PSX: u32 = 2;
pub const UGEE_TARGET_ATARI2600: u32 = 3;

pub const UGEE_HOST_ABI_AUTO: u32 = 0;
pub const UGEE_HOST_ABI_WINDOWS_X64: u32 = 1;
pub const UGEE_HOST_ABI_SYSTEM_V: u32 = 2;

pub const UGEE_DISPATCH_FALLBACK_REQUIRED: u32 = 1;
pub const UGEE_DISPATCH_BLOCK_NOT_FOUND: u32 = 2;
pub const UGEE_DISPATCH_BLOCK_LIMIT_REACHED: u32 = 3;

pub const UGEE_CAP_C_ABI: u64 = 1 << 0;
pub const UGEE_CAP_CPP_WRAPPER: u64 = 1 << 1;
pub const UGEE_CAP_BINARY_INSPECTION: u64 = 1 << 2;
pub const UGEE_CAP_ANALYSIS: u64 = 1 << 3;
pub const UGEE_CAP_RECOMPILATION: u64 = 1 << 4;
pub const UGEE_CAP_NATIVE_DISPATCH: u64 = 1 << 5;
pub const UGEE_CAP_HARDWARE_CALLBACKS: u64 = 1 << 6;
pub const UGEE_CAP_LAUNCH_PREPARATION: u64 = 1 << 7;

pub type UgeeBusReadFn = unsafe extern "C" fn(
    user_data: *mut c_void,
    address: u32,
    width_bits: u8,
    out_value: *mut u64,
) -> i32;
pub type UgeeBusWriteFn =
    unsafe extern "C" fn(user_data: *mut c_void, address: u32, width_bits: u8, value: u64) -> i32;

/// Opções versionadas de criação do handle C.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct UgeeEngineOptions {
    pub struct_size: u32,
    pub abi_version: u32,
    pub max_input_bytes: u64,
    pub reserved: u64,
}

/// Características da ABI e capacidades do binário carregado.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct UgeeAbiInfo {
    pub struct_size: u32,
    pub abi_version: u32,
    pub pointer_width_bits: u32,
    pub host_os: u32,
    pub host_arch: u32,
    pub endianness: u32,
    pub reserved: u32,
    pub capabilities: u64,
}

/// Callbacks de memória/barramento fornecidos pelo host C/C++.
/// `user_data` é opaco e continua pertencendo ao host.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct UgeeHardwareCallbacks {
    pub struct_size: u32,
    pub abi_version: u32,
    pub user_data: usize,
    pub read: Option<UgeeBusReadFn>,
    pub write: Option<UgeeBusWriteFn>,
}

/// Resultado de uma chamada de despacho. `message` é sempre terminada em NUL.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct UgeeDispatchResult {
    pub struct_size: u32,
    pub abi_version: u32,
    pub status: u32,
    pub pc: u64,
    pub block_id: u32,
    pub reserved: u32,
    pub blocks_executed: u64,
    pub message: [c_char; 256],
}

/// Handle opaco do motor de análise/recompilação.
pub struct UgeeEngine {
    max_input_bytes: u64,
    callbacks: Mutex<Option<UgeeHardwareCallbacks>>,
    last_error: Mutex<String>,
}

/// Programa nativo carregado pelo runtime UGEE.
pub struct UgeeProgram {
    native: NativeProgram,
    callbacks: Mutex<Option<UgeeHardwareCallbacks>>,
    last_error: Mutex<String>,
}

struct CallbackBus {
    callbacks: Option<UgeeHardwareCallbacks>,
}

impl NativeMemoryBus for CallbackBus {
    fn read(&mut self, address: u32, bits: u8) -> Result<u64, String> {
        let callbacks = self
            .callbacks
            .ok_or_else(|| "callbacks de hardware não foram configurados".to_owned())?;
        let callback = callbacks
            .read
            .ok_or_else(|| "callback de leitura do barramento não configurado".to_owned())?;
        let mut value = 0_u64;
        let status = unsafe {
            callback(
                callbacks.user_data as *mut c_void,
                address,
                bits,
                &mut value,
            )
        };
        if status != 0 {
            return Err(format!(
                "callback de leitura do host falhou em 0x{address:X} ({bits} bits), status {status}"
            ));
        }
        Ok(value)
    }

    fn write(&mut self, address: u32, bits: u8, value: u64) -> Result<(), String> {
        let callbacks = self
            .callbacks
            .ok_or_else(|| "callbacks de hardware não foram configurados".to_owned())?;
        let callback = callbacks
            .write
            .ok_or_else(|| "callback de escrita do barramento não configurado".to_owned())?;
        let status = unsafe { callback(callbacks.user_data as *mut c_void, address, bits, value) };
        if status != 0 {
            return Err(format!(
                "callback de escrita do host falhou em 0x{address:X} ({bits} bits), status {status}"
            ));
        }
        Ok(())
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ByteInspection<'a> {
    file_name: &'a str,
    file_size_bytes: usize,
    sha256: String,
    identification: ugee_binary::BinaryIdentification,
}

fn lock_recover<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn set_engine_error(engine: &UgeeEngine, message: impl Into<String>) {
    *lock_recover(&engine.last_error) = message.into();
}

fn set_program_error(program: &UgeeProgram, message: impl Into<String>) {
    *lock_recover(&program.last_error) = message.into();
}

fn clear_engine_error(engine: &UgeeEngine) {
    set_engine_error(engine, String::new());
}

fn clear_program_error(program: &UgeeProgram) {
    set_program_error(program, String::new());
}

unsafe fn engine_ref<'a>(handle: *mut UgeeEngine) -> Result<&'a UgeeEngine, u32> {
    // SAFETY: validade e ciclo de vida do handle pertencem ao chamador C.
    unsafe { handle.as_ref() }.ok_or(UGEE_STATUS_INVALID_ARGUMENT)
}

unsafe fn program_ref<'a>(handle: *mut UgeeProgram) -> Result<&'a UgeeProgram, u32> {
    // SAFETY: validade e ciclo de vida do handle pertencem ao chamador C.
    unsafe { handle.as_ref() }.ok_or(UGEE_STATUS_INVALID_ARGUMENT)
}

unsafe fn utf8_from_ptr<'a>(value: *const c_char) -> Result<&'a str, u32> {
    if value.is_null() {
        return Err(UGEE_STATUS_INVALID_ARGUMENT);
    }
    // SAFETY: o contrato C exige string NUL-terminated válida.
    let value = unsafe { CStr::from_ptr(value) };
    value.to_str().map_err(|_| UGEE_STATUS_INVALID_ARGUMENT)
}

unsafe fn input_slice<'a>(data: *const u8, length: usize) -> Result<&'a [u8], u32> {
    if length == 0 {
        return Ok(&[]);
    }
    if data.is_null() {
        return Err(UGEE_STATUS_INVALID_ARGUMENT);
    }
    // SAFETY: o chamador garante que `data` contém `length` bytes legíveis.
    Ok(unsafe { slice::from_raw_parts(data, length) })
}

unsafe fn copy_output(
    bytes: &[u8],
    output: *mut c_char,
    output_capacity: usize,
    required: *mut usize,
) -> u32 {
    if required.is_null() || (output_capacity > 0 && output.is_null()) {
        return UGEE_STATUS_INVALID_ARGUMENT;
    }
    // SAFETY: `required` foi validado como não nulo e deve apontar para usize gravável.
    unsafe { *required = bytes.len() };
    if output_capacity < bytes.len() {
        return UGEE_STATUS_BUFFER_TOO_SMALL;
    }
    if !bytes.is_empty() {
        // SAFETY: o chamador disponibilizou `output_capacity >= bytes.len()` bytes graváveis.
        unsafe { ptr::copy_nonoverlapping(bytes.as_ptr(), output.cast::<u8>(), bytes.len()) };
    }
    UGEE_STATUS_OK
}

fn json_bytes<T: Serialize>(value: &T) -> Result<Vec<u8>, String> {
    serde_json::to_vec(value).map_err(|error| format!("falha ao serializar resposta JSON: {error}"))
}

fn parse_target(value: u32) -> Result<ConsoleTarget, u32> {
    match value {
        UGEE_TARGET_SNES => Ok(ConsoleTarget::Snes),
        UGEE_TARGET_PSX => Ok(ConsoleTarget::Psx),
        UGEE_TARGET_ATARI2600 => Ok(ConsoleTarget::Atari2600),
        _ => Err(UGEE_STATUS_INVALID_ARGUMENT),
    }
}

fn parse_host_abi(value: u32) -> Result<HostAbi, u32> {
    match value {
        UGEE_HOST_ABI_WINDOWS_X64 => Ok(HostAbi::WindowsX64),
        UGEE_HOST_ABI_SYSTEM_V => Ok(HostAbi::SystemV),
        UGEE_HOST_ABI_AUTO => current_host_abi().ok_or(UGEE_STATUS_UNSUPPORTED),
        _ => Err(UGEE_STATUS_INVALID_ARGUMENT),
    }
}

fn current_host_abi() -> Option<HostAbi> {
    #[cfg(all(target_arch = "x86_64", target_os = "windows"))]
    {
        return Some(HostAbi::WindowsX64);
    }
    #[cfg(all(target_arch = "x86_64", any(target_os = "linux", target_os = "macos")))]
    {
        return Some(HostAbi::SystemV);
    }
    #[allow(unreachable_code)]
    None
}

fn validate_callbacks(callbacks: UgeeHardwareCallbacks) -> Result<(), u32> {
    if callbacks.struct_size < size_of::<UgeeHardwareCallbacks>() as u32
        || callbacks.abi_version != UGEE_ABI_VERSION
        || (callbacks.read.is_none() && callbacks.write.is_none())
    {
        return Err(UGEE_STATUS_ABI_MISMATCH);
    }
    Ok(())
}

fn callback_read(
    callbacks: Option<UgeeHardwareCallbacks>,
    address: u32,
    width_bits: u8,
) -> Result<u64, String> {
    if !matches!(width_bits, 8 | 16 | 32 | 64) {
        return Err(format!("largura de acesso não suportada: {width_bits}"));
    }
    let callbacks = callbacks.ok_or_else(|| "callbacks de hardware não configurados".to_owned())?;
    let read = callbacks
        .read
        .ok_or_else(|| "callback de leitura não configurado".to_owned())?;
    let mut output = 0_u64;
    let status = unsafe {
        read(
            callbacks.user_data as *mut c_void,
            address,
            width_bits,
            &mut output,
        )
    };
    if status != 0 {
        return Err(format!("callback de leitura retornou status {status}"));
    }
    Ok(output)
}

fn callback_write(
    callbacks: Option<UgeeHardwareCallbacks>,
    address: u32,
    width_bits: u8,
    value: u64,
) -> Result<(), String> {
    if !matches!(width_bits, 8 | 16 | 32 | 64) {
        return Err(format!("largura de acesso não suportada: {width_bits}"));
    }
    let callbacks = callbacks.ok_or_else(|| "callbacks de hardware não configurados".to_owned())?;
    let write = callbacks
        .write
        .ok_or_else(|| "callback de escrita não configurado".to_owned())?;
    let status = unsafe {
        write(
            callbacks.user_data as *mut c_void,
            address,
            width_bits,
            value,
        )
    };
    if status != 0 {
        return Err(format!("callback de escrita retornou status {status}"));
    }
    Ok(())
}

fn status_for_operation_error(message: &str) -> u32 {
    if message.contains("não existe") || message.contains("unsupported") {
        UGEE_STATUS_UNSUPPORTED
    } else if message.contains("No such file")
        || message.contains("não foi possível abrir")
        || message.contains("os error")
    {
        UGEE_STATUS_IO_ERROR
    } else {
        UGEE_STATUS_OPERATION_FAILED
    }
}

fn panic_guard<F>(operation: F) -> u32
where
    F: FnOnce() -> u32,
{
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(operation))
        .unwrap_or(UGEE_STATUS_INTERNAL_PANIC)
}

#[unsafe(no_mangle)]
pub extern "C" fn ugee_abi_version() -> u32 {
    UGEE_ABI_VERSION
}

/// Preenche as capacidades do host. O chamador deve definir `struct_size`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ugee_get_abi_info(output: *mut UgeeAbiInfo) -> u32 {
    panic_guard(|| {
        if output.is_null() {
            return UGEE_STATUS_INVALID_ARGUMENT;
        }
        // SAFETY: o chamador fornece ponteiro alinhado e gravável para UgeeAbiInfo.
        let requested_size = unsafe { (*output).struct_size };
        if requested_size < size_of::<UgeeAbiInfo>() as u32 {
            return UGEE_STATUS_ABI_MISMATCH;
        }
        let mut capabilities = UGEE_CAP_C_ABI
            | UGEE_CAP_CPP_WRAPPER
            | UGEE_CAP_BINARY_INSPECTION
            | UGEE_CAP_ANALYSIS
            | UGEE_CAP_RECOMPILATION
            | UGEE_CAP_HARDWARE_CALLBACKS
            | UGEE_CAP_LAUNCH_PREPARATION;
        #[cfg(all(
            target_arch = "x86_64",
            any(target_os = "windows", target_os = "linux")
        ))]
        {
            capabilities |= UGEE_CAP_NATIVE_DISPATCH;
        }
        let info = UgeeAbiInfo {
            struct_size: size_of::<UgeeAbiInfo>() as u32,
            abi_version: UGEE_ABI_VERSION,
            pointer_width_bits: usize::BITS,
            host_os: if cfg!(target_os = "windows") {
                1
            } else if cfg!(target_os = "linux") {
                2
            } else if cfg!(target_os = "macos") {
                3
            } else {
                0
            },
            host_arch: if cfg!(target_arch = "x86_64") {
                1
            } else if cfg!(target_arch = "aarch64") {
                2
            } else if cfg!(target_arch = "x86") {
                3
            } else {
                0
            },
            endianness: if cfg!(target_endian = "little") { 1 } else { 2 },
            reserved: 0,
            capabilities,
        };
        // SAFETY: já validamos o tamanho esperado pelo chamador.
        unsafe { ptr::write(output, info) };
        UGEE_STATUS_OK
    })
}

/// Cria um engine. `options == NULL` usa os limites seguros padrão.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ugee_engine_create(
    options: *const UgeeEngineOptions,
    output: *mut *mut UgeeEngine,
) -> u32 {
    panic_guard(|| {
        if output.is_null() {
            return UGEE_STATUS_INVALID_ARGUMENT;
        }
        // SAFETY: output foi validado como não nulo.
        unsafe { *output = ptr::null_mut() };
        let mut max_input_bytes = UGEE_DEFAULT_MAX_INPUT_BYTES;
        if !options.is_null() {
            // Primeiro lê somente o campo inicial. Assim, uma estrutura antiga
            // menor é rejeitada antes de qualquer acesso aos campos posteriores.
            let options_size = unsafe { ptr::read(options.cast::<u32>()) };
            if options_size < size_of::<UgeeEngineOptions>() as u32 {
                return UGEE_STATUS_ABI_MISMATCH;
            }
            // SAFETY: struct_size confirmou que a estrutura atual está disponível.
            let options = unsafe { ptr::read(options) };
            if (options.abi_version != 0 && options.abi_version != UGEE_ABI_VERSION)
                || options.reserved != 0
            {
                return UGEE_STATUS_ABI_MISMATCH;
            }
            if options.max_input_bytes != 0 {
                max_input_bytes = options.max_input_bytes;
            }
        }
        if max_input_bytes == 0 || max_input_bytes > UGEE_MAX_INPUT_BYTES {
            return UGEE_STATUS_INVALID_ARGUMENT;
        }
        let engine = Box::new(UgeeEngine {
            max_input_bytes,
            callbacks: Mutex::new(None),
            last_error: Mutex::new(String::new()),
        });
        // SAFETY: output foi validado como não nulo e aponta para um handle gravável.
        unsafe { *output = Box::into_raw(engine) };
        UGEE_STATUS_OK
    })
}

/// Destrói um engine criado por `ugee_engine_create`. NULL é aceito.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ugee_engine_destroy(handle: *mut UgeeEngine) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if !handle.is_null() {
            // SAFETY: o handle deve ter sido retornado por ugee_engine_create e ainda não destruído.
            drop(unsafe { Box::from_raw(handle) });
        }
    }));
}

/// Copia a última mensagem de erro UTF-8 do engine.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ugee_engine_last_error(
    handle: *mut UgeeEngine,
    output: *mut c_char,
    output_capacity: usize,
    required: *mut usize,
) -> u32 {
    panic_guard(|| {
        let engine = match unsafe { engine_ref(handle) } {
            Ok(value) => value,
            Err(status) => return status,
        };
        let message = lock_recover(&engine.last_error).clone();
        unsafe { copy_output(message.as_bytes(), output, output_capacity, required) }
    })
}

/// Inspeciona um arquivo em modo somente leitura e devolve relatório JSON.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ugee_engine_inspect_file(
    handle: *mut UgeeEngine,
    path_utf8: *const c_char,
    output: *mut c_char,
    output_capacity: usize,
    required: *mut usize,
) -> u32 {
    panic_guard(|| {
        let engine = match unsafe { engine_ref(handle) } {
            Ok(value) => value,
            Err(status) => return status,
        };
        let path = match unsafe { utf8_from_ptr(path_utf8) } {
            Ok(value) => value,
            Err(status) => return status,
        };
        let metadata = match fs::metadata(path) {
            Ok(value) => value,
            Err(error) => {
                set_engine_error(engine, error.to_string());
                return UGEE_STATUS_IO_ERROR;
            }
        };
        if metadata.len() > engine.max_input_bytes {
            set_engine_error(engine, "arquivo excede max_input_bytes configurado");
            return UGEE_STATUS_INVALID_ARGUMENT;
        }
        match BinaryInspector::inspect_file(path) {
            Ok(report) => match json_bytes(&report) {
                Ok(bytes) => {
                    clear_engine_error(engine);
                    unsafe { copy_output(&bytes, output, output_capacity, required) }
                }
                Err(error) => {
                    set_engine_error(engine, error);
                    UGEE_STATUS_OPERATION_FAILED
                }
            },
            Err(error) => {
                set_engine_error(engine, error.to_string());
                UGEE_STATUS_IO_ERROR
            }
        }
    })
}

/// Inspeciona bytes fornecidos pelo host, sem modificar o buffer de entrada.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ugee_engine_inspect_bytes(
    handle: *mut UgeeEngine,
    file_name_utf8: *const c_char,
    data: *const u8,
    data_length: usize,
    output: *mut c_char,
    output_capacity: usize,
    required: *mut usize,
) -> u32 {
    panic_guard(|| {
        let engine = match unsafe { engine_ref(handle) } {
            Ok(value) => value,
            Err(status) => return status,
        };
        let file_name = match unsafe { utf8_from_ptr(file_name_utf8) } {
            Ok(value) if !value.is_empty() => value,
            Ok(_) => return UGEE_STATUS_INVALID_ARGUMENT,
            Err(status) => return status,
        };
        if data_length as u64 > engine.max_input_bytes {
            set_engine_error(engine, "buffer excede max_input_bytes configurado");
            return UGEE_STATUS_INVALID_ARGUMENT;
        }
        let data = match unsafe { input_slice(data, data_length) } {
            Ok(value) => value,
            Err(status) => return status,
        };
        let digest = Sha256::digest(data);
        let sha256 = digest.iter().map(|byte| format!("{byte:02x}")).collect();
        let report = ByteInspection {
            file_name,
            file_size_bytes: data.len(),
            sha256,
            identification: identify_bytes(file_name, data),
        };
        match json_bytes(&report) {
            Ok(bytes) => {
                clear_engine_error(engine);
                unsafe { copy_output(&bytes, output, output_capacity, required) }
            }
            Err(error) => {
                set_engine_error(engine, error);
                UGEE_STATUS_OPERATION_FAILED
            }
        }
    })
}

/// Analisa arquivo para PSX, SNES ou Atari 2600 e devolve AnalysisReport em JSON.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ugee_engine_analyze_file(
    handle: *mut UgeeEngine,
    path_utf8: *const c_char,
    target: u32,
    output: *mut c_char,
    output_capacity: usize,
    required: *mut usize,
) -> u32 {
    panic_guard(|| {
        let engine = match unsafe { engine_ref(handle) } {
            Ok(value) => value,
            Err(status) => return status,
        };
        let path = match unsafe { utf8_from_ptr(path_utf8) } {
            Ok(value) => value,
            Err(status) => return status,
        };
        let target = match parse_target(target) {
            Ok(value) => value,
            Err(status) => return status,
        };
        let mut options = AnalysisOptions::for_target(target);
        options.max_input_bytes = engine.max_input_bytes;
        match analyze_file(path, &options) {
            Ok(report) => match json_bytes(&report) {
                Ok(bytes) => {
                    clear_engine_error(engine);
                    unsafe { copy_output(&bytes, output, output_capacity, required) }
                }
                Err(error) => {
                    set_engine_error(engine, error);
                    UGEE_STATUS_OPERATION_FAILED
                }
            },
            Err(error) => {
                let message = error.to_string();
                let status = status_for_operation_error(&message);
                set_engine_error(engine, message);
                status
            }
        }
    })
}

/// Analisa bytes fornecidos pelo host; o buffer de origem permanece somente leitura.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ugee_engine_analyze_bytes(
    handle: *mut UgeeEngine,
    file_name_utf8: *const c_char,
    data: *const u8,
    data_length: usize,
    target: u32,
    output: *mut c_char,
    output_capacity: usize,
    required: *mut usize,
) -> u32 {
    panic_guard(|| {
        let engine = match unsafe { engine_ref(handle) } {
            Ok(value) => value,
            Err(status) => return status,
        };
        let file_name = match unsafe { utf8_from_ptr(file_name_utf8) } {
            Ok(value) => value,
            Err(status) => return status,
        };
        let target = match parse_target(target) {
            Ok(value) => value,
            Err(status) => return status,
        };
        if data_length as u64 > engine.max_input_bytes {
            set_engine_error(engine, "buffer excede max_input_bytes configurado");
            return UGEE_STATUS_INVALID_ARGUMENT;
        }
        let data = match unsafe { input_slice(data, data_length) } {
            Ok(value) => value,
            Err(status) => return status,
        };
        let mut options = AnalysisOptions::for_target(target);
        options.max_input_bytes = engine.max_input_bytes;
        match analyze_bytes(Path::new(file_name), data, &options) {
            Ok(report) => match json_bytes(&report) {
                Ok(bytes) => {
                    clear_engine_error(engine);
                    unsafe { copy_output(&bytes, output, output_capacity, required) }
                }
                Err(error) => {
                    set_engine_error(engine, error);
                    UGEE_STATUS_OPERATION_FAILED
                }
            },
            Err(error) => {
                let message = error.to_string();
                let status = status_for_operation_error(&message);
                set_engine_error(engine, message);
                status
            }
        }
    })
}

/// Recompila um arquivo para um pacote estruturado, sem modificar a origem.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ugee_engine_recompile_file(
    handle: *mut UgeeEngine,
    source_path_utf8: *const c_char,
    output_directory_utf8: *const c_char,
    target: u32,
    host_abi: u32,
    output: *mut c_char,
    output_capacity: usize,
    required: *mut usize,
) -> u32 {
    panic_guard(|| {
        let engine = match unsafe { engine_ref(handle) } {
            Ok(value) => value,
            Err(status) => return status,
        };
        let source = match unsafe { utf8_from_ptr(source_path_utf8) } {
            Ok(value) => value,
            Err(status) => return status,
        };
        let output_directory = match unsafe { utf8_from_ptr(output_directory_utf8) } {
            Ok(value) => value,
            Err(status) => return status,
        };
        let target = match parse_target(target) {
            Ok(value) => value,
            Err(status) => return status,
        };
        let host_abi = match parse_host_abi(host_abi) {
            Ok(value) => value,
            Err(status) => return status,
        };
        let mut analysis = AnalysisOptions::for_target(target);
        analysis.max_input_bytes = engine.max_input_bytes;
        let options = RecompileOptions {
            analysis,
            host_abi,
            output: output_directory.into(),
        };
        match recompile_file(source, &options) {
            Ok(summary) => match json_bytes(&summary) {
                Ok(bytes) => {
                    clear_engine_error(engine);
                    unsafe { copy_output(&bytes, output, output_capacity, required) }
                }
                Err(error) => {
                    set_engine_error(engine, error);
                    UGEE_STATUS_OPERATION_FAILED
                }
            },
            Err(error) => {
                let message = error.to_string();
                let status = status_for_operation_error(&message);
                set_engine_error(engine, message);
                status
            }
        }
    })
}

/// Prepara um lançamento a partir de LaunchPlan/RuntimeBindings JSON.
/// Esta função apenas prepara argumentos; nunca inicia o processo.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ugee_engine_prepare_launch(
    handle: *mut UgeeEngine,
    plan_json: *const c_char,
    bindings_json: *const c_char,
    output: *mut c_char,
    output_capacity: usize,
    required: *mut usize,
) -> u32 {
    panic_guard(|| {
        let engine = match unsafe { engine_ref(handle) } {
            Ok(value) => value,
            Err(status) => return status,
        };
        let plan_text = match unsafe { utf8_from_ptr(plan_json) } {
            Ok(value) => value,
            Err(status) => return status,
        };
        let bindings_text = if bindings_json.is_null() {
            "{}"
        } else {
            match unsafe { utf8_from_ptr(bindings_json) } {
                Ok(value) => value,
                Err(status) => return status,
            }
        };
        if plan_text.len().saturating_add(bindings_text.len()) as u64 > engine.max_input_bytes {
            set_engine_error(
                engine,
                "JSON de lançamento excede max_input_bytes configurado",
            );
            return UGEE_STATUS_INVALID_ARGUMENT;
        }
        let plan: LaunchPlan = match serde_json::from_str(plan_text) {
            Ok(value) => value,
            Err(error) => {
                set_engine_error(engine, format!("LaunchPlan JSON inválido: {error}"));
                return UGEE_STATUS_INVALID_ARGUMENT;
            }
        };
        let bindings: RuntimeBindings = match serde_json::from_str(bindings_text) {
            Ok(value) => value,
            Err(error) => {
                set_engine_error(engine, format!("RuntimeBindings JSON inválido: {error}"));
                return UGEE_STATUS_INVALID_ARGUMENT;
            }
        };
        match LaunchRuntime::prepare(&plan, &bindings) {
            Ok(prepared) => match json_bytes(&prepared) {
                Ok(bytes) => {
                    clear_engine_error(engine);
                    unsafe { copy_output(&bytes, output, output_capacity, required) }
                }
                Err(error) => {
                    set_engine_error(engine, error);
                    UGEE_STATUS_OPERATION_FAILED
                }
            },
            Err(error) => {
                set_engine_error(engine, error.to_string());
                UGEE_STATUS_OPERATION_FAILED
            }
        }
    })
}

/// Instala/remova a tabela de callbacks de hardware no engine.
/// NULL desconecta os callbacks.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ugee_engine_set_hardware_callbacks(
    handle: *mut UgeeEngine,
    callbacks: *const UgeeHardwareCallbacks,
) -> u32 {
    panic_guard(|| {
        let engine = match unsafe { engine_ref(handle) } {
            Ok(value) => value,
            Err(status) => return status,
        };
        if callbacks.is_null() {
            *lock_recover(&engine.callbacks) = None;
            clear_engine_error(engine);
            return UGEE_STATUS_OK;
        }
        // Valida o tamanho antes de acessar os demais campos da estrutura.
        let callbacks_size = unsafe { ptr::read(callbacks.cast::<u32>()) };
        if callbacks_size < size_of::<UgeeHardwareCallbacks>() as u32 {
            set_engine_error(engine, "tabela de callbacks menor que a ABI UGEE v1");
            return UGEE_STATUS_ABI_MISMATCH;
        }
        // SAFETY: struct_size confirmou que a estrutura atual está disponível.
        let callbacks = unsafe { ptr::read(callbacks) };
        if let Err(status) = validate_callbacks(callbacks) {
            set_engine_error(engine, "tabela de callbacks incompatível com a ABI UGEE v1");
            return status;
        }
        *lock_recover(&engine.callbacks) = Some(callbacks);
        clear_engine_error(engine);
        UGEE_STATUS_OK
    })
}

/// Lê um endereço através do callback de barramento instalado no engine.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ugee_engine_hardware_read(
    handle: *mut UgeeEngine,
    address: u32,
    width_bits: u8,
    output: *mut u64,
) -> u32 {
    panic_guard(|| {
        let engine = match unsafe { engine_ref(handle) } {
            Ok(value) => value,
            Err(status) => return status,
        };
        if output.is_null() {
            return UGEE_STATUS_INVALID_ARGUMENT;
        }
        let callbacks = *lock_recover(&engine.callbacks);
        match callback_read(callbacks, address, width_bits) {
            Ok(value) => {
                // SAFETY: output foi validado e o chamador fornece um u64 gravável.
                unsafe { *output = value };
                clear_engine_error(engine);
                UGEE_STATUS_OK
            }
            Err(error) => {
                set_engine_error(engine, error);
                UGEE_STATUS_CALLBACK_ERROR
            }
        }
    })
}

/// Escreve um endereço através do callback de barramento instalado no engine.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ugee_engine_hardware_write(
    handle: *mut UgeeEngine,
    address: u32,
    width_bits: u8,
    value: u64,
) -> u32 {
    panic_guard(|| {
        let engine = match unsafe { engine_ref(handle) } {
            Ok(value) => value,
            Err(status) => return status,
        };
        let callbacks = *lock_recover(&engine.callbacks);
        match callback_write(callbacks, address, width_bits, value) {
            Ok(()) => {
                clear_engine_error(engine);
                UGEE_STATUS_OK
            }
            Err(error) => {
                set_engine_error(engine, error);
                UGEE_STATUS_CALLBACK_ERROR
            }
        }
    })
}

/// Carrega um pacote compilado no runtime nativo da plataforma host.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ugee_program_load(
    package_directory_utf8: *const c_char,
    output: *mut *mut UgeeProgram,
) -> u32 {
    panic_guard(|| {
        if output.is_null() {
            return UGEE_STATUS_INVALID_ARGUMENT;
        }
        // SAFETY: output foi validado e será inicializado também em caso de falha.
        unsafe { *output = ptr::null_mut() };
        let directory = match unsafe { utf8_from_ptr(package_directory_utf8) } {
            Ok(value) => value,
            Err(status) => return status,
        };
        match NativeProgram::load_package(directory) {
            Ok(native) => {
                let program = Box::new(UgeeProgram {
                    native,
                    callbacks: Mutex::new(None),
                    last_error: Mutex::new(String::new()),
                });
                // SAFETY: output foi validado e recebe um handle recém-alocado.
                unsafe { *output = Box::into_raw(program) };
                UGEE_STATUS_OK
            }
            Err(error) => {
                // Não há handle para armazenar o erro; o status distingue suporte do runtime.
                if error.to_string().contains("habilitada apenas")
                    || error.to_string().contains("ABI")
                {
                    UGEE_STATUS_UNSUPPORTED
                } else {
                    UGEE_STATUS_OPERATION_FAILED
                }
            }
        }
    })
}

/// Destrói um programa carregado. NULL é aceito.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ugee_program_destroy(handle: *mut UgeeProgram) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if !handle.is_null() {
            // SAFETY: handle deve ser exclusivo, retornado por ugee_program_load e ainda vivo.
            drop(unsafe { Box::from_raw(handle) });
        }
    }));
}

/// Copia a última mensagem de erro do programa.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ugee_program_last_error(
    handle: *mut UgeeProgram,
    output: *mut c_char,
    output_capacity: usize,
    required: *mut usize,
) -> u32 {
    panic_guard(|| {
        let program = match unsafe { program_ref(handle) } {
            Ok(value) => value,
            Err(status) => return status,
        };
        let message = lock_recover(&program.last_error).clone();
        unsafe { copy_output(message.as_bytes(), output, output_capacity, required) }
    })
}

/// Configura os callbacks que serão usados por blocos nativos ao acessar o barramento.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ugee_program_set_hardware_callbacks(
    handle: *mut UgeeProgram,
    callbacks: *const UgeeHardwareCallbacks,
) -> u32 {
    panic_guard(|| {
        let program = match unsafe { program_ref(handle) } {
            Ok(value) => value,
            Err(status) => return status,
        };
        if callbacks.is_null() {
            *lock_recover(&program.callbacks) = None;
            clear_program_error(program);
            return UGEE_STATUS_OK;
        }
        // Valida o tamanho antes de acessar os demais campos da estrutura.
        let callbacks_size = unsafe { ptr::read(callbacks.cast::<u32>()) };
        if callbacks_size < size_of::<UgeeHardwareCallbacks>() as u32 {
            set_program_error(program, "tabela de callbacks menor que a ABI UGEE v1");
            return UGEE_STATUS_ABI_MISMATCH;
        }
        // SAFETY: struct_size confirmou que a estrutura atual está disponível.
        let callbacks = unsafe { ptr::read(callbacks) };
        if let Err(status) = validate_callbacks(callbacks) {
            set_program_error(
                program,
                "tabela de callbacks incompatível com a ABI UGEE v1",
            );
            return status;
        }
        *lock_recover(&program.callbacks) = Some(callbacks);
        clear_program_error(program);
        UGEE_STATUS_OK
    })
}

/// Despacha até `max_blocks` blocos e devolve fallback/limite/PC ausente ao host.
/// O array de registradores contém exatamente 40 valores u64 e é atualizado na saída.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ugee_program_dispatch(
    handle: *mut UgeeProgram,
    registers: *mut u64,
    register_count: usize,
    start_pc: u64,
    max_blocks: u64,
    output: *mut UgeeDispatchResult,
) -> u32 {
    panic_guard(|| {
        let program = match unsafe { program_ref(handle) } {
            Ok(value) => value,
            Err(status) => return status,
        };
        if registers.is_null()
            || register_count != UGEE_GUEST_REGISTER_COUNT
            || output.is_null()
            || max_blocks == 0
        {
            set_program_error(program, "parâmetros inválidos para ugee_program_dispatch");
            return UGEE_STATUS_INVALID_ARGUMENT;
        }
        // Verifica o primeiro campo antes de ler abi_version ou qualquer campo posterior.
        let requested_result_size = unsafe { ptr::read(output.cast::<u32>()) };
        if requested_result_size < size_of::<UgeeDispatchResult>() as u32 {
            set_program_error(program, "UgeeDispatchResult menor que a ABI UGEE v1");
            return UGEE_STATUS_ABI_MISMATCH;
        }
        // SAFETY: struct_size confirmou que a estrutura atual está disponível.
        let requested_abi_version = unsafe { (*output).abi_version };
        if requested_abi_version != UGEE_ABI_VERSION {
            set_program_error(program, "UgeeDispatchResult incompatível com a ABI UGEE v1");
            return UGEE_STATUS_ABI_MISMATCH;
        }
        // SAFETY: o chamador declara exatamente 40 registradores legíveis/graváveis.
        let registers = unsafe { slice::from_raw_parts_mut(registers, register_count) };
        let mut context = NativeContextHandle::new(CallbackBus {
            callbacks: *lock_recover(&program.callbacks),
        });
        context.context_mut().registers.copy_from_slice(registers);
        let dispatch_result = program.native.dispatch(
            context.context_mut(),
            start_pc,
            usize::try_from(max_blocks).unwrap_or(usize::MAX),
        );
        registers.copy_from_slice(&context.context().registers);
        let mut result = UgeeDispatchResult {
            struct_size: size_of::<UgeeDispatchResult>() as u32,
            abi_version: UGEE_ABI_VERSION,
            status: 0,
            pc: start_pc,
            block_id: u32::MAX,
            reserved: 0,
            blocks_executed: 0,
            message: [0; 256],
        };
        match dispatch_result {
            Ok(DispatchOutcome::FallbackRequired {
                pc,
                block_id,
                reason,
                blocks_executed,
            }) => {
                result.status = UGEE_DISPATCH_FALLBACK_REQUIRED;
                result.pc = pc;
                result.block_id = block_id;
                result.blocks_executed = blocks_executed as u64;
                put_message(&mut result.message, &reason);
            }
            Ok(DispatchOutcome::BlockNotFound {
                pc,
                blocks_executed,
            }) => {
                result.status = UGEE_DISPATCH_BLOCK_NOT_FOUND;
                result.pc = pc;
                result.blocks_executed = blocks_executed as u64;
                put_message(
                    &mut result.message,
                    "não existe bloco nativo ou fallback para o PC",
                );
            }
            Ok(DispatchOutcome::BlockLimitReached {
                pc,
                blocks_executed,
            }) => {
                result.status = UGEE_DISPATCH_BLOCK_LIMIT_REACHED;
                result.pc = pc;
                result.blocks_executed = blocks_executed as u64;
                put_message(&mut result.message, "limite de blocos atingido");
            }
            Err(error) => {
                set_program_error(program, error.to_string());
                return UGEE_STATUS_OPERATION_FAILED;
            }
        }
        // SAFETY: output foi validado e aponta para uma UgeeDispatchResult gravável.
        unsafe { ptr::write(output, result) };
        clear_program_error(program);
        UGEE_STATUS_OK
    })
}

fn put_message(output: &mut [c_char; 256], message: &str) {
    let bytes = message.as_bytes();
    let length = bytes.len().min(output.len().saturating_sub(1));
    for (destination, source) in output.iter_mut().zip(bytes.iter()).take(length) {
        *destination = *source as c_char;
    }
    output[length] = 0;
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        ffi::CString,
        sync::atomic::{AtomicU64, Ordering},
    };

    unsafe extern "C" fn test_read(
        user_data: *mut c_void,
        address: u32,
        width_bits: u8,
        output: *mut u64,
    ) -> i32 {
        if user_data.is_null() || output.is_null() || width_bits != 32 {
            return 1;
        }
        let value = unsafe { &*user_data.cast::<AtomicU64>() };
        unsafe { *output = value.load(Ordering::SeqCst) ^ u64::from(address) };
        0
    }

    unsafe extern "C" fn test_write(
        user_data: *mut c_void,
        _address: u32,
        width_bits: u8,
        value: u64,
    ) -> i32 {
        if user_data.is_null() || width_bits != 32 {
            return 1;
        }
        unsafe { &*user_data.cast::<AtomicU64>() }.store(value, Ordering::SeqCst);
        0
    }

    fn engine() -> *mut UgeeEngine {
        let mut handle = ptr::null_mut();
        let status = unsafe { ugee_engine_create(ptr::null(), &mut handle) };
        assert_eq!(status, UGEE_STATUS_OK);
        handle
    }

    #[test]
    fn exports_a_versioned_abi_descriptor() {
        assert_eq!(ugee_abi_version(), 1);
        let mut info = UgeeAbiInfo {
            struct_size: size_of::<UgeeAbiInfo>() as u32,
            ..UgeeAbiInfo::default()
        };
        assert_eq!(unsafe { ugee_get_abi_info(&mut info) }, UGEE_STATUS_OK);
        assert_eq!(info.abi_version, UGEE_ABI_VERSION);
        assert_eq!(info.pointer_width_bits, usize::BITS);
        assert_ne!(info.capabilities & UGEE_CAP_C_ABI, 0);
    }

    #[test]
    fn inspect_bytes_uses_caller_owned_output_buffer_and_preserves_input() {
        let handle = engine();
        let name = CString::new("synthetic.nes").unwrap();
        let source = *b"NES\x1A\x00\x00\x00\x00";
        let original = source;
        let mut required = 0usize;
        let status = unsafe {
            ugee_engine_inspect_bytes(
                handle,
                name.as_ptr(),
                source.as_ptr(),
                source.len(),
                ptr::null_mut(),
                0,
                &mut required,
            )
        };
        assert_eq!(status, UGEE_STATUS_BUFFER_TOO_SMALL);
        let mut output = vec![0_i8; required];
        let status = unsafe {
            ugee_engine_inspect_bytes(
                handle,
                name.as_ptr(),
                source.as_ptr(),
                source.len(),
                output.as_mut_ptr(),
                output.len(),
                &mut required,
            )
        };
        assert_eq!(status, UGEE_STATUS_OK);
        let json_bytes = output.iter().map(|value| *value as u8).collect::<Vec<_>>();
        let json = std::str::from_utf8(&json_bytes).unwrap();
        assert!(json.contains("sha256"));
        assert!(json.contains("fileSizeBytes"));
        assert_eq!(source, original);
        unsafe { ugee_engine_destroy(handle) };
    }

    #[test]
    fn hardware_callbacks_bridge_reads_and_writes_without_ownership_transfer() {
        let handle = engine();
        let mut storage = Box::new(AtomicU64::new(0xAABB_CCDD));
        let callbacks = UgeeHardwareCallbacks {
            struct_size: size_of::<UgeeHardwareCallbacks>() as u32,
            abi_version: UGEE_ABI_VERSION,
            user_data: (&mut *storage as *mut AtomicU64) as usize,
            read: Some(test_read),
            write: Some(test_write),
        };
        assert_eq!(
            unsafe { ugee_engine_set_hardware_callbacks(handle, &callbacks) },
            UGEE_STATUS_OK
        );
        let mut value = 0;
        assert_eq!(
            unsafe { ugee_engine_hardware_read(handle, 0x10, 32, &mut value) },
            UGEE_STATUS_OK
        );
        assert_eq!(value, 0xAABB_CCDD ^ 0x10);
        assert_eq!(
            unsafe { ugee_engine_hardware_write(handle, 0, 32, 0x1234) },
            UGEE_STATUS_OK
        );
        assert_eq!(storage.load(Ordering::SeqCst), 0x1234);
        unsafe { ugee_engine_set_hardware_callbacks(handle, ptr::null()) };
        unsafe { ugee_engine_destroy(handle) };
    }

    #[test]
    fn rejects_incompatible_struct_versions_and_unsupported_access_widths() {
        let handle = engine();
        let mut storage = Box::new(AtomicU64::new(7));
        let invalid = UgeeHardwareCallbacks {
            struct_size: size_of::<UgeeHardwareCallbacks>() as u32,
            abi_version: UGEE_ABI_VERSION + 1,
            user_data: (&mut *storage as *mut AtomicU64) as usize,
            read: Some(test_read),
            write: Some(test_write),
        };
        assert_eq!(
            unsafe { ugee_engine_set_hardware_callbacks(handle, &invalid) },
            UGEE_STATUS_ABI_MISMATCH
        );
        assert_eq!(
            unsafe { ugee_engine_hardware_read(handle, 0, 24, &mut 0) },
            UGEE_STATUS_CALLBACK_ERROR
        );
        unsafe { ugee_engine_destroy(handle) };
    }

    #[test]
    fn rejects_short_versioned_structures_before_reading_later_fields() {
        let short_size = 0_u32;
        let mut output = ptr::null_mut();
        assert_eq!(
            unsafe {
                ugee_engine_create(
                    (&short_size as *const u32).cast::<UgeeEngineOptions>(),
                    &mut output,
                )
            },
            UGEE_STATUS_ABI_MISMATCH
        );
        assert!(output.is_null());

        let handle = engine();
        assert_eq!(
            unsafe {
                ugee_engine_set_hardware_callbacks(
                    handle,
                    (&short_size as *const u32).cast::<UgeeHardwareCallbacks>(),
                )
            },
            UGEE_STATUS_ABI_MISMATCH
        );
        unsafe { ugee_engine_destroy(handle) };
    }

    #[test]
    fn target_and_input_limits_are_validated_at_the_abi_boundary() {
        let handle = engine();
        let file_name = CString::new("invalid.bin").unwrap();
        let input = [0_u8; 8];
        let mut required = 0;
        assert_eq!(
            unsafe {
                ugee_engine_analyze_bytes(
                    handle,
                    file_name.as_ptr(),
                    input.as_ptr(),
                    input.len(),
                    99,
                    ptr::null_mut(),
                    0,
                    &mut required,
                )
            },
            UGEE_STATUS_INVALID_ARGUMENT
        );
        unsafe { ugee_engine_destroy(handle) };
    }
}
