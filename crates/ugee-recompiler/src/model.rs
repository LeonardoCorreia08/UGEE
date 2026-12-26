use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum ConsoleTarget {
    Snes,
    Psx,
    Atari2600,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum SnesMapping {
    LoRom,
    HiRom,
    ExHiRom,
    Unknown,
}

#[derive(
    Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq, Hash, PartialOrd, Ord,
)]
#[serde(rename_all = "snake_case")]
pub enum AddressSpace {
    #[default]
    Cpu,
    Physical,
    Virtual,
    FileOffset,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MemoryRegion {
    pub name: String,
    pub start: u64,
    pub end_inclusive: u64,
    pub readable: bool,
    pub writable: bool,
    pub executable: bool,
    pub address_space: AddressSpace,
    pub description: String,
}
impl MemoryRegion {
    pub fn contains(&self, address: u64) -> bool {
        address >= self.start && address <= self.end_inclusive
    }
    pub fn size(&self) -> u64 {
        self.end_inclusive
            .saturating_sub(self.start)
            .saturating_add(1)
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MemoryMap {
    pub target: ConsoleTarget,
    pub profile: String,
    pub regions: Vec<MemoryRegion>,
    pub notes: Vec<String>,
}
impl MemoryMap {
    pub fn region_for(&self, address: u64) -> Option<&MemoryRegion> {
        self.regions
            .iter()
            .filter(|region| region.contains(address))
            .min_by_key(|region| region.size())
    }
    pub fn region_for_in_space(&self, address: u64, space: AddressSpace) -> Option<&MemoryRegion> {
        self.regions
            .iter()
            .filter(|region| region.address_space == space && region.contains(address))
            .min_by_key(|region| region.size())
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Isa {
    Wdc65816,
    MipsR3000A,
    Mos6507,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct IsaDescriptor {
    pub isa: Isa,
    pub name: String,
    pub word_bits: u8,
    pub address_bits: u8,
    pub endianness: String,
    pub features: Vec<String>,
    pub notes: Vec<String>,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AddressingMode {
    Implied,
    Accumulator,
    Immediate8,
    ImmediateM,
    ImmediateX,
    Immediate16,
    Direct,
    DirectX,
    DirectY,
    DirectIndirect,
    DirectIndirectX,
    DirectIndirectY,
    DirectLongIndirect,
    DirectLongIndirectY,
    StackRelative,
    StackRelativeIndirectY,
    Absolute,
    AbsoluteX,
    AbsoluteY,
    AbsoluteLong,
    AbsoluteLongX,
    AbsoluteIndirect,
    AbsoluteIndexedIndirect,
    AbsoluteIndirectLong,
    Relative8,
    Relative16,
    BlockMove,
    ImmediateAndRelative,
    Register,
    JumpRegister,
    Coprocessor,
    Unknown,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DecodedInstruction {
    pub address: u64,
    pub bytes: Vec<u8>,
    pub mnemonic: String,
    pub addressing_mode: AddressingMode,
    pub operand: Option<i64>,
    pub length: u8,
    pub is_branch: bool,
    pub is_conditional_branch: bool,
    pub is_call: bool,
    pub is_return: bool,
    pub is_terminator: bool,
    pub delay_slot: bool,
    pub supported_for_lifting: bool,
    pub notes: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ExecutableSection {
    pub name: String,
    pub file_offset: u64,
    pub file_size: u64,
    pub virtual_address: u64,
    pub memory_size: u64,
    pub executable: bool,
    pub writable: bool,
    pub notes: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProgramImage {
    pub target: ConsoleTarget,
    pub entry_point: u64,
    pub sections: Vec<ExecutableSection>,
    pub warnings: Vec<String>,
    pub source_sha256: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BasicBlock {
    pub id: u32,
    pub start_address: u64,
    pub end_address: u64,
    pub instruction_addresses: Vec<u64>,
    pub successors: Vec<u64>,
    pub predecessors: Vec<u64>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Symbol {
    pub name: String,
    pub address: u64,
    #[serde(default)]
    pub address_space: AddressSpace,
    #[serde(default)]
    pub file_offset: Option<u64>,
    pub kind: String,
    pub source: String,
    pub references: Vec<u64>,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum IrType {
    I1,
    I8,
    I16,
    I32,
    I64,
    Ptr,
}

impl IrType {
    pub const fn bit_width(self) -> u8 {
        match self {
            Self::I1 => 1,
            Self::I8 => 8,
            Self::I16 => 16,
            Self::I32 => 32,
            Self::I64 | Self::Ptr => 64,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case", tag = "op", content = "args")]
pub enum IrOp {
    Const {
        value: i64,
    },
    ReadRegister {
        register: String,
    },
    WriteRegister {
        register: String,
        value: u32,
    },
    Add {
        lhs: u32,
        rhs: u32,
    },
    Sub {
        lhs: u32,
        rhs: u32,
    },
    And {
        lhs: u32,
        rhs: u32,
    },
    Or {
        lhs: u32,
        rhs: u32,
    },
    Xor {
        lhs: u32,
        rhs: u32,
    },
    Load {
        address: u32,
        bits: u8,
    },
    Store {
        address: u32,
        value: u32,
        bits: u8,
    },
    Compare {
        lhs: u32,
        rhs: u32,
    },
    CompareCondition {
        condition: String,
        lhs: u32,
        rhs: u32,
    },
    Alu {
        operation: String,
        lhs: u32,
        rhs: u32,
        width: u8,
        carry_in: Option<u32>,
        decimal: bool,
    },
    Shl {
        value: u32,
        amount: u32,
    },
    Shr {
        value: u32,
        amount: u32,
    },
    Sar {
        value: u32,
        amount: u32,
    },
    Mul {
        lhs: u32,
        rhs: u32,
    },
    Div {
        lhs: u32,
        rhs: u32,
    },
    Unary {
        operation: String,
        value: u32,
    },
    ReadFlag {
        flag: String,
    },
    WriteFlag {
        flag: String,
        value: u32,
    },
    SetNzFlags {
        value: u32,
        bits: u8,
    },
    Nop,
    Branch {
        target: u64,
    },
    BranchIf {
        condition: u32,
        target: u64,
        fallthrough: u64,
    },
    BranchIndirect {
        target: u32,
    },
    CallIndirect {
        target: u32,
    },
    Call {
        target: u64,
    },
    Return,
    Unsupported {
        mnemonic: String,
        bytes: Vec<u8>,
    },
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct IrValue {
    pub id: u32,
    pub ty: IrType,
    pub op: IrOp,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct IrFunction {
    pub name: String,
    pub entry: u64,
    pub fallthrough_pc: u64,
    pub values: Vec<IrValue>,
    pub block_ids: Vec<u32>,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ControlFlowSummary {
    pub block_count: usize,
    pub edge_count: usize,
    pub conditional_branch_count: usize,
    pub direct_call_count: usize,
    pub indirect_transfer_count: usize,
    pub return_count: usize,
    pub blocks_without_predecessors: usize,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AnalysisReport {
    pub target: ConsoleTarget,
    pub container: Option<crate::container::ContainerReport>,
    pub source: String,
    pub binary_identification: Option<ugee_binary::BinaryIdentification>,
    pub detected_mapping: Option<SnesMapping>,
    pub program_image: ProgramImage,
    #[serde(default)]
    pub section_analysis: crate::sections::SectionAnalysisReport,
    #[serde(default)]
    pub control_flow: ControlFlowSummary,
    pub memory_map: MemoryMap,
    pub isa: IsaDescriptor,
    pub instructions: Vec<DecodedInstruction>,
    pub basic_blocks: Vec<BasicBlock>,
    pub symbols: Vec<Symbol>,
    pub ir_functions: Vec<IrFunction>,
    pub warnings: Vec<String>,
}
