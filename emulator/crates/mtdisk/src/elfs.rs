//! The Elf/OS 4 file system, as Mini/DOS 4.3 writes it (MT1802 kernel spec, design
//! section 3; every fact here was checked on disks made by real Mini/DOS, task 1.2).
//! Read-only for now: the system data, the lump allocation table (LAT), directories and
//! files, and a consistency check.
//!
//! The layout:
//! - 512-byte sectors; space in lumps of 8 sectors (4K): lump n is sectors 8n to 8n+7.
//! - Sector 0: the boot loader (bytes 000-0FF; zero after a fast format) and the system
//!   data: the size in sectors (100, 4 bytes), a type byte (104, 01), the master
//!   directory's first sector (105, 2 bytes), the lump size in sectors (10A, 08), the size
//!   in lumps (10B, 2 bytes), and the master directory's entry (12C, 32 bytes).
//! - The LAT from sector 17: a 16-bit entry per lump, 256 per sector: 0000 free, FFFF
//!   reserved (the lumps holding sector 0, the kernel area 1-16 and the LAT), FEFE the
//!   end of a chain, else the next lump.
//! - A directory is a file of 32-byte entries; an entry whose lump is 0 is free. A file
//!   is `(lumps - 1) * 4096 + eof` bytes long. All numbers are big-endian.

use std::fmt;

pub const SECTOR: usize = 512;
pub const LUMP_SECTORS: usize = 8;
pub const LUMP: usize = SECTOR * LUMP_SECTORS;
/// The first sector of the LAT.
pub const LAT_SECTOR: usize = 17;
pub const LAT_FREE: u16 = 0x0000;
pub const LAT_RESERVED: u16 = 0xFFFF;
pub const LAT_END: u16 = 0xFEFE;
/// Where sector 0 holds the system data and the master directory's entry.
pub const SYS_SECTORS: usize = 0x100;
pub const SYS_TYPE: usize = 0x104;
pub const SYS_ROOT_SECTOR: usize = 0x105;
pub const SYS_LUMP_SECTORS: usize = 0x10A;
pub const SYS_LUMPS: usize = 0x10B;
pub const SYS_ROOT_ENTRY: usize = 0x12C;
pub const ENTRY: usize = 32;

/// Directory entry flags.
pub const FF_DIR: u8 = 0x01;
pub const FF_EXEC: u8 = 0x02;
pub const FF_WRITE: u8 = 0x04;
pub const FF_HIDE: u8 = 0x08;
pub const FF_ARCHIVE: u8 = 0x10;

/// What a read can get wrong.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FsError {
    /// The image is not whole sectors, or ends before what it describes.
    Short(String),
    /// A chain leaves the disk, loops, or meets a free or reserved lump.
    BadChain(String),
    NotFound(String),
    NotDir(String),
    /// Writing: a file operation on a directory.
    NotFile(String),
    /// Writing: a name that is empty, too long, or has a `/`.
    BadName(String),
    /// Writing: no free lump.
    NoSpace,
    /// Writing: a size the format cannot hold.
    BadSize(String),
}

impl fmt::Display for FsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FsError::Short(s) => write!(f, "short image: {s}"),
            FsError::BadChain(s) => write!(f, "bad lump chain: {s}"),
            FsError::NotFound(s) => write!(f, "not found: {s}"),
            FsError::NotDir(s) => write!(f, "not a directory: {s}"),
            FsError::NotFile(s) => write!(f, "a directory, not a file: {s}"),
            FsError::BadName(s) => write!(f, "bad name: {s:?}"),
            FsError::NoSpace => write!(f, "the disk is full"),
            FsError::BadSize(s) => write!(f, "bad size: {s}"),
        }
    }
}

/// A packed date: 7 bits of year from 2000 (Mini/DOS 4.3.6 with Mini/BIOS 2.4.0 writes
/// 24 for 2024), 4 of month, 5 of day.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Date {
    pub year: u16,
    pub month: u8,
    pub day: u8,
}

/// A packed time: 5 bits of hour, 6 of minute, 5 of seconds halved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Time {
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

/// A 32-byte directory entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// The first lump (0: the entry is free).
    pub lump: u32,
    /// Bytes used in the last lump.
    pub eof: u16,
    pub flags: u8,
    pub date: u16,
    pub time: u16,
    pub aux: u8,
    /// Up to the first zero. Mini/DOS leaves old bytes after it; they mean nothing.
    pub name: String,
}

impl Entry {
    pub fn parse(b: &[u8]) -> Entry {
        let end = b[12..32].iter().position(|&c| c == 0).unwrap_or(20);
        Entry {
            lump: u32::from_be_bytes([b[0], b[1], b[2], b[3]]),
            eof: u16::from_be_bytes([b[4], b[5]]),
            flags: b[6],
            date: u16::from_be_bytes([b[7], b[8]]),
            time: u16::from_be_bytes([b[9], b[10]]),
            aux: b[11],
            name: String::from_utf8_lossy(&b[12..12 + end]).into_owned(),
        }
    }

    pub fn is_dir(&self) -> bool {
        self.flags & FF_DIR != 0
    }

    pub fn date(&self) -> Date {
        Date {
            year: 2000 + (self.date >> 9),
            month: ((self.date >> 5) & 0x0F) as u8,
            day: (self.date & 0x1F) as u8,
        }
    }

    pub fn time(&self) -> Time {
        Time {
            hour: (self.time >> 11) as u8,
            minute: ((self.time >> 5) & 0x3F) as u8,
            second: ((self.time & 0x1F) * 2) as u8,
        }
    }
}

/// A disk image, read-only.
pub struct Disk<'a> {
    bytes: &'a [u8],
}

impl<'a> Disk<'a> {
    pub fn new(bytes: &'a [u8]) -> Result<Disk<'a>, FsError> {
        if bytes.len() < (LAT_SECTOR + 1) * SECTOR || !bytes.len().is_multiple_of(SECTOR) {
            return Err(FsError::Short(format!("{} bytes", bytes.len())));
        }
        let d = Disk { bytes };
        let lat_end = (LAT_SECTOR + d.lumps().div_ceil(256)) * SECTOR;
        if d.bytes.len() < lat_end {
            return Err(FsError::Short(format!("the LAT ends at {lat_end:#X}")));
        }
        Ok(d)
    }

    fn u16_at(&self, at: usize) -> u16 {
        u16::from_be_bytes([self.bytes[at], self.bytes[at + 1]])
    }

    /// The size in sectors, from the system data.
    pub fn sectors(&self) -> u32 {
        let b = &self.bytes[SYS_SECTORS..SYS_SECTORS + 4];
        u32::from_be_bytes([b[0], b[1], b[2], b[3]])
    }

    pub fn fs_type(&self) -> u8 {
        self.bytes[SYS_TYPE]
    }

    pub fn root_sector(&self) -> u16 {
        self.u16_at(SYS_ROOT_SECTOR)
    }

    pub fn lump_sectors(&self) -> u8 {
        self.bytes[SYS_LUMP_SECTORS]
    }

    /// The size in lumps, from the system data.
    pub fn lumps(&self) -> usize {
        usize::from(self.u16_at(SYS_LUMPS))
    }

    pub fn root(&self) -> Entry {
        Entry::parse(&self.bytes[SYS_ROOT_ENTRY..SYS_ROOT_ENTRY + ENTRY])
    }

    /// The LAT entry of a lump.
    pub fn lat(&self, lump: usize) -> u16 {
        self.u16_at(LAT_SECTOR * SECTOR + lump * 2)
    }

    /// The lumps of the chain that starts at `lump`.
    pub fn chain(&self, lump: u32) -> Result<Vec<u32>, FsError> {
        let mut out = Vec::new();
        let mut l = lump;
        loop {
            let li = l as usize;
            if li == 0 || li >= self.lumps() || out.len() > self.lumps() {
                return Err(FsError::BadChain(format!("lump {l:#X} from {lump:#X}")));
            }
            out.push(l);
            match self.lat(li) {
                LAT_END => return Ok(out),
                LAT_FREE | LAT_RESERVED => {
                    return Err(FsError::BadChain(format!(
                        "lump {l:#X} is free or reserved (chain from {lump:#X})"
                    )))
                }
                next => l = u32::from(next),
            }
        }
    }

    /// A file's bytes.
    pub fn read(&self, e: &Entry) -> Result<Vec<u8>, FsError> {
        let lumps = self.chain(e.lump)?;
        let len = (lumps.len() - 1) * LUMP + usize::from(e.eof);
        let mut out = Vec::with_capacity(len);
        for l in lumps {
            let at = l as usize * LUMP;
            let Some(data) = self.bytes.get(at..at + LUMP) else {
                return Err(FsError::Short(format!("lump {l:#X}")));
            };
            out.extend_from_slice(data);
        }
        out.truncate(len);
        Ok(out)
    }

    /// The entries of a directory in use.
    pub fn list(&self, dir: &Entry) -> Result<Vec<Entry>, FsError> {
        if !dir.is_dir() {
            return Err(FsError::NotDir(dir.name.clone()));
        }
        Ok(self
            .read(dir)?
            .as_chunks::<ENTRY>()
            .0
            .iter()
            .map(|e| Entry::parse(e))
            .filter(|e| e.lump != 0)
            .collect())
    }

    /// The entry at `path` (`/a/b/type`; `/` is the root).
    pub fn lookup(&self, path: &str) -> Result<Entry, FsError> {
        let mut e = self.root();
        for part in path.split('/').filter(|p| !p.is_empty()) {
            e = self
                .list(&e)?
                .into_iter()
                .find(|x| x.name == part)
                .ok_or_else(|| FsError::NotFound(path.to_string()))?;
        }
        Ok(e)
    }

    /// Check the LAT against the directories: every lump of every file and directory
    /// is used once, nothing else is used, and the lumps before the first data lump are
    /// reserved. Returns the problems found (none: the disk is consistent).
    pub fn check(&self) -> Vec<String> {
        let mut problems = Vec::new();
        let mut owner: Vec<Option<String>> = vec![None; self.lumps()];
        let mut todo = vec![("/".to_string(), self.root())];
        while let Some((path, e)) = todo.pop() {
            match self.chain(e.lump) {
                Err(err) => problems.push(format!("{path}: {err}")),
                Ok(lumps) => {
                    for l in lumps {
                        let slot = &mut owner[l as usize];
                        match slot {
                            Some(other) => {
                                problems.push(format!("lump {l:#X}: in {other} and {path}"))
                            }
                            None => *slot = Some(path.clone()),
                        }
                    }
                }
            }
            if e.is_dir() {
                match self.list(&e) {
                    Err(err) => problems.push(format!("{path}: {err}")),
                    Ok(list) => {
                        for c in list {
                            let p =
                                format!("{}{}{}", path, c.name, if c.is_dir() { "/" } else { "" });
                            todo.push((p, c));
                        }
                    }
                }
            }
        }
        let first = self.root().lump as usize;
        for (l, who) in owner.iter().enumerate() {
            let v = self.lat(l);
            match (l < first, who, v) {
                (true, _, LAT_RESERVED) => {}
                (true, _, _) => problems.push(format!("lump {l:#X}: {v:04X}, not reserved")),
                (false, None, LAT_FREE) | (false, Some(_), _) => {}
                (false, None, _) => problems.push(format!("lump {l:#X}: {v:04X} but in no file")),
            }
        }
        problems
    }

    /// Lumps the LAT shows free.
    pub fn free_lumps(&self) -> usize {
        (0..self.lumps())
            .filter(|&l| self.lat(l) == LAT_FREE)
            .count()
    }

    /// A directory listing, one entry a line: the name (a directory with `/`), the
    /// size in bytes, the flags (`d` directory, `x` executable, `w` write-protected, `h`
    /// hidden, `a` archive) and the date and time.
    pub fn listing(&self, path: &str) -> Result<String, FsError> {
        let mut out = String::new();
        let mut entries = self.list(&self.lookup(path)?)?;
        entries.sort_by(|a, b| a.name.cmp(&b.name));
        for e in entries {
            let size = self
                .chain(e.lump)
                .map_or(0, |c| (c.len() - 1) * LUMP + usize::from(e.eof));
            let flags: String = [
                (FF_DIR, 'd'),
                (FF_EXEC, 'x'),
                (FF_WRITE, 'w'),
                (FF_HIDE, 'h'),
                (FF_ARCHIVE, 'a'),
            ]
            .iter()
            .map(|&(f, c)| if e.flags & f != 0 { c } else { '-' })
            .collect();
            let (d, t) = (e.date(), e.time());
            let name = if e.is_dir() {
                format!("{}/", e.name)
            } else {
                e.name.clone()
            };
            out.push_str(&format!(
                "{name:<21} {size:>8}  {flags}  {:04}-{:02}-{:02} {:02}:{:02}:{:02}\n",
                d.year, d.month, d.day, t.hour, t.minute, t.second
            ));
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 32-lump disk built by hand: the root (lump 3) holds `hi` (lump 4, "hello") and
    /// the directory `d` (lump 5), which holds `x` (lumps 6 and 7, 4096 + 10 bytes).
    fn image() -> Vec<u8> {
        let mut b = vec![0u8; 32 * LUMP];
        b[SYS_SECTORS..SYS_SECTORS + 4].copy_from_slice(&(32u32 * 8).to_be_bytes());
        b[SYS_TYPE] = 1;
        b[SYS_ROOT_SECTOR..SYS_ROOT_SECTOR + 2].copy_from_slice(&24u16.to_be_bytes());
        b[SYS_LUMP_SECTORS] = 8;
        b[SYS_LUMPS..SYS_LUMPS + 2].copy_from_slice(&32u16.to_be_bytes());
        let entry = |lump: u32, eof: u16, flags: u8, name: &str| {
            let mut e = [0u8; 32];
            e[0..4].copy_from_slice(&lump.to_be_bytes());
            e[4..6].copy_from_slice(&eof.to_be_bytes());
            e[6] = flags;
            e[7..9].copy_from_slice(&0x30B1u16.to_be_bytes()); // 2024-05-17
            e[9..11].copy_from_slice(&0x6DB9u16.to_be_bytes()); // 13:45:50
            e[12..12 + name.len()].copy_from_slice(name.as_bytes());
            e
        };
        b[SYS_ROOT_ENTRY..SYS_ROOT_ENTRY + 32].copy_from_slice(&entry(3, 64, 0x11, ""));
        let lat = LAT_SECTOR * SECTOR;
        for (l, v) in [
            (0, LAT_RESERVED),
            (1, LAT_RESERVED),
            (2, LAT_RESERVED),
            (3, LAT_END),
            (4, LAT_END),
            (5, LAT_END),
            (6, 7),
            (7, LAT_END),
        ] {
            b[lat + 2 * l..lat + 2 * l + 2].copy_from_slice(&v.to_be_bytes());
        }
        b[3 * LUMP..3 * LUMP + 32].copy_from_slice(&entry(4, 5, 0x10, "hi"));
        b[3 * LUMP + 32..3 * LUMP + 64].copy_from_slice(&entry(5, 32, 0x11, "d"));
        b[4 * LUMP..4 * LUMP + 5].copy_from_slice(b"hello");
        b[5 * LUMP..5 * LUMP + 32].copy_from_slice(&entry(6, 10, 0x12, "x"));
        for i in 0..LUMP + 10 {
            b[6 * LUMP + i] = i as u8;
        }
        b
    }

    #[test]
    fn a_hand_made_disk_reads_back() {
        let b = image();
        let d = Disk::new(&b).unwrap();
        assert_eq!((d.sectors(), d.lumps(), d.root_sector()), (256, 32, 24));
        assert_eq!(d.read(&d.lookup("/hi").unwrap()).unwrap(), b"hello");
        let x = d.read(&d.lookup("/d/x").unwrap()).unwrap();
        assert_eq!(x.len(), LUMP + 10);
        assert!(x.iter().enumerate().all(|(i, &v)| v == i as u8));
        assert_eq!(d.check(), Vec::<String>::new());
        assert_eq!(d.free_lumps(), 32 - 8);
        assert_eq!(
            d.listing("/").unwrap(),
            "d/                          32  d---a  2024-05-17 13:45:50\n\
             hi                           5  ----a  2024-05-17 13:45:50\n"
        );
        assert!(d
            .listing("/d")
            .unwrap()
            .starts_with("x                         4106  -x--a"));
    }

    #[test]
    fn missing_paths_and_files_as_directories_are_errors() {
        let b = image();
        let d = Disk::new(&b).unwrap();
        assert_eq!(d.lookup("/nope"), Err(FsError::NotFound("/nope".into())));
        assert_eq!(d.lookup("/hi/x"), Err(FsError::NotDir("hi".into())));
        assert!(matches!(Disk::new(&b[..100]), Err(FsError::Short(_))));
    }

    #[test]
    fn check_finds_a_lost_lump_a_shared_lump_a_loop_and_a_freed_reserved_lump() {
        let lat = LAT_SECTOR * SECTOR;
        let set = |b: &mut Vec<u8>, l: usize, v: u16| {
            b[lat + 2 * l..lat + 2 * l + 2].copy_from_slice(&v.to_be_bytes())
        };
        // A lump marked used that no file holds.
        let mut b = image();
        set(&mut b, 9, LAT_END);
        assert_eq!(
            Disk::new(&b).unwrap().check(),
            ["lump 0x9: FEFE but in no file"]
        );
        // Two files on one lump: hi's entry points at d's lump.
        let mut b = image();
        b[3 * LUMP + 3] = 5;
        let p = Disk::new(&b).unwrap().check();
        assert!(p.iter().any(|m| m.contains("lump 0x5: in")), "{p:?}");
        // A chain that loops: 7 -> 6.
        let mut b = image();
        set(&mut b, 7, 6);
        let p = Disk::new(&b).unwrap().check();
        assert!(p.iter().any(|m| m.contains("bad lump chain")), "{p:?}");
        // A reserved lump freed.
        let mut b = image();
        set(&mut b, 0, LAT_FREE);
        assert_eq!(
            Disk::new(&b).unwrap().check(),
            ["lump 0x0: 0000, not reserved"]
        );
    }
}
