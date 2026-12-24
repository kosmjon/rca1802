//! Block storage behind the SD card and IDE controllers (requirement 8).
//!
//! The core never touches the file system: a host supplies a [`BlockStore`]. A
//! store is a fixed number of 512-byte blocks. [`MemStore`] keeps the image in memory
//! and remembers which blocks changed, which is what the WASM build persists.

use std::fmt;

pub const BLOCK_SIZE: usize = 512;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoreError {
    /// The block number is past the end.
    OutOfRange,
    /// A write to a read-only store.
    ReadOnly,
    /// The host's storage failed.
    Io(String),
    /// An image of zero bytes, or not a whole number of 512-byte blocks.
    BadSize(usize),
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StoreError::OutOfRange => write!(f, "block number past the end of the image"),
            StoreError::ReadOnly => write!(f, "the image is read-only"),
            StoreError::Io(e) => write!(f, "storage error: {e}"),
            StoreError::BadSize(n) => write!(
                f,
                "image size {n} bytes is not a positive multiple of {BLOCK_SIZE}"
            ),
        }
    }
}

impl std::error::Error for StoreError {}

/// A disk image: `blocks()` blocks of 512 bytes.
pub trait BlockStore {
    fn blocks(&self) -> u64;
    fn read(&mut self, lba: u64, buf: &mut [u8; BLOCK_SIZE]) -> Result<(), StoreError>;
    fn write(&mut self, lba: u64, buf: &[u8; BLOCK_SIZE]) -> Result<(), StoreError>;
    /// Push buffered writes to the host's storage.
    fn flush(&mut self) -> Result<(), StoreError>;
    fn read_only(&self) -> bool;
}

/// An image held in memory, with the set of blocks written since `take_dirty`.
pub struct MemStore {
    bytes: Vec<u8>,
    read_only: bool,
    dirty: Vec<u64>,
    dirty_flags: Vec<bool>,
}

impl MemStore {
    /// Wrap an image. Rejects zero length and sizes that are not a multiple of 512.
    pub fn new(bytes: Vec<u8>) -> Result<MemStore, StoreError> {
        if bytes.is_empty() || !bytes.len().is_multiple_of(BLOCK_SIZE) {
            return Err(StoreError::BadSize(bytes.len()));
        }
        let blocks = bytes.len() / BLOCK_SIZE;
        Ok(MemStore {
            bytes,
            read_only: false,
            dirty: Vec::new(),
            dirty_flags: vec![false; blocks],
        })
    }

    /// A zero-filled image of `blocks` blocks.
    pub fn blank(blocks: usize) -> Result<MemStore, StoreError> {
        MemStore::new(vec![0; blocks * BLOCK_SIZE])
    }

    pub fn set_read_only(&mut self, on: bool) {
        self.read_only = on;
    }

    /// The whole image.
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.bytes
    }

    /// Blocks written since the last call to `take_dirty`.
    pub fn dirty_count(&self) -> usize {
        self.dirty.len()
    }

    /// Block numbers written since the last call, in the order first written.
    pub fn take_dirty(&mut self) -> Vec<u64> {
        for &b in &self.dirty {
            self.dirty_flags[b as usize] = false;
        }
        std::mem::take(&mut self.dirty)
    }

    fn range(&self, lba: u64) -> Result<std::ops::Range<usize>, StoreError> {
        if lba >= self.blocks() {
            return Err(StoreError::OutOfRange);
        }
        let start = lba as usize * BLOCK_SIZE;
        Ok(start..start + BLOCK_SIZE)
    }
}

impl BlockStore for MemStore {
    fn blocks(&self) -> u64 {
        (self.bytes.len() / BLOCK_SIZE) as u64
    }

    fn read(&mut self, lba: u64, buf: &mut [u8; BLOCK_SIZE]) -> Result<(), StoreError> {
        let r = self.range(lba)?;
        buf.copy_from_slice(&self.bytes[r]);
        Ok(())
    }

    fn write(&mut self, lba: u64, buf: &[u8; BLOCK_SIZE]) -> Result<(), StoreError> {
        if self.read_only {
            return Err(StoreError::ReadOnly);
        }
        let r = self.range(lba)?;
        self.bytes[r].copy_from_slice(buf);
        if !self.dirty_flags[lba as usize] {
            self.dirty_flags[lba as usize] = true;
            self.dirty.push(lba);
        }
        Ok(())
    }

    fn flush(&mut self) -> Result<(), StoreError> {
        Ok(())
    }

    fn read_only(&self) -> bool {
        self.read_only
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_bad_sizes() {
        assert_eq!(MemStore::new(vec![]).err(), Some(StoreError::BadSize(0)));
        assert_eq!(
            MemStore::new(vec![0; 513]).err(),
            Some(StoreError::BadSize(513))
        );
        assert!(MemStore::new(vec![0; 512]).is_ok());
        assert!(MemStore::blank(0).is_err());
    }

    #[test]
    fn read_write_and_range() {
        let mut s = MemStore::blank(4).unwrap();
        assert_eq!(s.blocks(), 4);
        let mut b = [0u8; BLOCK_SIZE];
        b[0] = 0xAB;
        b[511] = 0xCD;
        s.write(3, &b).unwrap();
        let mut r = [0u8; BLOCK_SIZE];
        s.read(3, &mut r).unwrap();
        assert_eq!(r, b);
        assert_eq!(s.bytes()[3 * 512], 0xAB);
        assert_eq!(s.write(4, &b), Err(StoreError::OutOfRange));
        assert_eq!(s.read(4, &mut r), Err(StoreError::OutOfRange));
    }

    #[test]
    fn read_only_refuses_writes() {
        let mut s = MemStore::blank(1).unwrap();
        s.set_read_only(true);
        assert!(s.read_only());
        assert_eq!(s.write(0, &[0; BLOCK_SIZE]), Err(StoreError::ReadOnly));
        assert!(s.take_dirty().is_empty());
    }

    #[test]
    fn dirty_blocks_are_reported_once_until_written_again() {
        let mut s = MemStore::blank(8).unwrap();
        let b = [1u8; BLOCK_SIZE];
        s.write(5, &b).unwrap();
        s.write(2, &b).unwrap();
        s.write(5, &b).unwrap();
        assert_eq!(s.take_dirty(), [5, 2]);
        assert!(s.take_dirty().is_empty());
        s.write(5, &b).unwrap();
        assert_eq!(s.take_dirty(), [5]);
    }
}
