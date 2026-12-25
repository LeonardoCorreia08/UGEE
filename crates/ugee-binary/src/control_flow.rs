#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BasicBlock { pub start: u64, pub end: u64, pub successors: Vec<u64> }

#[derive(Debug, Default, Clone)]
pub struct ControlFlowGraph { pub blocks: Vec<BasicBlock> }
