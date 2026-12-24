//! A disk image in a host file: a `BlockStore` that writes through to the file (the
//! same as `elf2-cli`'s, so a debug session and a normal run behave alike).

use elf2::{BlockStore, StoreError, BLOCK_SIZE};
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;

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
