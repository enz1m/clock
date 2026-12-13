//! A single small JSON file, written only on durable edits or close.
use crate::model::Saved;
use enzui_core::atomic_state::{StateLock, open_state_file_nofollow, save_atomic_raw};
use std::{
    fs,
    io::{self, Read},
    path::PathBuf,
};
pub struct Store {
    path: PathBuf,
    _lock: StateLock,
}
impl Store {
    pub fn open(path: PathBuf) -> io::Result<(Self, Option<Saved>)> {
        use std::os::unix::fs::DirBuilderExt;
        if let Some(dir) = path.parent() {
            fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(dir)?;
            if !fs::symlink_metadata(dir)?.is_dir() {
                return Err(io::Error::other("Expected Clock state directory"));
            }
        }
        if fs::symlink_metadata(&path).is_ok_and(|m| !m.is_file()) {
            return Err(io::Error::other("Expected ordinary Clock state file"));
        }
        let lock =
            StateLock::try_acquire(&path)?.ok_or_else(|| io::Error::other("Clock state in use"))?;
        let saved = match open_state_file_nofollow(&path) {
            Ok(file) => {
                if !file.metadata()?.is_file() {
                    return Err(io::Error::other("Expected a regular state file"));
                }
                let mut bytes = vec![];
                file.take(65537).read_to_end(&mut bytes)?;
                if bytes.len() > 65536 {
                    return Err(io::Error::other("Oversize state"));
                }
                let s: Saved = serde_json::from_slice(&bytes)?;
                if !s.check() {
                    return Err(io::Error::other("Invalid state"));
                }
                Some(s)
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => return Err(e),
        };
        Ok((Self { path, _lock: lock }, saved))
    }
    pub fn write(&self, s: &Saved) -> io::Result<()> {
        if !s.check() {
            return Err(io::Error::other("Invalid state"));
        }
        save_atomic_raw(&self.path, &serde_json::to_vec(s)?)
    }
}
