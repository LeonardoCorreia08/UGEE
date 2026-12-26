//! Execução de blocos x86-64 empacotados e despacho por PC convidado.
//!
//! O dispatcher não interpreta blocos marcados como fallback: ele os devolve
//! explicitamente ao chamador, que deve executar o caminho de referência.

use crate::{
    backend::{
        CONTEXT_REGISTER_COUNT, HostAbi, NATIVE_BUS_ERROR_SENTINEL, NATIVE_FALLBACK_SENTINEL,
    },
    error::RecompilerError,
    model::ConsoleTarget,
    package::{FallbackBlock, PackageManifest, PackagedBlock, validate_package_directory},
    platforms::{atari2600::Atari2600Bus, psx::PsxBus, snes::SnesBus},
};
use std::{
    collections::HashMap,
    ffi::c_void,
    fs,
    panic::{AssertUnwindSafe, catch_unwind},
    path::Path,
    ptr::{self, NonNull},
};

/// Callback ABI utilizado pelo código nativo.
/// Retorne 0 em sucesso; qualquer valor diferente de zero sinaliza falha.
pub type NativeBusReadCallback = unsafe extern "C" fn(*mut c_void, u32, u8, *mut u64) -> i32;
pub type NativeBusWriteCallback = unsafe extern "C" fn(*mut c_void, u32, u8, u64) -> i32;

/// Contexto C compartilhado pelo backend e pelo dispatcher.
/// O layout é deliberadamente fixo; os offsets estão publicados em `backend`.
#[repr(C)]
pub struct NativeExecutionContext {
    pub memory_pointer: *mut u8,
    pub memory_length: u64,
    pub registers: [u64; CONTEXT_REGISTER_COUNT as usize],
    bus_userdata: *mut c_void,
    bus_read: Option<NativeBusReadCallback>,
    bus_write: Option<NativeBusWriteCallback>,
}

impl Default for NativeExecutionContext {
    fn default() -> Self {
        Self {
            memory_pointer: ptr::null_mut(),
            memory_length: 0,
            registers: [0; CONTEXT_REGISTER_COUNT as usize],
            bus_userdata: ptr::null_mut(),
            bus_read: None,
            bus_write: None,
        }
    }
}

impl NativeExecutionContext {
    /// Lê a memória convidada pelo mesmo barramento usado pelo código nativo.
    pub fn read_bus(&mut self, address: u32, bits: u8) -> Result<u64, RecompilerError> {
        let callback = self.bus_read.ok_or_else(|| {
            RecompilerError::NativeExecution(
                "callback de leitura do barramento não conectado".into(),
            )
        })?;
        let mut value = 0u64;
        let status = unsafe { callback(self.bus_userdata, address, bits, &mut value as *mut u64) };
        if status != 0 {
            return Err(RecompilerError::NativeExecution(format!(
                "callback de leitura falhou em 0x{address:X} ({bits} bits)"
            )));
        }
        Ok(value)
    }

    /// Escreve a memória convidada pelo mesmo barramento usado pelo código nativo.
    pub fn write_bus(&mut self, address: u32, bits: u8, value: u64) -> Result<(), RecompilerError> {
        let callback = self.bus_write.ok_or_else(|| {
            RecompilerError::NativeExecution(
                "callback de escrita do barramento não conectado".into(),
            )
        })?;
        let status = unsafe { callback(self.bus_userdata, address, bits, value) };
        if status != 0 {
            return Err(RecompilerError::NativeExecution(format!(
                "callback de escrita falhou em 0x{address:X} ({bits} bits)"
            )));
        }
        Ok(())
    }
}

/// Interface única chamada pelos blocos nativos para ler/escrever memória convidada.
pub trait NativeMemoryBus {
    fn read(&mut self, address: u32, bits: u8) -> Result<u64, String>;
    fn write(&mut self, address: u32, bits: u8, value: u64) -> Result<(), String>;
}

impl NativeMemoryBus for PsxBus {
    fn read(&mut self, address: u32, bits: u8) -> Result<u64, String> {
        match bits {
            8 => self
                .read8(address)
                .map(u64::from)
                .map_err(|error| error.to_string()),
            16 => self
                .read16(address)
                .map(u64::from)
                .map_err(|error| error.to_string()),
            32 => self
                .read32(address)
                .map(u64::from)
                .map_err(|error| error.to_string()),
            _ => Err(format!("largura PSX não suportada: {bits}")),
        }
    }

    fn write(&mut self, address: u32, bits: u8, value: u64) -> Result<(), String> {
        match bits {
            8 => self.write8(address, value as u8),
            16 => self.write16(address, value as u16),
            32 => self.write32(address, value as u32),
            _ => return Err(format!("largura PSX não suportada: {bits}")),
        }
        .map_err(|error| error.to_string())
    }
}

impl NativeMemoryBus for SnesBus {
    fn read(&mut self, address: u32, bits: u8) -> Result<u64, String> {
        match bits {
            8 => self
                .read8(address)
                .map(u64::from)
                .map_err(|error| error.to_string()),
            16 => self
                .read16(address)
                .map(u64::from)
                .map_err(|error| error.to_string()),
            _ => Err(format!("largura SNES não suportada: {bits}")),
        }
    }

    fn write(&mut self, address: u32, bits: u8, value: u64) -> Result<(), String> {
        match bits {
            8 => self.write8(address, value as u8),
            16 => self.write16(address, value as u16),
            _ => return Err(format!("largura SNES não suportada: {bits}")),
        }
        .map_err(|error| error.to_string())
    }
}

impl NativeMemoryBus for Atari2600Bus {
    fn read(&mut self, address: u32, bits: u8) -> Result<u64, String> {
        if bits != 8 {
            return Err(format!("largura Atari 2600 não suportada: {bits}"));
        }
        self.read8(address as u16)
            .map(u64::from)
            .map_err(|error| error.to_string())
    }

    fn write(&mut self, address: u32, bits: u8, value: u64) -> Result<(), String> {
        if bits != 8 {
            return Err(format!("largura Atari 2600 não suportada: {bits}"));
        }
        self.write8(address as u16, value as u8)
            .map_err(|error| error.to_string())
    }
}

/// Mantém o barramento vivo enquanto os callbacks apontam para ele.
pub struct NativeContextHandle {
    context: NativeExecutionContext,
    bus_storage: Box<Box<dyn NativeMemoryBus>>,
}

impl NativeContextHandle {
    pub fn new(bus: impl NativeMemoryBus + 'static) -> Self {
        let mut bus_storage: Box<Box<dyn NativeMemoryBus>> = Box::new(Box::new(bus));
        let userdata = (&mut *bus_storage as *mut Box<dyn NativeMemoryBus>).cast::<c_void>();
        let context = NativeExecutionContext {
            bus_userdata: userdata,
            bus_read: Some(native_bus_read),
            bus_write: Some(native_bus_write),
            ..NativeExecutionContext::default()
        };
        Self {
            context,
            bus_storage,
        }
    }

    pub fn context(&self) -> &NativeExecutionContext {
        &self.context
    }

    pub fn context_mut(&mut self) -> &mut NativeExecutionContext {
        &mut self.context
    }

    pub fn bus_mut(&mut self) -> &mut dyn NativeMemoryBus {
        self.bus_storage.as_mut().as_mut()
    }

    pub fn set_register(&mut self, index: usize, value: u64) -> Result<(), RecompilerError> {
        let register = self.context.registers.get_mut(index).ok_or_else(|| {
            RecompilerError::InvalidConfiguration(format!(
                "índice de registrador convidado fora do contexto: {index}"
            ))
        })?;
        *register = value;
        Ok(())
    }
}

unsafe extern "C" fn native_bus_read(
    userdata: *mut c_void,
    address: u32,
    bits: u8,
    output: *mut u64,
) -> i32 {
    if userdata.is_null() || output.is_null() {
        return 1;
    }
    let result = catch_unwind(AssertUnwindSafe(|| {
        // userdata aponta para o Box<dyn NativeMemoryBus> mantido pelo handle.
        let bus = unsafe { &mut *userdata.cast::<Box<dyn NativeMemoryBus>>() };
        bus.as_mut().read(address, bits)
    }));
    match result {
        Ok(Ok(value)) => {
            unsafe { *output = value };
            0
        }
        _ => 1,
    }
}

unsafe extern "C" fn native_bus_write(
    userdata: *mut c_void,
    address: u32,
    bits: u8,
    value: u64,
) -> i32 {
    if userdata.is_null() {
        return 1;
    }
    let result = catch_unwind(AssertUnwindSafe(|| {
        let bus = unsafe { &mut *userdata.cast::<Box<dyn NativeMemoryBus>>() };
        bus.as_mut().write(address, bits, value)
    }));
    match result {
        Ok(Ok(())) => 0,
        _ => 1,
    }
}

/// Um bloco nativo carregado em memória executável protegida contra escrita.
pub struct NativeBlock {
    pub block_id: u32,
    pub guest_entry: u64,
    pub entry_offset: u64,
    memory: ExecutableMemory,
}

impl NativeBlock {
    fn load(block: &PackagedBlock, native_blob: &[u8]) -> Result<Self, RecompilerError> {
        let start = usize::try_from(block.native_offset).map_err(|_| {
            RecompilerError::InvalidFormat("offset nativo não cabe em usize".into())
        })?;
        let size = usize::try_from(block.native_size).map_err(|_| {
            RecompilerError::InvalidFormat("tamanho nativo não cabe em usize".into())
        })?;
        let end = start.checked_add(size).ok_or_else(|| {
            RecompilerError::InvalidFormat("intervalo de código nativo excede usize".into())
        })?;
        let code = native_blob.get(start..end).ok_or_else(|| {
            RecompilerError::InvalidFormat(format!(
                "bloco {} aponta para fora de native_blocks.bin",
                block.block_id
            ))
        })?;
        if code.is_empty() || block.native_entry_offset >= code.len() as u64 {
            return Err(RecompilerError::InvalidFormat(format!(
                "bloco {} possui código vazio ou entrada fora do intervalo",
                block.block_id
            )));
        }
        let memory = ExecutableMemory::allocate(code)?;
        Ok(Self {
            block_id: block.block_id,
            guest_entry: block.guest_entry,
            entry_offset: block.native_entry_offset,
            memory,
        })
    }

    fn execute(&self, context: &mut NativeExecutionContext) -> Result<u32, RecompilerError> {
        let offset = usize::try_from(self.entry_offset).map_err(|_| {
            RecompilerError::InvalidFormat("offset de entrada nativa não cabe em usize".into())
        })?;
        let entry = unsafe { self.memory.pointer.as_ptr().add(offset) };
        let function: unsafe extern "C" fn(*mut NativeExecutionContext) -> u32 =
            unsafe { std::mem::transmute(entry) };
        // As guards seguras de entrada retornam NATIVE_FALLBACK_SENTINEL.
        // Erros de callback retornam NATIVE_BUS_ERROR_SENTINEL e são fatais:
        // reiniciar o bloco no PC inicial repetiria efeitos colaterais prévios.
        let next_pc = unsafe { function(context as *mut NativeExecutionContext) };
        Ok(next_pc)
    }
}

/// Programa nativo pronto para despacho. Blocos de fallback são devolvidos
/// explicitamente; não são executados silenciosamente como código nativo.
pub struct NativeProgram {
    pub target: ConsoleTarget,
    pub blocks: HashMap<u64, NativeBlock>,
    fallback: HashMap<u64, FallbackBlock>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DispatchOutcome {
    FallbackRequired {
        pc: u64,
        block_id: u32,
        reason: String,
        blocks_executed: usize,
    },
    BlockNotFound {
        pc: u64,
        blocks_executed: usize,
    },
    BlockLimitReached {
        pc: u64,
        blocks_executed: usize,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReferenceStepAction {
    Continue { next_pc: u64 },
    Halt,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NativeRunOutcome {
    Halted {
        pc: u64,
        steps: u64,
        native_blocks_executed: u64,
        reference_steps: u64,
    },
    StepLimitReached {
        pc: u64,
        steps: u64,
        native_blocks_executed: u64,
        reference_steps: u64,
    },
}

impl NativeProgram {
    /// Valida todos os artefatos do pacote antes de carregar qualquer bloco.
    pub fn load_package(directory: impl AsRef<Path>) -> Result<Self, RecompilerError> {
        let directory = directory.as_ref();
        validate_package_directory(directory)?;

        let manifest_path = directory.join("manifest.json");
        let manifest_bytes = fs::read(&manifest_path).map_err(|error| RecompilerError::Io {
            path: manifest_path.clone(),
            source: error,
        })?;
        let manifest: PackageManifest =
            serde_json::from_slice(&manifest_bytes).map_err(|error| {
                RecompilerError::InvalidFormat(format!("manifest.json inválido: {error}"))
            })?;
        let expected_abi = current_host_abi()?;
        let package_abi = match manifest.native_abi.as_str() {
            "windows_x64" => HostAbi::WindowsX64,
            "system_v" => HostAbi::SystemV,
            other => {
                return Err(RecompilerError::Unsupported(format!(
                    "ABI nativa do pacote não suportada: {other}"
                )));
            }
        };
        if package_abi != expected_abi {
            return Err(RecompilerError::Unsupported(format!(
                "pacote usa ABI {package_abi:?}, mas este host requer {expected_abi:?}"
            )));
        }

        let blocks_path = directory.join("native_blocks.json");
        let blocks_bytes = fs::read(&blocks_path).map_err(|error| RecompilerError::Io {
            path: blocks_path.clone(),
            source: error,
        })?;
        let packaged_blocks: Vec<PackagedBlock> =
            serde_json::from_slice(&blocks_bytes).map_err(|error| {
                RecompilerError::InvalidFormat(format!("native_blocks.json inválido: {error}"))
            })?;

        let fallback_path = directory.join("fallback_blocks.json");
        let fallback_bytes = fs::read(&fallback_path).map_err(|error| RecompilerError::Io {
            path: fallback_path.clone(),
            source: error,
        })?;
        let fallback_blocks: Vec<FallbackBlock> =
            serde_json::from_slice(&fallback_bytes).map_err(|error| {
                RecompilerError::InvalidFormat(format!("fallback_blocks.json inválido: {error}"))
            })?;

        let native_path = directory.join("native_blocks.bin");
        let native_blob = fs::read(&native_path).map_err(|error| RecompilerError::Io {
            path: native_path.clone(),
            source: error,
        })?;

        let mut blocks = HashMap::with_capacity(packaged_blocks.len());
        for block in &packaged_blocks {
            let native = NativeBlock::load(block, &native_blob)?;
            if blocks.insert(native.guest_entry, native).is_some() {
                return Err(RecompilerError::InvalidFormat(format!(
                    "PC de entrada nativa duplicado no pacote: 0x{:X}",
                    block.guest_entry
                )));
            }
        }
        let mut fallback = HashMap::with_capacity(fallback_blocks.len());
        for block in fallback_blocks {
            if fallback.insert(block.guest_entry, block.clone()).is_some() {
                return Err(RecompilerError::InvalidFormat(format!(
                    "PC de fallback duplicado no pacote: 0x{:X}",
                    block.guest_entry
                )));
            }
        }
        Ok(Self {
            target: manifest.target,
            blocks,
            fallback,
        })
    }

    /// Executa blocos nativos sequencialmente até encontrar fallback, PC ausente
    /// ou atingir `max_blocks`. O chamador decide como executar o fallback.
    pub fn dispatch(
        &self,
        context: &mut NativeExecutionContext,
        start_pc: u64,
        max_blocks: usize,
    ) -> Result<DispatchOutcome, RecompilerError> {
        if max_blocks == 0 {
            return Err(RecompilerError::InvalidConfiguration(
                "max_blocks precisa ser maior que zero".into(),
            ));
        }
        if start_pc > u32::MAX as u64 {
            return Err(RecompilerError::InvalidConfiguration(format!(
                "PC convidado excede o espaço de despacho de 32 bits: 0x{start_pc:X}"
            )));
        }

        let mut pc = start_pc;
        let mut blocks_executed = 0usize;
        loop {
            if let Some(block) = self.blocks.get(&pc) {
                let next_pc = block.execute(context)?;
                blocks_executed += 1;
                if next_pc == NATIVE_BUS_ERROR_SENTINEL {
                    return Err(RecompilerError::NativeExecution(format!(
                        "o barramento retornou erro durante o bloco {} iniciado em 0x{pc:X}; o bloco não foi reiniciado para evitar repetir efeitos colaterais",
                        block.block_id
                    )));
                }
                if next_pc == NATIVE_FALLBACK_SENTINEL {
                    return Ok(DispatchOutcome::FallbackRequired {
                        pc,
                        block_id: block.block_id,
                        reason: "uma guarda de entrada exigiu o caminho de fallback antes dos efeitos do bloco".into(),
                        // O bloco foi invocado apenas para avaliar uma guarda de entrada;
                        // nenhuma instrução convidada do bloco foi executada.
                        blocks_executed: blocks_executed.saturating_sub(1),
                    });
                }
                pc = u64::from(next_pc);
                update_guest_pc(self.target, &mut context.registers, pc);
                if blocks_executed >= max_blocks {
                    return Ok(DispatchOutcome::BlockLimitReached {
                        pc,
                        blocks_executed,
                    });
                }
                continue;
            }
            if let Some(block) = self.fallback.get(&pc) {
                return Ok(DispatchOutcome::FallbackRequired {
                    pc,
                    block_id: block.block_id,
                    reason: block.reason.clone(),
                    blocks_executed,
                });
            }
            return Ok(DispatchOutcome::BlockNotFound {
                pc,
                blocks_executed,
            });
        }
    }

    /// Executa blocos nativos e integra o callback de referência para cada PC
    /// sem bloco nativo ou marcado explicitamente como fallback. O callback
    /// deve executar uma unidade convidada, usar `read_bus`/`write_bus` para
    /// acessar a memória do console e informar o próximo PC ou HALT.
    pub fn dispatch_with_reference<F>(
        &self,
        context: &mut NativeExecutionContext,
        start_pc: u64,
        maximum_steps: u64,
        mut reference_step: F,
    ) -> Result<NativeRunOutcome, RecompilerError>
    where
        F: FnMut(&mut NativeExecutionContext, u64) -> Result<ReferenceStepAction, RecompilerError>,
    {
        if maximum_steps == 0 {
            return Err(RecompilerError::InvalidConfiguration(
                "maximum_steps precisa ser maior que zero".into(),
            ));
        }
        if start_pc > u32::MAX as u64 {
            return Err(RecompilerError::InvalidConfiguration(format!(
                "PC inicial excede 32 bits: 0x{start_pc:X}"
            )));
        }

        let mut pc = start_pc;
        let mut steps = 0u64;
        let mut native_blocks_executed = 0u64;
        let mut reference_steps = 0u64;

        while steps < maximum_steps {
            match self.dispatch(context, pc, 1)? {
                DispatchOutcome::BlockLimitReached {
                    pc: next_pc,
                    blocks_executed,
                } => {
                    let executed = blocks_executed as u64;
                    steps = steps.saturating_add(executed);
                    native_blocks_executed = native_blocks_executed.saturating_add(executed);
                    pc = next_pc;
                }
                DispatchOutcome::FallbackRequired {
                    pc: fallback_pc,
                    blocks_executed,
                    ..
                }
                | DispatchOutcome::BlockNotFound {
                    pc: fallback_pc,
                    blocks_executed,
                } => {
                    let executed = blocks_executed as u64;
                    steps = steps.saturating_add(executed);
                    native_blocks_executed = native_blocks_executed.saturating_add(executed);
                    pc = fallback_pc;

                    if steps >= maximum_steps {
                        break;
                    }
                    match reference_step(context, pc)? {
                        ReferenceStepAction::Halt => {
                            steps = steps.saturating_add(1);
                            reference_steps = reference_steps.saturating_add(1);
                            return Ok(NativeRunOutcome::Halted {
                                pc,
                                steps,
                                native_blocks_executed,
                                reference_steps,
                            });
                        }
                        ReferenceStepAction::Continue { next_pc } => {
                            if next_pc > u32::MAX as u64 {
                                return Err(RecompilerError::NativeExecution(format!(
                                    "callback de referência retornou PC fora de 32 bits: 0x{next_pc:X}"
                                )));
                            }
                            steps = steps.saturating_add(1);
                            reference_steps = reference_steps.saturating_add(1);
                            pc = next_pc;
                            update_guest_pc(self.target, &mut context.registers, pc);
                        }
                    }
                }
            }
        }

        Ok(NativeRunOutcome::StepLimitReached {
            pc,
            steps,
            native_blocks_executed,
            reference_steps,
        })
    }
}

fn update_guest_pc(target: ConsoleTarget, registers: &mut [u64; 40], pc: u64) {
    match target {
        ConsoleTarget::Snes => {
            registers[7] = pc & 0xFFFF;
            registers[6] = (pc >> 16) & 0xFF;
        }
        ConsoleTarget::Atari2600 => registers[5] = pc & 0xFFFF,
        ConsoleTarget::Psx => {}
    }
}

fn current_host_abi() -> Result<HostAbi, RecompilerError> {
    #[cfg(all(target_arch = "x86_64", target_os = "windows"))]
    {
        return Ok(HostAbi::WindowsX64);
    }
    #[cfg(all(target_arch = "x86_64", target_os = "linux"))]
    {
        return Ok(HostAbi::SystemV);
    }
    #[allow(unreachable_code)]
    Err(RecompilerError::Unsupported(
        "execução nativa UGEE requer host x86-64 Windows ou System V suportado".into(),
    ))
}

struct ExecutableMemory {
    pointer: NonNull<u8>,
    #[cfg(target_os = "linux")]
    length: usize,
}

impl ExecutableMemory {
    fn allocate(code: &[u8]) -> Result<Self, RecompilerError> {
        if code.is_empty() {
            return Err(RecompilerError::InvalidFormat(
                "não é possível mapear um bloco nativo vazio".into(),
            ));
        }
        #[cfg(target_os = "windows")]
        {
            return allocate_windows(code);
        }
        #[cfg(target_os = "linux")]
        {
            return allocate_linux(code);
        }
        #[allow(unreachable_code)]
        Err(RecompilerError::Unsupported(
            "memória executável está habilitada apenas para Windows e Linux x86-64 nesta versão"
                .into(),
        ))
    }
}

#[cfg(target_os = "windows")]
fn allocate_windows(code: &[u8]) -> Result<ExecutableMemory, RecompilerError> {
    use std::ffi::c_void;
    use std::ptr::null_mut;

    const MEM_COMMIT: u32 = 0x1000;
    const MEM_RESERVE: u32 = 0x2000;
    const MEM_RELEASE: u32 = 0x8000;
    const PAGE_READWRITE: u32 = 0x04;
    const PAGE_EXECUTE_READ: u32 = 0x20;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn VirtualAlloc(
            address: *mut c_void,
            size: usize,
            allocation_type: u32,
            protection: u32,
        ) -> *mut c_void;
        fn VirtualProtect(address: *mut c_void, size: usize, protection: u32, old: *mut u32)
        -> i32;
        fn VirtualFree(address: *mut c_void, size: usize, free_type: u32) -> i32;
        fn GetCurrentProcess() -> *mut c_void;
        fn FlushInstructionCache(process: *mut c_void, address: *const c_void, size: usize) -> i32;
    }

    let allocation = unsafe {
        VirtualAlloc(
            null_mut(),
            code.len(),
            MEM_COMMIT | MEM_RESERVE,
            PAGE_READWRITE,
        )
    };
    let pointer = NonNull::new(allocation.cast::<u8>()).ok_or_else(|| {
        RecompilerError::NativeExecution(
            "VirtualAlloc não conseguiu reservar memória executável".into(),
        )
    })?;
    unsafe { ptr::copy_nonoverlapping(code.as_ptr(), pointer.as_ptr(), code.len()) };
    let mut old = 0u32;
    let protected = unsafe { VirtualProtect(allocation, code.len(), PAGE_EXECUTE_READ, &mut old) };
    if protected == 0 {
        unsafe { VirtualFree(allocation, 0, MEM_RELEASE) };
        return Err(RecompilerError::NativeExecution(
            "VirtualProtect não conseguiu tornar o bloco executável".into(),
        ));
    }
    let flushed = unsafe { FlushInstructionCache(GetCurrentProcess(), allocation, code.len()) };
    if flushed == 0 {
        unsafe { VirtualFree(allocation, 0, MEM_RELEASE) };
        return Err(RecompilerError::NativeExecution(
            "FlushInstructionCache falhou para o bloco nativo".into(),
        ));
    }
    Ok(ExecutableMemory { pointer })
}

#[cfg(target_os = "windows")]
impl Drop for ExecutableMemory {
    fn drop(&mut self) {
        use std::ffi::c_void;
        const MEM_RELEASE: u32 = 0x8000;
        unsafe extern "system" {
            fn VirtualFree(address: *mut c_void, size: usize, free_type: u32) -> i32;
        }
        unsafe { VirtualFree(self.pointer.as_ptr().cast(), 0, MEM_RELEASE) };
    }
}

#[cfg(target_os = "linux")]
fn allocate_linux(code: &[u8]) -> Result<ExecutableMemory, RecompilerError> {
    use std::ffi::c_void;

    const PROT_READ: i32 = 0x1;
    const PROT_WRITE: i32 = 0x2;
    const PROT_EXEC: i32 = 0x4;
    const MAP_PRIVATE: i32 = 0x02;
    const MAP_ANONYMOUS: i32 = 0x20;

    unsafe extern "C" {
        fn mmap(
            address: *mut c_void,
            length: usize,
            protection: i32,
            flags: i32,
            fd: i32,
            offset: i64,
        ) -> *mut c_void;
        fn mprotect(address: *mut c_void, length: usize, protection: i32) -> i32;
        fn munmap(address: *mut c_void, length: usize) -> i32;
    }

    let allocation = unsafe {
        mmap(
            ptr::null_mut(),
            code.len(),
            PROT_READ | PROT_WRITE,
            MAP_PRIVATE | MAP_ANONYMOUS,
            -1,
            0,
        )
    };
    if allocation as isize == -1 {
        return Err(RecompilerError::NativeExecution(
            "mmap não conseguiu reservar memória para código nativo".into(),
        ));
    }
    let pointer = NonNull::new(allocation.cast::<u8>())
        .ok_or_else(|| RecompilerError::NativeExecution("mmap retornou ponteiro nulo".into()))?;
    unsafe { ptr::copy_nonoverlapping(code.as_ptr(), pointer.as_ptr(), code.len()) };
    if unsafe { mprotect(allocation, code.len(), PROT_READ | PROT_EXEC) } != 0 {
        unsafe { munmap(allocation, code.len()) };
        return Err(RecompilerError::NativeExecution(
            "mprotect não conseguiu proteger o código como RX".into(),
        ));
    }
    Ok(ExecutableMemory {
        pointer,
        length: code.len(),
    })
}

#[cfg(target_os = "linux")]
impl Drop for ExecutableMemory {
    fn drop(&mut self) {
        use std::ffi::c_void;
        unsafe extern "C" {
            fn munmap(address: *mut c_void, length: usize) -> i32;
        }
        unsafe { munmap(self.pointer.as_ptr().cast(), self.length) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::{
        CONTEXT_BUS_READ_CALLBACK_OFFSET, CONTEXT_BUS_USERDATA_OFFSET,
        CONTEXT_BUS_WRITE_CALLBACK_OFFSET, CONTEXT_MEMORY_LENGTH_OFFSET,
        CONTEXT_MEMORY_POINTER_OFFSET, CONTEXT_REGISTERS_OFFSET, CONTEXT_SIZE,
    };

    struct TestMemory([u8; 256]);
    impl NativeMemoryBus for TestMemory {
        fn read(&mut self, address: u32, bits: u8) -> Result<u64, String> {
            let bytes = usize::from(bits / 8);
            if !matches!(bits, 8 | 16 | 32) || address as usize + bytes > self.0.len() {
                return Err("acesso fora do fixture".into());
            }
            let mut value = 0u64;
            for index in 0..bytes {
                value |= u64::from(self.0[address as usize + index]) << (index * 8);
            }
            Ok(value)
        }
        fn write(&mut self, address: u32, bits: u8, value: u64) -> Result<(), String> {
            let bytes = usize::from(bits / 8);
            if !matches!(bits, 8 | 16 | 32) || address as usize + bytes > self.0.len() {
                return Err("acesso fora do fixture".into());
            }
            for index in 0..bytes {
                self.0[address as usize + index] = (value >> (index * 8)) as u8;
            }
            Ok(())
        }
    }

    #[test]
    fn reference_callback_uses_the_same_bus_and_can_halt() {
        let program = NativeProgram {
            target: ConsoleTarget::Psx,
            blocks: HashMap::new(),
            fallback: HashMap::from([(
                0x8001_0000,
                FallbackBlock {
                    guest_entry: 0x8001_0000,
                    block_id: 4,
                    reason: "fixture de fallback".into(),
                    ir: None,
                },
            )]),
        };
        let mut context = NativeContextHandle::new(TestMemory([0; 256]));
        let mut callback_count = 0u64;
        let outcome = program
            .dispatch_with_reference(context.context_mut(), 0x8001_0000, 4, |context, pc| {
                callback_count += 1;
                if callback_count == 1 {
                    context.write_bus(0x20, 8, 0x5A)?;
                    assert_eq!(context.read_bus(0x20, 8)?, 0x5A);
                    Ok(ReferenceStepAction::Continue { next_pc: pc + 4 })
                } else {
                    Ok(ReferenceStepAction::Halt)
                }
            })
            .unwrap();
        assert_eq!(callback_count, 2);
        assert_eq!(context.bus_mut().read(0x20, 8).unwrap(), 0x5A);
        assert_eq!(
            outcome,
            NativeRunOutcome::Halted {
                pc: 0x8001_0004,
                steps: 2,
                native_blocks_executed: 0,
                reference_steps: 2,
            }
        );
    }

    #[cfg(all(
        target_arch = "x86_64",
        any(target_os = "windows", target_os = "linux")
    ))]
    #[test]
    fn reference_callback_resumes_execution_at_a_native_block() {
        let code = [0xB8, 0x08, 0x10, 0x00, 0x00, 0xC3]; // mov eax,0x1008; ret
        let memory = ExecutableMemory::allocate(&code).unwrap();
        let native = NativeBlock {
            block_id: 5,
            guest_entry: 0x1004,
            entry_offset: 0,
            memory,
        };
        let program = NativeProgram {
            target: ConsoleTarget::Psx,
            blocks: HashMap::from([(0x1004, native)]),
            fallback: HashMap::from([(
                0x1000,
                FallbackBlock {
                    guest_entry: 0x1000,
                    block_id: 4,
                    reason: "fixture de fallback".into(),
                    ir: None,
                },
            )]),
        };
        let mut context = NativeContextHandle::new(TestMemory([0; 256]));
        let mut callbacks = 0u64;
        let outcome = program
            .dispatch_with_reference(context.context_mut(), 0x1000, 4, |_context, pc| {
                callbacks += 1;
                if pc == 0x1000 {
                    Ok(ReferenceStepAction::Continue { next_pc: 0x1004 })
                } else {
                    Ok(ReferenceStepAction::Halt)
                }
            })
            .unwrap();
        assert_eq!(callbacks, 2);
        assert_eq!(
            outcome,
            NativeRunOutcome::Halted {
                pc: 0x1008,
                steps: 3,
                native_blocks_executed: 1,
                reference_steps: 2,
            }
        );
    }

    #[test]
    fn native_context_layout_matches_generated_offsets() {
        use std::mem::{offset_of, size_of};
        assert_eq!(
            offset_of!(NativeExecutionContext, memory_pointer),
            CONTEXT_MEMORY_POINTER_OFFSET as usize
        );
        assert_eq!(
            offset_of!(NativeExecutionContext, memory_length),
            CONTEXT_MEMORY_LENGTH_OFFSET as usize
        );
        assert_eq!(
            offset_of!(NativeExecutionContext, registers),
            CONTEXT_REGISTERS_OFFSET as usize
        );
        assert_eq!(
            offset_of!(NativeExecutionContext, bus_userdata),
            CONTEXT_BUS_USERDATA_OFFSET as usize
        );
        assert_eq!(
            offset_of!(NativeExecutionContext, bus_read),
            CONTEXT_BUS_READ_CALLBACK_OFFSET as usize
        );
        assert_eq!(
            offset_of!(NativeExecutionContext, bus_write),
            CONTEXT_BUS_WRITE_CALLBACK_OFFSET as usize
        );
        assert_eq!(size_of::<NativeExecutionContext>(), CONTEXT_SIZE as usize);
    }

    #[test]
    fn native_bus_callbacks_round_trip_values_and_propagate_errors() {
        let handle = NativeContextHandle::new(TestMemory([0; 256]));
        let mut output = 0u64;
        let read = handle.context.bus_read.unwrap();
        let write = handle.context.bus_write.unwrap();
        let userdata = handle.context.bus_userdata;
        assert_eq!(unsafe { write(userdata, 0x10, 16, 0xBEEF) }, 0);
        assert_eq!(unsafe { read(userdata, 0x10, 16, &mut output) }, 0);
        assert_eq!(output, 0xBEEF);
        assert_ne!(unsafe { read(userdata, 0xFF, 32, &mut output) }, 0);
    }
    #[cfg(all(
        target_arch = "x86_64",
        any(target_os = "windows", target_os = "linux")
    ))]
    #[test]
    fn generated_load_store_block_executes_through_native_bus_callbacks() {
        use crate::{
            backend::generate_x86_64,
            model::{IrFunction, IrOp, IrType, IrValue},
        };

        let abi = current_host_abi().unwrap();
        let function = IrFunction {
            name: "synthetic_bus_round_trip".into(),
            entry: 0x8001_0000,
            fallthrough_pc: 0x8001_0004,
            values: vec![
                IrValue {
                    id: 1,
                    ty: IrType::I32,
                    op: IrOp::Const { value: 0x10 },
                },
                IrValue {
                    id: 2,
                    ty: IrType::I16,
                    op: IrOp::Const { value: 0xBEEF },
                },
                IrValue {
                    id: 3,
                    ty: IrType::I1,
                    op: IrOp::Store {
                        address: 1,
                        value: 2,
                        bits: 16,
                    },
                },
                IrValue {
                    id: 4,
                    ty: IrType::I16,
                    op: IrOp::Load {
                        address: 1,
                        bits: 16,
                    },
                },
                IrValue {
                    id: 5,
                    ty: IrType::I1,
                    op: IrOp::WriteRegister {
                        register: "r8".into(),
                        value: 4,
                    },
                },
            ],
            block_ids: vec![0],
            warnings: Vec::new(),
        };
        let native = generate_x86_64(&function, ConsoleTarget::Psx, abi).unwrap();
        let memory = ExecutableMemory::allocate(&native.code).unwrap();
        let block = NativeBlock {
            block_id: 0,
            guest_entry: function.entry,
            entry_offset: native.entry_offset,
            memory,
        };
        let mut context = NativeContextHandle::new(TestMemory([0; 256]));
        let next_pc = block.execute(context.context_mut()).unwrap();

        assert_eq!(next_pc, function.fallthrough_pc as u32);
        assert_eq!(context.bus_mut().read(0x10, 16).unwrap(), 0xBEEF);
        assert_eq!(context.context().registers[8], 0xBEEF);
    }

    #[cfg(all(
        target_arch = "x86_64",
        any(target_os = "windows", target_os = "linux")
    ))]
    #[test]
    fn snes_decimal_guard_falls_back_before_any_block_side_effect() {
        use crate::{
            backend::generate_x86_64,
            model::{IrFunction, IrOp, IrType, IrValue},
        };

        let abi = current_host_abi().unwrap();
        let function = IrFunction {
            name: "snes_decimal_guard".into(),
            entry: 0x008000,
            fallthrough_pc: 0x008004,
            values: vec![
                IrValue {
                    id: 1,
                    ty: IrType::I16,
                    op: IrOp::Const { value: 0x55AA },
                },
                IrValue {
                    id: 2,
                    ty: IrType::I1,
                    op: IrOp::WriteRegister {
                        register: "A".into(),
                        value: 1,
                    },
                },
                IrValue {
                    id: 3,
                    ty: IrType::I16,
                    op: IrOp::ReadRegister {
                        register: "A".into(),
                    },
                },
                IrValue {
                    id: 4,
                    ty: IrType::I16,
                    op: IrOp::Const { value: 1 },
                },
                IrValue {
                    id: 5,
                    ty: IrType::I1,
                    op: IrOp::ReadFlag { flag: "C".into() },
                },
                IrValue {
                    id: 6,
                    ty: IrType::I16,
                    op: IrOp::Alu {
                        operation: "ADC".into(),
                        lhs: 3,
                        rhs: 4,
                        width: 16,
                        carry_in: Some(5),
                        decimal: false,
                    },
                },
                IrValue {
                    id: 7,
                    ty: IrType::I1,
                    op: IrOp::WriteRegister {
                        register: "A".into(),
                        value: 6,
                    },
                },
            ],
            block_ids: vec![0],
            warnings: Vec::new(),
        };
        let native = generate_x86_64(&function, ConsoleTarget::Snes, abi).unwrap();
        let memory = ExecutableMemory::allocate(&native.code).unwrap();
        let block = NativeBlock {
            block_id: 0,
            guest_entry: function.entry,
            entry_offset: native.entry_offset,
            memory,
        };
        let mut context = NativeContextHandle::new(TestMemory([0; 256]));
        context.context_mut().registers[0] = 0x1234;
        context.context_mut().registers[8] = 0x08; // D=1

        let next_pc = block.execute(context.context_mut()).unwrap();
        assert_eq!(next_pc, u32::MAX);
        assert_eq!(context.context().registers[0], 0x1234);
    }

    #[cfg(all(
        target_arch = "x86_64",
        any(target_os = "windows", target_os = "linux")
    ))]
    #[test]
    fn dispatcher_returns_runtime_guard_failures_as_fallback() {
        let code = [0xB8, 0xFF, 0xFF, 0xFF, 0xFF, 0xC3]; // mov eax,-1; ret
        let memory = ExecutableMemory::allocate(&code).unwrap();
        let block = NativeBlock {
            block_id: 7,
            guest_entry: 0x8001_0000,
            entry_offset: 0,
            memory,
        };
        let program = NativeProgram {
            target: ConsoleTarget::Psx,
            blocks: HashMap::from([(0x8001_0000, block)]),
            fallback: HashMap::new(),
        };
        let mut context = NativeContextHandle::new(TestMemory([0; 256]));
        let outcome = program
            .dispatch(context.context_mut(), 0x8001_0000, 8)
            .unwrap();
        assert!(matches!(
            outcome,
            DispatchOutcome::FallbackRequired {
                pc: 0x8001_0000,
                block_id: 7,
                blocks_executed: 0,
                ..
            }
        ));

        let mut reference_context = NativeContextHandle::new(TestMemory([0; 256]));
        let run = program
            .dispatch_with_reference(
                reference_context.context_mut(),
                0x8001_0000,
                1,
                |_context, _pc| Ok(ReferenceStepAction::Halt),
            )
            .unwrap();
        assert!(matches!(
            run,
            NativeRunOutcome::Halted {
                steps: 1,
                native_blocks_executed: 0,
                reference_steps: 1,
                ..
            }
        ));
    }

    #[cfg(all(
        target_arch = "x86_64",
        any(target_os = "windows", target_os = "linux")
    ))]
    #[test]
    fn bus_callback_failure_is_fatal_instead_of_restarting_the_block() {
        use crate::{
            backend::generate_x86_64,
            model::{IrFunction, IrOp, IrType, IrValue},
        };

        let abi = current_host_abi().unwrap();
        let function = IrFunction {
            name: "bus_failure_is_not_restartable".into(),
            entry: 0x8001_0000,
            fallthrough_pc: 0x8001_0004,
            values: vec![
                IrValue {
                    id: 1,
                    ty: IrType::I32,
                    op: IrOp::Const { value: 0xFF },
                },
                IrValue {
                    id: 2,
                    ty: IrType::I32,
                    op: IrOp::Load {
                        address: 1,
                        bits: 32,
                    },
                },
                IrValue {
                    id: 3,
                    ty: IrType::I1,
                    op: IrOp::WriteRegister {
                        register: "r8".into(),
                        value: 2,
                    },
                },
            ],
            block_ids: vec![0],
            warnings: Vec::new(),
        };
        let native = generate_x86_64(&function, ConsoleTarget::Psx, abi).unwrap();
        let memory = ExecutableMemory::allocate(&native.code).unwrap();
        let block = NativeBlock {
            block_id: 9,
            guest_entry: function.entry,
            entry_offset: native.entry_offset,
            memory,
        };
        let mut context = NativeContextHandle::new(TestMemory([0; 256]));
        assert_eq!(
            block.execute(context.context_mut()).unwrap(),
            NATIVE_BUS_ERROR_SENTINEL
        );

        let program = NativeProgram {
            target: ConsoleTarget::Psx,
            blocks: HashMap::from([(function.entry, block)]),
            fallback: HashMap::new(),
        };
        assert!(matches!(
            program.dispatch(context.context_mut(), function.entry, 1),
            Err(RecompilerError::NativeExecution(message)) if message.contains("não foi reiniciado")
        ));
    }
}
