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
pub use ugee_media::{
    MediaCatalogStats, MediaResolver, ResolvedMediaCatalog,
};
pub use ugee_orchestrator::{ProcessState, SessionId, SessionSnapshot};
pub use ugee_runtime::{ExecutionOptions, PreparedLaunch, RuntimeBindings};

pub use ugee_state::{
    AppState, GameIdentity, PlatformPreferences, RecentGame, StateStore,
    StateStoreError, CURRENT_SCHEMA_VERSION, DEFAULT_RECENT_LIMIT,
};

pub use ugee_query::{
    GameLibraryIndex, GameQuery, GameQueryEngine, GameQueryItem, GameQueryPage,
    QueryError, SortDirection, SortField, DEFAULT_PAGE_SIZE, MAX_PAGE_SIZE,
};

pub use ugee_scan::{
    scan_platform, ScanDiagnostic, ScanDiagnosticKind, ScanError, ScanOptions,
    ScanResult, ScanStats,
};

pub use ugee_reconcile::{
    build_reconcile_plan, EntryMatch, IndexedPath, PathComparison, PathConflict,
    ReconcileError, ReconcileOptions, ReconcilePlan, ReconcileStats,
};

pub use ugee_apply::{ApplyError, ApplyOptions, ApplyReport};

pub use ugee_sync::{
    build_gamelist_draft, serialize_gamelist_xml, DraftOptions, DraftStats,
    GamelistDraft, GamelistDraftError,
};

pub use ugee_audit::{
    audit_catalog, AuditFinding, AuditFindingKind, AuditOptions, AuditReport,
    AuditSeverity, AuditStats,
};

pub use ugee_emulator::{
    EmulatorProfile, EmulatorProfileCatalog, EmulatorProfileError,
};
pub use ugee_input::{
    AxisDirection, ControlBinding, DeviceMatch, HatDirection, InputProfile,
    InputProfileCatalog, InputProfileError, InputSource, LogicalControl,
};

pub use ugee_binary::{
    BinaryFamily, BinaryFormat, BinaryIdentification, BinaryInspectionReport,
    BinaryInspectError, BinaryInspector, CpuArchitecture, DetectionConfidence,
    DetectionEvidence, DetectionMethod, Endianness,
};

pub use ugee_recompiler::{
    analyze_bytes, analyze_file, recompile_file, inspect_container, extract_psx_boot_executable,
    extract_psx_boot_executable_from_bytes, extract_psx_boot_executable_from_cue, inspect_container_bytes, decode_65816, decode_mips_r3000a,
    build_control_flow, generate_x86_64, optimize_ir, validate_ir, apply_relocations,
    validate_package_directory,
    AnalysisOptions, AnalysisReport, AddressSpace, AddressingMode, BasicBlock, ConsoleTarget,
    ContainerKind, ContainerReport, Decode65816Config, DecodedInstruction, ExecutableSection,
    FallbackBlock, HostAbi, Isa, IsaDescriptor, IrFunction, IrOp, IrType, IrValue, LinkReport, MemoryMap,
    MemoryRegion, NativeCode, OptimizationStats, PackagedBlock, PackageManifest, PackageValidationReport, ProgramImage,
    PsxExeHeader, RecompileOptions, RecompileSummary, RecompilerError, Relocation, RelocationKind,
    SnesHeader, SnesMapping, Symbol,
};
