#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemoryRegion { pub name: String, pub start: u64, pub size: u64, pub executable: bool }

impl MemoryRegion {
    pub fn end_exclusive(&self) -> Option<u64> { self.start.checked_add(self.size) }
    pub fn contains(&self, address: u64) -> bool {
        self.end_exclusive().is_some_and(|end| address >= self.start && address < end)
    }
}
