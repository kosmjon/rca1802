//! Writing Elf/OS 4 file systems (MT1802 kernel spec, tasks 2.3 and 4.3): format an
//! image, make directories, put files, and install the MT1802 boot loader. Follows the
//! format `elfs` reads (design section 3), as Mini/DOS 4.3 writes it, except that a
//! name's unused bytes are cleared.

use crate::elfs::{
    Disk, Entry, FsError, ENTRY, FF_ARCHIVE, FF_DIR, LAT_END, LAT_FREE, LAT_RESERVED, LAT_SECTOR,
    LUMP, LUMP_SECTORS, SECTOR, SYS_LUMPS, SYS_LUMP_SECTORS, SYS_ROOT_ENTRY, SYS_ROOT_SECTOR,
    SYS_SECTORS, SYS_TYPE,
};

/// Where the boot loader's parameters go in sector 0 (written by `install_boot`, read
/// by `mtfsboot.m18`): the system file's first lump, its load address and its entry,
/// 2 bytes each. The loader itself has the bytes before them.
pub const BOOT_PARAMS: usize = 0xF8;
/// The longest name (the entry holds 20 bytes with the terminating zero).
pub const NAME_MAX: usize = 19;

/// A packed date and time for new entries (`Entry::date`, `Entry::time`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stamp {
    pub date: u16,
    pub time: u16,
}

impl Stamp {
    /// Year from 2000 to 2127, as Mini/DOS stores it.
    pub fn new(year: u16, month: u8, day: u8, hour: u8, minute: u8, second: u8) -> Stamp {
        Stamp {
            date: (year.saturating_sub(2000) & 0x7F) << 9
                | u16::from(month & 0x0F) << 5
                | u16::from(day & 0x1F),
            time: u16::from(hour & 0x1F) << 11
                | u16::from(minute & 0x3F) << 5
                | u16::from((second / 2) & 0x1F),
        }
    }

    /// Now, in UTC.
    pub fn now() -> Stamp {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let days = (secs / 86_400) as i64;
        let rem = secs % 86_400;
        // Civil from days (Howard Hinnant's algorithm).
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = (doy - (153 * mp + 2) / 5 + 1) as u8;
        let month = if mp < 10 { mp + 3 } else { mp - 9 } as u8;
        let year = (yoe + era * 400 + i64::from(month <= 2)) as u16;
        Stamp::new(
            year,
            month,
            day,
            (rem / 3600) as u8,
            (rem / 60 % 60) as u8,
            (rem % 60) as u8,
        )
    }
}

/// Where a directory entry is: the master directory's in sector 0, or any other at a
/// byte offset in the image.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Loc {
    Root,
    At(usize),
}

/// A file system image being written.
pub struct Image {
    pub bytes: Vec<u8>,
    /// The date and time new and changed entries get.
    pub stamp: Stamp,
}

fn put16(b: &mut [u8], at: usize, v: u16) {
    b[at..at + 2].copy_from_slice(&v.to_be_bytes());
}

fn entry_bytes(e: &Entry) -> [u8; ENTRY] {
    let mut b = [0u8; ENTRY];
    b[0..4].copy_from_slice(&e.lump.to_be_bytes());
    b[4..6].copy_from_slice(&e.eof.to_be_bytes());
    b[6] = e.flags;
    b[7..9].copy_from_slice(&e.date.to_be_bytes());
    b[9..11].copy_from_slice(&e.time.to_be_bytes());
    b[11] = e.aux;
    let n = e.name.as_bytes();
    b[12..12 + n.len()].copy_from_slice(n);
    b
}

fn check_name(name: &str) -> Result<(), FsError> {
    if name.is_empty() || name.len() > NAME_MAX || name.contains('/') || name.contains('\0') {
        return Err(FsError::BadName(name.to_string()));
    }
    Ok(())
}

/// The directory part and the last name of a path.
fn split(path: &str) -> (String, &str) {
    let path = path.trim_end_matches('/');
    match path.rfind('/') {
        Some(i) => (path[..i].to_string(), &path[i + 1..]),
        None => (String::new(), path),
    }
}

impl Image {
    /// A new, empty file system of `sectors` 512-byte sectors (a multiple of 8). The
    /// reserved lumps cover sector 0, the kernel area (1-16) and the LAT; the master
    /// directory is the lump after them.
    pub fn format(sectors: usize, stamp: Stamp) -> Result<Image, FsError> {
        if !sectors.is_multiple_of(LUMP_SECTORS) || sectors / LUMP_SECTORS > 0xFEFD {
            return Err(FsError::BadSize(format!("{sectors} sectors")));
        }
        let lumps = sectors / LUMP_SECTORS;
        let lat_sectors = lumps.div_ceil(256);
        let reserved = (LAT_SECTOR + lat_sectors).div_ceil(LUMP_SECTORS);
        if lumps <= reserved + 1 {
            return Err(FsError::BadSize(format!("{sectors} sectors: too small")));
        }
        let mut b = vec![0u8; sectors * SECTOR];
        b[SYS_SECTORS..SYS_SECTORS + 4].copy_from_slice(&(sectors as u32).to_be_bytes());
        b[SYS_TYPE] = 1;
        put16(&mut b, SYS_ROOT_SECTOR, (reserved * LUMP_SECTORS) as u16);
        b[SYS_LUMP_SECTORS] = LUMP_SECTORS as u8;
        put16(&mut b, SYS_LUMPS, lumps as u16);
        let mut img = Image { bytes: b, stamp };
        for l in 0..reserved {
            img.set_lat(l, LAT_RESERVED);
        }
        img.set_lat(reserved, LAT_END);
        let root = img.new_entry(reserved as u32, 0, FF_DIR | FF_ARCHIVE, "");
        img.write_entry(Loc::Root, &root);
        Ok(img)
    }

    /// An image to change, checked first.
    pub fn open(bytes: Vec<u8>, stamp: Stamp) -> Result<Image, FsError> {
        Disk::new(&bytes)?;
        Ok(Image { bytes, stamp })
    }

    pub fn disk(&self) -> Disk<'_> {
        Disk::new(&self.bytes).expect("checked when opened")
    }

    fn new_entry(&self, lump: u32, eof: u16, flags: u8, name: &str) -> Entry {
        Entry {
            lump,
            eof,
            flags,
            date: self.stamp.date,
            time: self.stamp.time,
            aux: 0,
            name: name.to_string(),
        }
    }

    fn set_lat(&mut self, lump: usize, v: u16) {
        put16(&mut self.bytes, LAT_SECTOR * SECTOR + lump * 2, v);
    }

    /// The lowest free lump, zeroed and marked as the end of a chain.
    fn alloc(&mut self) -> Result<u32, FsError> {
        let d = self.disk();
        let l = (0..d.lumps())
            .find(|&l| d.lat(l) == LAT_FREE)
            .ok_or(FsError::NoSpace)?;
        self.set_lat(l, LAT_END);
        self.bytes[l * LUMP..(l + 1) * LUMP].fill(0);
        Ok(l as u32)
    }

    fn free_chain(&mut self, lump: u32) -> Result<(), FsError> {
        for l in self.disk().chain(lump)? {
            self.set_lat(l as usize, LAT_FREE);
        }
        Ok(())
    }

    fn read_entry(&self, loc: Loc) -> Entry {
        let at = match loc {
            Loc::Root => SYS_ROOT_ENTRY,
            Loc::At(a) => a,
        };
        Entry::parse(&self.bytes[at..at + ENTRY])
    }

    fn write_entry(&mut self, loc: Loc, e: &Entry) {
        let at = match loc {
            Loc::Root => SYS_ROOT_ENTRY,
            Loc::At(a) => a,
        };
        self.bytes[at..at + ENTRY].copy_from_slice(&entry_bytes(e));
    }

    /// The image offsets of a directory's entry slots, in order.
    fn slots(&self, dir: &Entry) -> Result<Vec<usize>, FsError> {
        let d = self.disk();
        let chain = d.chain(dir.lump)?;
        let len = (chain.len() - 1) * LUMP + usize::from(dir.eof);
        Ok((0..len / ENTRY)
            .map(|i| {
                let off = i * ENTRY;
                chain[off / LUMP] as usize * LUMP + off % LUMP
            })
            .collect())
    }

    /// The entry named `name` in the directory at `dir`.
    fn find_in(&self, dir: Loc, name: &str) -> Result<Option<Loc>, FsError> {
        let d = self.read_entry(dir);
        if !d.is_dir() {
            return Err(FsError::NotDir(d.name));
        }
        Ok(self.slots(&d)?.into_iter().map(Loc::At).find(|&l| {
            let e = self.read_entry(l);
            e.lump != 0 && e.name == name
        }))
    }

    /// Add an entry to the directory at `dir`: in its first free slot, or at its end
    /// (with a new lump when the last one is full).
    fn add_entry(&mut self, dir: Loc, e: &Entry) -> Result<Loc, FsError> {
        let mut d = self.read_entry(dir);
        for at in self.slots(&d)? {
            if self.read_entry(Loc::At(at)).lump == 0 {
                self.write_entry(Loc::At(at), e);
                return Ok(Loc::At(at));
            }
        }
        let mut chain = self.disk().chain(d.lump)?;
        let len = (chain.len() - 1) * LUMP + usize::from(d.eof);
        if len == chain.len() * LUMP {
            let new = self.alloc()?;
            self.set_lat(*chain.last().unwrap() as usize, new as u16);
            chain.push(new);
        }
        let at = chain[len / LUMP] as usize * LUMP + len % LUMP;
        self.write_entry(Loc::At(at), e);
        d.eof = (len + ENTRY - (chain.len() - 1) * LUMP) as u16;
        self.write_entry(dir, &d);
        Ok(Loc::At(at))
    }

    /// Make the directory at `path` and every one above it that is missing.
    fn mkdirs(&mut self, path: &str) -> Result<Loc, FsError> {
        let mut at = Loc::Root;
        for part in path.split('/').filter(|p| !p.is_empty()) {
            check_name(part)?;
            at = match self.find_in(at, part)? {
                Some(l) if self.read_entry(l).is_dir() => l,
                Some(_) => return Err(FsError::NotDir(part.to_string())),
                None => {
                    let lump = self.alloc()?;
                    let e = self.new_entry(lump, 0, FF_DIR | FF_ARCHIVE, part);
                    self.add_entry(at, &e)?
                }
            };
        }
        Ok(at)
    }

    /// Make a directory (and those above it).
    pub fn mkdir(&mut self, path: &str) -> Result<(), FsError> {
        self.mkdirs(path).map(|_| ())
    }

    /// Write a file at `path` with `flags` (FF_ARCHIVE is added), making its directories;
    /// a file of that name is replaced. Returns its first lump.
    pub fn put(&mut self, path: &str, data: &[u8], flags: u8) -> Result<u32, FsError> {
        let (dir, name) = split(path);
        check_name(name)?;
        let parent = self.mkdirs(&dir)?;
        let old = self.find_in(parent, name)?;
        if let Some(l) = old {
            let e = self.read_entry(l);
            if e.is_dir() {
                return Err(FsError::NotFile(path.to_string()));
            }
            self.free_chain(e.lump)?;
        }
        let n = data.len().div_ceil(LUMP).max(1);
        let mut lumps = Vec::with_capacity(n);
        for _ in 0..n {
            let l = match self.alloc() {
                Ok(l) => l,
                Err(e) => {
                    for &l in &lumps {
                        self.set_lat(l as usize, LAT_FREE);
                    }
                    return Err(e);
                }
            };
            if let Some(&prev) = lumps.last() {
                self.set_lat(prev as usize, l as u16);
            }
            lumps.push(l);
        }
        for (i, chunk) in data.chunks(LUMP).enumerate() {
            let at = lumps[i] as usize * LUMP;
            self.bytes[at..at + chunk.len()].copy_from_slice(chunk);
        }
        let eof = (data.len() - (n - 1) * LUMP) as u16;
        let e = self.new_entry(lumps[0], eof, flags | FF_ARCHIVE, name);
        match old {
            Some(l) => self.write_entry(l, &e),
            None => {
                self.add_entry(parent, &e)?;
            }
        }
        Ok(lumps[0])
    }

    /// Install the MT1802 boot loader (`mtfsboot.bin`, linked at 0100) in sector 0's
    /// first bytes, with its parameters: the system file's first lump, load address and
    /// entry. The system data (from 100) is not touched.
    pub fn install_boot(
        &mut self,
        loader: &[u8],
        first_lump: u32,
        load: u16,
        entry: u16,
    ) -> Result<(), FsError> {
        if loader.len() > BOOT_PARAMS {
            return Err(FsError::BadSize(format!(
                "the boot loader is {} bytes; at most {BOOT_PARAMS}",
                loader.len()
            )));
        }
        let first = u16::try_from(first_lump).map_err(|_| FsError::NoSpace)?;
        self.bytes[..BOOT_PARAMS].fill(0);
        self.bytes[..loader.len()].copy_from_slice(loader);
        put16(&mut self.bytes, BOOT_PARAMS, first);
        put16(&mut self.bytes, BOOT_PARAMS + 2, load);
        put16(&mut self.bytes, BOOT_PARAMS + 4, entry);
        self.bytes[BOOT_PARAMS + 6..0x100].fill(0);
        Ok(())
    }
}

/// Where the system file goes.
pub const SYSTEM_PATH: &str = "/os/mt1802";
/// The lowest address a system image may load at: below it are the ROM's variables and
/// the boot sector (which is running while the image loads).
pub const SYSTEM_LOW: u16 = 0x0300;
/// The image must end below this: the boot loader reads whole lumps, so up to 4K past
/// the image is written, and its variables are at 7A00.
pub const SYSTEM_END: u16 = 0x6A00;

/// The system file from a linked HEX: an Elf/OS program header (load address, size,
/// entry) and the bytes from the lowest address at or above 0300 to the highest, gaps
/// zero. Below 0300 only the reset entry (0000-0004) may be used.
pub fn system_file(hex: &str, entry: u16) -> Result<Vec<u8>, String> {
    let bytes = crate::image::hex_bytes(hex)?;
    if let Some((a, _)) = bytes.iter().find(|(a, _)| *a > 4 && *a < SYSTEM_LOW) {
        return Err(format!(
            "it has data at {a:04X}h: below {SYSTEM_LOW:04X}h only the reset entry \
             (0000-0004) may be used"
        ));
    }
    let high: Vec<&(u16, u8)> = bytes.iter().filter(|(a, _)| *a >= SYSTEM_LOW).collect();
    let lo = high
        .iter()
        .map(|(a, _)| *a)
        .min()
        .ok_or("it has no data from 0300 up")?;
    let hi = high.iter().map(|(a, _)| *a).max().unwrap();
    if hi >= SYSTEM_END {
        return Err(format!(
            "it ends at {hi:04X}h; it must end below {SYSTEM_END:04X}h"
        ));
    }
    if entry < lo || entry > hi {
        return Err(format!(
            "the entry {entry:04X}h is outside it ({lo:04X}-{hi:04X}h)"
        ));
    }
    let len = usize::from(hi - lo) + 1;
    let mut out = Vec::with_capacity(6 + len);
    out.extend_from_slice(&lo.to_be_bytes());
    out.extend_from_slice(&(len as u16).to_be_bytes());
    out.extend_from_slice(&entry.to_be_bytes());
    out.resize(6 + len, 0);
    for (a, v) in high {
        out[6 + usize::from(a - lo)] = *v;
    }
    Ok(out)
}

impl Image {
    /// Make the image bootable: the system file at `/os/mt1802` and the boot loader in
    /// sector 0 pointing at it.
    pub fn sys(&mut self, loader: &[u8], system: &[u8]) -> Result<(), FsError> {
        if system.len() < 7 {
            return Err(FsError::BadSize("the system file has no image".into()));
        }
        let load = u16::from_be_bytes([system[0], system[1]]);
        let entry = u16::from_be_bytes([system[4], system[5]]);
        let lump = self.put(SYSTEM_PATH, system, crate::elfs::FF_EXEC)?;
        self.install_boot(loader, lump, load, entry)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_system_file_is_a_program_from_0300() {
        // 0000: the reset entry; 0300: 11 22; 0310: 33.
        let hex = ":050000007100C00600C4\n:020300001122C8\n:0103100033B9\n:00000001FF\n";
        let f = system_file(hex, 0x0300).unwrap();
        assert_eq!(&f[..6], [0x03, 0x00, 0x00, 0x11, 0x03, 0x00]);
        assert_eq!(f.len(), 6 + 0x11);
        assert_eq!((f[6], f[7], f[6 + 0x10]), (0x11, 0x22, 0x33));
        assert!(system_file(hex, 0x0400).is_err(), "an entry outside it");
        let low = ":0102000055A8\n:00000001FF\n";
        assert!(system_file(low, 0x0200).is_err(), "data below 0300");
        let mut img = Image::format(2048, stamp()).unwrap();
        img.sys(&[0xC4; 16], &f).unwrap();
        let d = img.disk();
        let e = d.lookup(SYSTEM_PATH).unwrap();
        assert_eq!(d.read(&e).unwrap(), f);
        assert_eq!(e.flags, crate::elfs::FF_EXEC | FF_ARCHIVE);
        let p = &img.bytes[BOOT_PARAMS..BOOT_PARAMS + 6];
        assert_eq!(u16::from_be_bytes([p[0], p[1]]) as u32, e.lump);
        assert_eq!(&p[2..], [0x03, 0x00, 0x03, 0x00]);
    }

    fn stamp() -> Stamp {
        Stamp::new(2024, 5, 17, 13, 45, 50)
    }

    #[test]
    fn a_formatted_image_is_laid_out_as_mini_dos_does_it() {
        let img = Image::format(2048, stamp()).unwrap();
        let d = img.disk();
        assert_eq!((d.sectors(), d.lumps(), d.fs_type()), (2048, 256, 1));
        assert_eq!((d.root().lump, d.root_sector()), (3, 24));
        assert_eq!(usize::from(d.lump_sectors()), LUMP_SECTORS);
        assert!((0..3).all(|l| d.lat(l) == LAT_RESERVED));
        assert_eq!(d.lat(3), LAT_END);
        assert_eq!(d.free_lumps(), 252);
        assert_eq!(
            stamp(),
            Stamp {
                date: 0x30B1,
                time: 0x6DB9
            }
        );
        assert_eq!(d.root().date, 0x30B1);
        assert!(d.check().is_empty());
    }

    #[test]
    fn files_and_directories_read_back() {
        let mut img = Image::format(2048, stamp()).unwrap();
        let big: Vec<u8> = (0..10_000u32).map(|i| i as u8).collect();
        img.put("/a/b/big", &big, 0x02).unwrap();
        img.put("/hello", b"hi there", 0).unwrap();
        img.mkdir("/empty").unwrap();
        let d = img.disk();
        assert_eq!(d.read(&d.lookup("/a/b/big").unwrap()).unwrap(), big);
        assert_eq!(
            d.chain(d.lookup("/a/b/big").unwrap().lump).unwrap().len(),
            3
        );
        assert_eq!(d.lookup("/a/b/big").unwrap().flags, 0x12);
        assert_eq!(d.read(&d.lookup("/hello").unwrap()).unwrap(), b"hi there");
        assert!(d.lookup("/empty").unwrap().is_dir());
        assert!(d.check().is_empty(), "{:?}", d.check());
        // The unused name bytes are clear.
        let root = d.read(&d.root()).unwrap();
        assert!(
            root[12 + 1..32].iter().all(|&b| b == 0),
            "{:02X?}",
            &root[..32]
        );
    }

    #[test]
    fn a_file_is_replaced_and_its_old_lumps_freed() {
        let mut img = Image::format(2048, stamp()).unwrap();
        img.put("/f", &[1u8; 9000], 0).unwrap();
        let before = img.disk().free_lumps();
        img.put("/f", b"short", 0).unwrap();
        let d = img.disk();
        assert_eq!(d.free_lumps(), before + 2);
        assert_eq!(d.read(&d.lookup("/f").unwrap()).unwrap(), b"short");
        assert!(d.check().is_empty());
    }

    #[test]
    fn a_directory_grows_a_lump_after_128_entries() {
        let mut img = Image::format(2048, stamp()).unwrap();
        for i in 0..130 {
            img.put(&format!("/d/f{i}"), &[i as u8], 0).unwrap();
        }
        let d = img.disk();
        let dir = d.lookup("/d").unwrap();
        assert_eq!(d.chain(dir.lump).unwrap().len(), 2);
        assert_eq!(dir.eof, 64);
        assert_eq!(d.list(&dir).unwrap().len(), 130);
        assert_eq!(d.read(&d.lookup("/d/f129").unwrap()).unwrap(), [129]);
        assert!(d.check().is_empty());
    }

    #[test]
    fn errors_a_full_disk_bad_names_and_files_in_the_way() {
        let mut img = Image::format(256, stamp()).unwrap(); // 32 lumps, 28 free
        assert_eq!(
            img.put("/big", &vec![0; 40 * LUMP], 0),
            Err(FsError::NoSpace)
        );
        assert_eq!(img.disk().free_lumps(), 28, "nothing was kept");
        assert!(matches!(
            img.put("/a-name-much-too-long-for-it", b"", 0),
            Err(FsError::BadName(_))
        ));
        img.put("/f", b"x", 0).unwrap();
        assert!(matches!(img.put("/f/g", b"y", 0), Err(FsError::NotDir(_))));
        img.mkdir("/d").unwrap();
        assert!(matches!(img.put("/d", b"y", 0), Err(FsError::NotFile(_))));
    }

    #[test]
    fn the_boot_loader_keeps_the_system_data() {
        let mut img = Image::format(2048, stamp()).unwrap();
        let sys = img.bytes[0x100..0x200].to_vec();
        img.install_boot(&[0xAA; 0x40], 0x1234, 0x0300, 0x1900)
            .unwrap();
        assert_eq!(&img.bytes[..0x40], &[0xAA; 0x40][..]);
        assert_eq!(
            &img.bytes[BOOT_PARAMS..BOOT_PARAMS + 6],
            [0x12, 0x34, 0x03, 0x00, 0x19, 0x00]
        );
        assert_eq!(&img.bytes[0x100..0x200], &sys[..]);
        assert!(img.install_boot(&[0; 0xF9], 4, 0, 0).is_err());
    }
}
