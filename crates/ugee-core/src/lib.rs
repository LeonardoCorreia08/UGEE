mod application;
mod error;
mod paths;

pub use application::{CoreOverview, UgeeCore};
pub use error::CoreError;
pub use paths::CorePaths;

pub use ugee_config::{Setting, SettingKind, SettingValue, SettingsCatalog, SettingsStats};
pub use ugee_domain::{
    CatalogStats, GameCatalog, GameCatalogStats, GameEntry, GameEntryKind, Platform,
    PlatformCatalog,
};
pub use ugee_launch::{LaunchPlan, LaunchSelection};
pub use ugee_media::{MediaCatalogStats, MediaResolver, ResolvedMediaCatalog};
pub use ugee_orchestrator::{ProcessState, SessionId, SessionSnapshot};
pub use ugee_runtime::{ExecutionOptions, PreparedLaunch, RuntimeBindings};

pub use ugee_state::{
    AppState, CURRENT_SCHEMA_VERSION, DEFAULT_RECENT_LIMIT, GameIdentity, PlatformPreferences,
    RecentGame, StateStore, StateStoreError,
};

pub use ugee_query::{
    DEFAULT_PAGE_SIZE, GameLibraryIndex, GameQuery, GameQueryEngine, GameQueryItem, GameQueryPage,
    MAX_PAGE_SIZE, QueryError, SortDirection, SortField,
};

pub use ugee_scan::{
    ScanDiagnostic, ScanDiagnosticKind, ScanError, ScanOptions, ScanResult, ScanStats,
    scan_platform,
};

pub use ugee_reconcile::{
    EntryMatch, IndexedPath, PathComparison, PathConflict, ReconcileError, ReconcileOptions,
    ReconcilePlan, ReconcileStats, build_reconcile_plan,
};

pub use ugee_apply::{ApplyError, ApplyOptions, ApplyReport};

pub use ugee_sync::{
    DraftOptions, DraftStats, GamelistDraft, GamelistDraftError, build_gamelist_draft,
    serialize_gamelist_xml,
};

pub use ugee_audit::{
    AuditFinding, AuditFindingKind, AuditOptions, AuditReport, AuditSeverity, AuditStats,
    audit_catalog,
};

pub use ugee_emulator::{EmulatorProfile, EmulatorProfileCatalog, EmulatorProfileError};
pub use ugee_input::{
    AxisDirection, ControlBinding, DeviceMatch, HatDirection, InputProfile, InputProfileCatalog,
    InputProfileError, InputSource, LogicalControl,
};

pub use ugee_binary::{
    BinaryFamily, BinaryFormat, BinaryIdentification, BinaryInspectError, BinaryInspectionReport,
    BinaryInspector, CpuArchitecture, DetectionConfidence, DetectionEvidence, DetectionMethod,
    Endianness,
};

pub use ugee_recompiler::{
    AddressSpace, AddressingMode, AnalysisOptions, AnalysisReport, BasicBlock, ConsoleTarget,
    ContainerKind, ContainerReport, Decode65816Config, DecodedInstruction, ExecutableSection,
    FallbackBlock, HostAbi, IrFunction, IrOp, IrType, IrValue, Isa, IsaDescriptor, LinkReport,
    MemoryMap, MemoryRegion, NativeCode, OptimizationStats, PackageManifest,
    PackageValidationReport, PackagedBlock, ProgramImage, PsxExeHeader, RecompileOptions,
    RecompileSummary, RecompilerError, Relocation, RelocationKind, SnesHeader, SnesMapping, Symbol,
    analyze_bytes, analyze_file, apply_relocations, build_control_flow, decode_65816,
    decode_mips_r3000a, extract_psx_boot_executable, extract_psx_boot_executable_from_bytes,
    extract_psx_boot_executable_from_cue, generate_x86_64, inspect_container,
    inspect_container_bytes, optimize_ir, recompile_file, validate_ir, validate_package_directory,
};

/// API gráfica do UGEE (a GPU só é inicializada sob demanda).
pub mod graphics {
    pub use ugee_renderer::*;
}

/// Serviços de inteligência artificial do UGEE (runtime Python/PyTorch).
pub mod ai {
    pub use ugee_ai::*;
}

/// Catálogo, instalação e resolução de pacotes gráficos HD.
pub mod hd_packages {
    pub use ugee_packages::*;
}
