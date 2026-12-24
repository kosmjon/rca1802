//! A disk image in a host file: a [`BlockStore`] that writes through to the file.

use elf2::{BlockStore, StoreError, BLOCK_SIZE};
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;

#[derive(Debug)]
pub struct FileStore {
    file: File,
    blocks: u64,
    read_only: bool,
}

fn io(e: std::io::Error) -> StoreError {
    StoreError::Io(e.to_string())
}

impl FileStore {
    /// Open an existing image. The size must be a positive multiple of 512.
    pub fn open(path: &Path, read_only: bool) -> Result<FileStore, String> {
        let file = OpenOptions::new()
            .read(true)
            .write(!read_only)
            .open(path)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        let len = file
            .metadata()
            .map_err(|e| format!("{}: {e}", path.display()))?
            .len();
        if len == 0 || !len.is_multiple_of(BLOCK_SIZE as u64) {
            return Err(format!(
                "{}: {len} bytes is not a positive multiple of {BLOCK_SIZE}",
                path.display()
            ));
        }
        Ok(FileStore {
            file,
            blocks: len / BLOCK_SIZE as u64,
            read_only,
        })
    }

    /// Create a new image of `size` bytes (sparse where the file system allows it).
    /// Refuses to overwrite an existing file.
    pub fn create(path: &Path, size: u64) -> Result<(), String> {
        if size == 0 || !size.is_multiple_of(BLOCK_SIZE as u64) {
            return Err(format!(
                "disk size {size} is not a positive multiple of {BLOCK_SIZE}"
            ));
        }
        let file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        file.set_len(size)
            .map_err(|e| format!("{}: {e}", path.display()))
    }
}

impl BlockStore for FileStore {
    fn blocks(&self) -> u64 {
        self.blocks
    }

    fn read(&mut self, lba: u64, buf: &mut [u8; BLOCK_SIZE]) -> Result<(), StoreError> {
        if lba >= self.blocks {
            return Err(StoreError::OutOfRange);
        }
        self.file
            .seek(SeekFrom::Start(lba * BLOCK_SIZE as u64))
            .map_err(io)?;
        self.file.read_exact(buf).map_err(io)
    }

    fn write(&mut self, lba: u64, buf: &[u8; BLOCK_SIZE]) -> Result<(), StoreError> {
        if self.read_only {
            return Err(StoreError::ReadOnly);
        }
        if lba >= self.blocks {
            return Err(StoreError::OutOfRange);
        }
        self.file
            .seek(SeekFrom::Start(lba * BLOCK_SIZE as u64))
            .map_err(io)?;
        self.file.write_all(buf).map_err(io)
    }

    fn flush(&mut self) -> Result<(), StoreError> {
        if self.read_only {
            return Ok(());
        }
        self.file.sync_all().map_err(io)
    }

    fn read_only(&self) -> bool {
        self.read_only
    }
}

impl Drop for FileStore {
    fn drop(&mut self) {
        let _ = self.flush();
    }
}

/// A size such as `64M`, `512K`, `1G` or a plain number of bytes.
pub fn parse_size(s: &str) -> Result<u64, String> {
    let t = s.trim();
    let (digits, mult) = match t.chars().last() {
        Some('k' | 'K') => (&t[..t.len() - 1], 1024u64),
        Some('m' | 'M') => (&t[..t.len() - 1], 1024 * 1024),
        Some('g' | 'G') => (&t[..t.len() - 1], 1024 * 1024 * 1024),
        _ => (t, 1),
    };
    let n: u64 = digits
        .parse()
        .map_err(|_| format!("'{s}' is not a size (examples: 64M, 512K, 1048576)"))?;
    n.checked_mul(mult)
        .ok_or_else(|| format!("'{s}' is too large"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> std::path::PathBuf {
        let p = std::env::temp_dir().join(format!("elf2cli-{}-{name}", std::process::id()));
        let _ = std::fs::remove_file(&p);
        p
    }

    #[test]
    fn sizes() {
        assert_eq!(parse_size("1048576").unwrap(), 1 << 20);
        assert_eq!(parse_size("512K").unwrap(), 512 * 1024);
        assert_eq!(parse_size("64m").unwrap(), 64 << 20);
        assert_eq!(parse_size("1G").unwrap(), 1 << 30);
        assert!(parse_size("").is_err());
        assert!(parse_size("12X").is_err());
        assert!(parse_size("99999999999999G").is_err());
    }

    #[test]
    fn create_open_write_read() {
        let p = temp("rw.img");
        FileStore::create(&p, 4 * 512).unwrap();
        assert!(FileStore::create(&p, 512).is_err(), "never overwrites");
        let mut s = FileStore::open(&p, false).unwrap();
        assert_eq!(s.blocks(), 4);
        let mut b = [0u8; BLOCK_SIZE];
        b[7] = 0x42;
        s.write(2, &b).unwrap();
        s.flush().unwrap();
        let mut r = [0u8; BLOCK_SIZE];
        s.read(2, &mut r).unwrap();
        assert_eq!(r, b);
        assert_eq!(s.write(4, &b), Err(StoreError::OutOfRange));
        drop(s);
        // Written through to the file.
        let bytes = std::fs::read(&p).unwrap();
        assert_eq!(bytes.len(), 2048);
        assert_eq!(bytes[2 * 512 + 7], 0x42);
        std::fs::remove_file(&p).unwrap();
    }

    #[test]
    fn read_only_refuses_writes_and_leaves_the_file_alone() {
        let p = temp("ro.img");
        std::fs::write(&p, vec![1u8; 1024]).unwrap();
        let mut s = FileStore::open(&p, true).unwrap();
        assert!(s.read_only());
        assert_eq!(s.write(0, &[0; BLOCK_SIZE]), Err(StoreError::ReadOnly));
        let mut r = [0u8; BLOCK_SIZE];
        s.read(1, &mut r).unwrap();
        assert_eq!(r[0], 1);
        drop(s);
        assert_eq!(std::fs::read(&p).unwrap(), vec![1u8; 1024]);
        std::fs::remove_file(&p).unwrap();
    }

    #[test]
    fn bad_sizes_and_missing_files() {
        let p = temp("bad.img");
        assert!(FileStore::open(&p, false).is_err(), "missing");
        std::fs::write(&p, vec![0u8; 700]).unwrap();
        assert!(FileStore::open(&p, false)
            .unwrap_err()
            .contains("multiple of 512"));
        std::fs::write(&p, []).unwrap();
        assert!(FileStore::open(&p, false).is_err(), "empty");
        std::fs::remove_file(&p).unwrap();
        assert!(FileStore::create(&temp("zero.img"), 0).is_err());
        assert!(FileStore::create(&temp("odd.img"), 1000).is_err());
    }
}
