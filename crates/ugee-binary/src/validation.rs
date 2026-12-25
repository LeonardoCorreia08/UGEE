#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidationReport { pub passed: bool, pub checks: Vec<String>, pub errors: Vec<String> }
