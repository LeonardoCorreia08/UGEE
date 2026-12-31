//! Bounded, read-only speculative startup. No emulator process starts here.
use std::{fs, io::Read, path::{Path, PathBuf}, time::SystemTime};
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct FileStamp { path: PathBuf, len: u64, modified: SystemTime }
impl FileStamp {
    pub(super) fn capture(path: impl AsRef<Path>) -> Option<Self> {
        let path = path.as_ref();
        let meta = fs::metadata(path).ok()?;
        if !meta.is_file() { return None; }
        Some(Self { path: path.to_owned(), len: meta.len(), modified: meta.modified().ok()? })
    }
    pub(super) fn unchanged(&self) -> bool { Self::capture(&self.path).as_ref() == Some(self) }
}
pub(super) fn stamps(paths: &[&str]) -> Option<Vec<FileStamp>> {
    paths.iter().map(|path| FileStamp::capture(path)).collect()
}
pub(super) fn warm_files(paths: &[(&str, u64)], cancelled: impl Fn() -> bool) -> u64 {
    let mut total = 0;
    let mut buffer = vec![0u8; 256 * 1024];
    for (path, budget) in paths {
        if cancelled() { break; }
        let Ok(mut file) = fs::File::open(path) else { continue; };
        let mut remaining = *budget;
        while remaining > 0 && !cancelled() {
            let limit = remaining.min(buffer.len() as u64) as usize;
            match file.read(&mut buffer[..limit]) {
                Ok(0) | Err(_) => break,
                Ok(n) => { total += n as u64; remaining -= n as u64; }
            }
        }
    }
    total
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    #[test]
    fn validates_changed_or_deleted_files_and_bounds_io() {
        let root = std::env::temp_dir().join(format!("ugee-preload-{}-{}",std::process::id(),SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_nanos()));
        fs::create_dir_all(&root).unwrap();
        let path = root.join("game with spaces.bin");
        fs::write(&path, vec![1; 900_000]).unwrap();
        let stamp = FileStamp::capture(&path).unwrap();
        assert!(stamp.unchanged());
        assert_eq!(warm_files(&[(path.to_str().unwrap(), 300_000)], || false), 300_000);
        let n = AtomicUsize::new(0);
        assert_eq!(warm_files(&[(path.to_str().unwrap(), 900_000)], || n.fetch_add(1,Ordering::Relaxed)>=2), 262_144);
        fs::write(&path,b"changed").unwrap();
        assert!(!stamp.unchanged());
        fs::remove_file(&path).unwrap();
        assert!(FileStamp::capture(&path).is_none());
        fs::remove_dir_all(root).unwrap();
    }
}
