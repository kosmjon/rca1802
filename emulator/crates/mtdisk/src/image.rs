//! `mtdisk image` and `mtdisk check`: the program disk (design.md stage 3, "Disk layout"
//! and "Catalog").
//!
//! ```text
//! LBA 0        the boot sector (--boot FILE, else zeros)
//! LBA 1 .. c   the catalog
//! then         the system image: the system hex's bytes from 0500 to its end
//! then         each present segment, in SYSTEM.DEF order: its image sectors (the stored
//!              bytes), then its fixup sectors (the count N, then N offsets)
//! ```
//!
//! The catalog, all words big-endian:
//!
//! ```text
//! +0   4   "MTCD"           +4  1  version 1      +5  1  catalog sectors c (1-7)
//! +6   1   entries k         +7  1  minimum banks (0: not declared)
//! +8   2   system load address       +10 2  system length     +12 2  system entry
//! +14  3   system first LBA          +17 15 reserved
//! +32  24 * k entries:
//!      +0 segment  +1 flags (bit 0 boot, bit 1 bank hint, bit 2 apart hint)
//!      +2 bank hint  +3 apart (a segment number)  +4 3 first LBA  +7 image sectors
//!      +8 fixup sectors  +9 reserved  +10 2 size  +12 2 stored length  +14 2 reserved
//!      +16 8 name, ASCII, space-padded
//! +32+24k  2  checksum: the 16-bit sum of every byte before it. The rest is zeros.
//! ```

use std::path::Path;

use crate::def::{DefError, Entry, Load, SystemDef, MAX_SEGMENT_NAME};
use crate::gen::HEADER_LEN;
use crate::link::{check_image, Image, STORED_OFFSET};

pub const SECTOR: usize = 512;
pub const CATALOG_MAGIC: [u8; 4] = *b"MTCD";
pub const CATALOG_VERSION: u8 = 1;
pub const CATALOG_HEADER: usize = 32;
pub const ENTRY_LEN: usize = 24;
pub const MAX_CATALOG_SECTORS: usize = 7;
/// Where the system image starts: the jump table. Below it are the ROM's variables and
/// the boot sector, which the boot sector must not overwrite.
pub const SYSTEM_BASE: u16 = 0x0500;
/// The reset entry (direct load only), left out of the disk's system image.
pub const RESET_END: u16 = 0x0005;
/// Pages of the window in one bank.
pub const BANK_PAGES: usize = 128;

pub const FLAG_BOOT: u8 = 0x01;
pub const FLAG_BANK: u8 = 0x02;
pub const FLAG_APART: u8 = 0x04;

/// The system image entry of the catalog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemEntry {
    pub load: u16,
    pub len: u16,
    pub entry: u16,
    pub lba: u32,
}

/// A segment's catalog entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatEntry {
    pub number: u8,
    pub flags: u8,
    pub bank: u8,
    pub apart: u8,
    pub lba: u32,
    pub image_sectors: u8,
    pub fixup_sectors: u8,
    pub size: u16,
    pub stored: u16,
    pub name: String,
}

impl CatEntry {
    pub fn boot(&self) -> bool {
        self.flags & FLAG_BOOT != 0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Catalog {
    pub minimum_banks: u8,
    pub system: SystemEntry,
    pub entries: Vec<CatEntry>,
}

fn sectors(bytes: usize) -> usize {
    bytes.div_ceil(SECTOR)
}

fn be16(b: &[u8], at: usize) -> u16 {
    u16::from_be_bytes([b[at], b[at + 1]])
}

fn be24(b: &[u8], at: usize) -> u32 {
    u32::from(b[at]) << 16 | u32::from(b[at + 1]) << 8 | u32::from(b[at + 2])
}

fn put24(b: &mut [u8], at: usize, v: u32) {
    b[at] = (v >> 16) as u8;
    b[at + 1] = (v >> 8) as u8;
    b[at + 2] = v as u8;
}

/// The checksum: the 16-bit sum of the bytes.
pub fn checksum(bytes: &[u8]) -> u16 {
    bytes
        .iter()
        .fold(0u16, |s, &b| s.wrapping_add(u16::from(b)))
}

impl Catalog {
    /// Sectors the catalog takes.
    pub fn sectors(&self) -> usize {
        sectors(CATALOG_HEADER + ENTRY_LEN * self.entries.len() + 2)
    }

    /// The catalog's sectors.
    pub fn encode(&self) -> Vec<u8> {
        let c = self.sectors();
        let mut b = vec![0; c * SECTOR];
        b[..4].copy_from_slice(&CATALOG_MAGIC);
        b[4] = CATALOG_VERSION;
        b[5] = c as u8;
        b[6] = self.entries.len() as u8;
        b[7] = self.minimum_banks;
        b[8..10].copy_from_slice(&self.system.load.to_be_bytes());
        b[10..12].copy_from_slice(&self.system.len.to_be_bytes());
        b[12..14].copy_from_slice(&self.system.entry.to_be_bytes());
        put24(&mut b, 14, self.system.lba);
        for (i, e) in self.entries.iter().enumerate() {
            let at = CATALOG_HEADER + ENTRY_LEN * i;
            let d = &mut b[at..at + ENTRY_LEN];
            d[0] = e.number;
            d[1] = e.flags;
            d[2] = e.bank;
            d[3] = e.apart;
            put24(d, 4, e.lba);
            d[7] = e.image_sectors;
            d[8] = e.fixup_sectors;
            d[10..12].copy_from_slice(&e.size.to_be_bytes());
            d[12..14].copy_from_slice(&e.stored.to_be_bytes());
            let mut name = e.name.as_bytes().to_vec();
            name.resize(8, b' ');
            d[16..24].copy_from_slice(&name);
        }
        let end = CATALOG_HEADER + ENTRY_LEN * self.entries.len();
        let sum = checksum(&b[..end]);
        b[end..end + 2].copy_from_slice(&sum.to_be_bytes());
        b
    }

    /// Read a catalog from the disk's sectors from LBA 1 (at least its first sector).
    pub fn decode(b: &[u8]) -> Result<Catalog, String> {
        if b.len() < SECTOR {
            return Err("the disk has no catalog sector".into());
        }
        if b[..4] != CATALOG_MAGIC {
            return Err(format!("LBA 1 is not a catalog (magic {:02X?})", &b[..4]));
        }
        if b[4] != CATALOG_VERSION {
            return Err(format!(
                "catalog version {} (this tool reads {CATALOG_VERSION})",
                b[4]
            ));
        }
        let (c, k) = (b[5] as usize, b[6] as usize);
        let end = CATALOG_HEADER + ENTRY_LEN * k;
        if c == 0 || c > MAX_CATALOG_SECTORS || sectors(end + 2) != c {
            return Err(format!("{k} entries do not fit {c} catalog sectors"));
        }
        if b.len() < c * SECTOR {
            return Err(format!("the disk ends inside the catalog ({c} sectors)"));
        }
        let want = be16(b, end);
        if checksum(&b[..end]) != want {
            return Err(format!(
                "the catalog's checksum is {:04X}h, it says {want:04X}h",
                checksum(&b[..end])
            ));
        }
        let entries = (0..k)
            .map(|i| {
                let d = &b[CATALOG_HEADER + ENTRY_LEN * i..][..ENTRY_LEN];
                CatEntry {
                    number: d[0],
                    flags: d[1],
                    bank: d[2],
                    apart: d[3],
                    lba: be24(d, 4),
                    image_sectors: d[7],
                    fixup_sectors: d[8],
                    size: be16(d, 10),
                    stored: be16(d, 12),
                    name: String::from_utf8_lossy(&d[16..24]).trim_end().to_string(),
                }
            })
            .collect();
        Ok(Catalog {
            minimum_banks: b[7],
            system: SystemEntry {
                load: be16(b, 8),
                len: be16(b, 10),
                entry: be16(b, 12),
                lba: be24(b, 14),
            },
            entries,
        })
    }
}

/// The data bytes of an Intel HEX file: (address, byte), in file order.
pub fn hex_bytes(text: &str) -> Result<Vec<(u16, u8)>, String> {
    let mut out = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let l = line.trim();
        if l.is_empty() {
            continue;
        }
        let bad = || format!("line {}: not an Intel HEX record", n + 1);
        let hex = l.strip_prefix(':').ok_or_else(bad)?;
        if hex.len() % 2 != 0 || hex.len() < 10 {
            return Err(bad());
        }
        let b: Vec<u8> = (0..hex.len() / 2)
            .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16))
            .collect::<Result<_, _>>()
            .map_err(|_| bad())?;
        let count = b[0] as usize;
        if b.len() != count + 5 || checksum(&b) & 0xFF != 0 {
            return Err(format!("line {}: bad length or checksum", n + 1));
        }
        let addr = be16(&b, 1);
        match b[3] {
            0 => {
                for (i, &v) in b[4..4 + count].iter().enumerate() {
                    out.push((addr.wrapping_add(i as u16), v));
                }
            }
            1 => break,
            t => {
                return Err(format!(
                    "line {}: record type {t:02X} is not used here",
                    n + 1
                ))
            }
        }
    }
    Ok(out)
}

/// The system image from a HEX file: the bytes from 0500 to the highest, gaps zero.
/// Bytes below 0500 other than the reset entry (0000-0004) are an error.
pub fn system_image(text: &str) -> Result<Vec<u8>, String> {
    let bytes = hex_bytes(text)?;
    if let Some((a, _)) = bytes
        .iter()
        .find(|(a, _)| *a >= RESET_END && *a < SYSTEM_BASE)
    {
        return Err(format!(
            "it has data at {a:04X}h: below 0500 only the reset entry (0000-0004) may be \
             used, because the boot sector loads the image from 0500"
        ));
    }
    let top = bytes
        .iter()
        .filter(|(a, _)| *a >= SYSTEM_BASE)
        .map(|(a, _)| *a)
        .max()
        .ok_or("it has no data from 0500 up")?;
    let mut img = vec![0; usize::from(top - SYSTEM_BASE) + 1];
    for (a, v) in bytes.into_iter().filter(|(a, _)| *a >= SYSTEM_BASE) {
        img[usize::from(a - SYSTEM_BASE)] = v;
    }
    Ok(img)
}

/// A label's address in a Link/02 `.sym` file (`NAME  hexaddr` per line).
pub fn symbol(sym: &str, name: &str) -> Option<u16> {
    sym.lines().find_map(|l| {
        let mut f = l.split_whitespace();
        let n = f.next()?;
        n.eq_ignore_ascii_case(name)
            .then(|| u16::from_str_radix(f.next()?.trim_end_matches(['h', 'H']), 16).ok())?
    })
}

/// Where a boot segment is placed by the minimum-configuration check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placement {
    pub name: String,
    pub bank: u8,
    pub page: u8,
    pub pages: u8,
}

/// A segment to place: name, size in bytes, bank hint, apart hint.
#[derive(Debug, Clone)]
pub struct ToPlace {
    pub name: String,
    pub size: usize,
    pub bank: Option<u8>,
    pub apart: Option<String>,
}

/// Place `segs` as the boot does: largest first (ties in the given order), each in the
/// first bank of `1..=banks` (its hint's bank only, if it has one; never a bank holding
/// a segment it is apart from, either way round) with a run of free pages, at the lowest
/// such page. Returns the placements in that order, or what did not fit.
pub fn place(segs: &[ToPlace], banks: u8) -> Result<Vec<Placement>, Vec<String>> {
    let mut order: Vec<&ToPlace> = segs.iter().collect();
    order.sort_by_key(|s| std::cmp::Reverse(s.size));
    let mut used = vec![[false; BANK_PAGES]; usize::from(banks) + 1];
    let mut out: Vec<Placement> = Vec::new();
    let mut errs = Vec::new();
    for s in order {
        let pages = s.size.div_ceil(256).max(1);
        let apart_banks: Vec<u8> = out
            .iter()
            .filter(|p| {
                s.apart.as_deref() == Some(p.name.as_str())
                    || segs
                        .iter()
                        .any(|o| o.name == p.name && o.apart.as_deref() == Some(s.name.as_str()))
            })
            .map(|p| p.bank)
            .collect();
        let candidates: Vec<u8> = match s.bank {
            Some(b) => vec![b],
            None => (1..=banks).collect(),
        };
        let found = candidates
            .iter()
            .filter(|b| (1..=banks).contains(b) && !apart_banks.contains(b))
            .filter(|_| pages <= BANK_PAGES)
            .find_map(|&b| {
                let map = &used[usize::from(b)];
                (0..=BANK_PAGES.saturating_sub(pages))
                    .find(|&p| map[p..p + pages].iter().all(|u| !u))
                    .map(|p| (b, p))
            });
        match found {
            Some((b, p)) if pages <= BANK_PAGES => {
                used[usize::from(b)][p..p + pages].fill(true);
                out.push(Placement {
                    name: s.name.clone(),
                    bank: b,
                    page: p as u8,
                    pages: pages as u8,
                });
            }
            _ => errs.push(match s.bank {
                Some(b) if !(1..=banks).contains(&b) => format!(
                    "boot segment {} must go in bank {b}, outside the minimum configuration (banks 1-{banks})",
                    s.name
                ),
                _ => format!(
                    "boot segment {} ({pages} pages) does not fit in the minimum configuration (banks 1-{banks})",
                    s.name
                ),
            }),
        }
    }
    if errs.is_empty() {
        Ok(out)
    } else {
        Err(errs)
    }
}

/// A built disk.
#[derive(Debug)]
pub struct Disk {
    pub bytes: Vec<u8>,
    pub catalog: Catalog,
    /// Problems that do not stop the build: the minimum configuration.
    pub warnings: Vec<String>,
    /// The boot placement the minimum-configuration check found.
    pub placement: Vec<Placement>,
}

/// Build the disk for `def`: the system hex, the `.seg` files in `build` (from
/// `mtdisk link`), and the boot sector `boot` (at most 512 bytes; zeros if `None`).
pub fn build(def: &SystemDef, build: &Path, boot: Option<&[u8]>) -> Result<Disk, Vec<DefError>> {
    let err = |line: usize, m: String| DefError {
        file: def.file.clone(),
        line,
        message: m,
    };
    let mut errs = Vec::new();
    // The system image.
    let Some(sys) = &def.system else {
        return Err(vec![err(
            0,
            "no `system` line: the disk needs the system image".into(),
        )]);
    };
    let hex_path = def.resolve(&sys.hex);
    let text = std::fs::read_to_string(&hex_path)
        .map_err(|e| vec![err(sys.line, format!("{}: {e}", hex_path.display()))])?;
    let system = system_image(&text)
        .map_err(|m| vec![err(sys.line, format!("{}: {m}", hex_path.display()))])?;
    let entry = match &sys.entry {
        Entry::Addr(a) => *a,
        Entry::Symbol(name) => {
            let sym_path = hex_path.with_extension("sym");
            let found = std::fs::read_to_string(&sym_path)
                .ok()
                .and_then(|s| symbol(&s, name));
            match found {
                Some(a) => a,
                None => {
                    return Err(vec![err(
                        sys.line,
                        format!(
                        "the entry label {name} is not in {} (link with -S, or give `entry ADDR`)",
                        sym_path.display()
                    ),
                    )])
                }
            }
        }
    };
    let sys_end = SYSTEM_BASE as usize + system.len();
    if !(SYSTEM_BASE as usize..sys_end).contains(&(entry as usize)) {
        errs.push(err(
            sys.line,
            format!(
                "the entry {entry:04X}h is outside the system image (0500-{:04X}h)",
                sys_end - 1
            ),
        ));
    }
    // The segments.
    let mut images: Vec<(&crate::def::Segment, Image)> = Vec::new();
    for s in def.present() {
        let path = build.join(format!("{}.seg", s.name));
        let img = match std::fs::read(&path) {
            Ok(d) => Image::from_seg_file(&d),
            Err(e) => Err(format!("{e} (run mtdisk link first)")),
        };
        match img {
            Ok(img) => {
                let names: Vec<Option<String>> = s
                    .slots
                    .iter()
                    .map(|f| f.as_ref().map(|f| f.name.clone()))
                    .collect();
                let problems = check_image(s.number, &names, &img.bytes, &img.fixups);
                if problems.is_empty() {
                    images.push((s, img));
                } else {
                    errs.extend(problems.into_iter().map(|m| {
                        err(
                            s.line,
                            format!("segment {}: {}: {m}", s.name, path.display()),
                        )
                    }));
                }
            }
            Err(m) => errs.push(err(
                s.line,
                format!("segment {}: {}: {m}", s.name, path.display()),
            )),
        }
    }
    if images.len() > 127 {
        errs.push(err(
            0,
            format!("{} present segments: the catalog holds 127", images.len()),
        ));
    }
    if !errs.is_empty() {
        return Err(errs);
    }
    assemble(def, &system, entry, &images, boot)
}

/// Lay out a disk from its pieces (what [`build`] reads from files): the system image
/// (loaded at 0500), its entry, each present segment with its checked image, in
/// catalog order, and the boot sector.
pub fn assemble(
    def: &SystemDef,
    system: &[u8],
    entry: u16,
    images: &[(&crate::def::Segment, Image)],
    boot: Option<&[u8]>,
) -> Result<Disk, Vec<DefError>> {
    let err = |line: usize, m: String| DefError {
        file: def.file.clone(),
        line,
        message: m,
    };
    let mut entries = Vec::new();
    let c = sectors(CATALOG_HEADER + ENTRY_LEN * images.len() + 2);
    let sys_lba = 1 + c;
    let mut lba = sys_lba + sectors(system.len());
    let number = |name: &str| def.segment(name).map_or(0, |s| s.number);
    for (s, img) in images {
        let fixup_bytes = 2 + 2 * img.fixups.len();
        let (is, fs) = (sectors(img.stored), sectors(fixup_bytes));
        if is > 255 || fs > 255 {
            return Err(vec![err(
                s.line,
                format!("segment {}: too large for the catalog", s.name),
            )]);
        }
        let mut flags = 0;
        if s.load == Load::Boot {
            flags |= FLAG_BOOT;
        }
        if s.bank.is_some() {
            flags |= FLAG_BANK;
        }
        if s.apart.is_some() {
            flags |= FLAG_APART;
        }
        entries.push(CatEntry {
            number: s.number,
            flags,
            bank: s.bank.unwrap_or(0),
            apart: s.apart.as_deref().map_or(0, number),
            lba: lba as u32,
            image_sectors: is as u8,
            fixup_sectors: fs as u8,
            size: img.size() as u16,
            stored: img.stored as u16,
            name: s.name.clone(),
        });
        lba += is + fs;
    }
    let catalog = Catalog {
        minimum_banks: def.minimum_banks.unwrap_or(0),
        system: SystemEntry {
            load: SYSTEM_BASE,
            len: system.len() as u16,
            entry,
            lba: sys_lba as u32,
        },
        entries,
    };
    let mut bytes = vec![0; lba * SECTOR];
    if let Some(b) = boot {
        if b.len() > SECTOR {
            return Err(vec![err(
                0,
                format!("the boot sector is {} bytes, more than 512", b.len()),
            )]);
        }
        bytes[..b.len()].copy_from_slice(b);
    }
    bytes[SECTOR..SECTOR * (1 + c)].copy_from_slice(&catalog.encode());
    bytes[sys_lba * SECTOR..][..system.len()].copy_from_slice(system);
    for ((_, img), e) in images.iter().zip(&catalog.entries) {
        let at = e.lba as usize * SECTOR;
        bytes[at..at + img.stored].copy_from_slice(&img.bytes[..img.stored]);
        let mut f = (img.fixups.len() as u16).to_be_bytes().to_vec();
        for x in &img.fixups {
            f.extend_from_slice(&x.to_be_bytes());
        }
        let fat = at + usize::from(e.image_sectors) * SECTOR;
        bytes[fat..fat + f.len()].copy_from_slice(&f);
    }
    // The minimum configuration.
    let (warnings, placement) = match def.minimum_banks {
        None => (Vec::new(), Vec::new()),
        Some(banks) => {
            let boot_segs: Vec<ToPlace> = images
                .iter()
                .filter(|(s, _)| s.load == Load::Boot)
                .map(|(s, img)| ToPlace {
                    name: s.name.clone(),
                    size: img.size(),
                    bank: s.bank,
                    apart: s.apart.clone(),
                })
                .collect();
            match place(&boot_segs, banks) {
                Ok(p) => (Vec::new(), p),
                Err(w) => (w, Vec::new()),
            }
        }
    };
    Ok(Disk {
        bytes,
        catalog,
        warnings,
        placement,
    })
}

/// Read a disk back: the catalog, the system image's place, and every segment image
/// (header, size, stored length, table, fixups). Returns the catalog, or every problem.
pub fn check(disk: &[u8]) -> Result<Catalog, Vec<String>> {
    if !disk.len().is_multiple_of(SECTOR) {
        return Err(vec![format!("{} bytes is not whole sectors", disk.len())]);
    }
    let total = disk.len() / SECTOR;
    let cat = Catalog::decode(disk.get(SECTOR..).unwrap_or_default()).map_err(|m| vec![m])?;
    let mut errs = Vec::new();
    let c = cat.sectors();
    // Every extent: (first LBA, sectors, what).
    let mut extents = vec![(0usize, 1 + c, "the boot sector and catalog".to_string())];
    let s = &cat.system;
    if s.load != SYSTEM_BASE {
        errs.push(format!(
            "the system image loads at {:04X}h, not 0500h",
            s.load
        ));
    }
    let sys_end = usize::from(s.load) + usize::from(s.len);
    if s.len == 0 || !(usize::from(s.load)..sys_end).contains(&usize::from(s.entry)) {
        errs.push(format!(
            "the system entry {:04X}h is outside its image",
            s.entry
        ));
    }
    extents.push((
        s.lba as usize,
        sectors(usize::from(s.len)),
        "the system image".into(),
    ));
    let mut seen = Vec::new();
    for e in &cat.entries {
        let what = format!("segment {:02X}h {}", e.number, e.name);
        if seen.contains(&e.number) {
            errs.push(format!("{what}: listed twice"));
        }
        seen.push(e.number);
        if e.name.is_empty() || e.name.len() > MAX_SEGMENT_NAME || !e.name.is_ascii() {
            errs.push(format!("{what}: a bad name"));
        }
        let n = usize::from(e.image_sectors) + usize::from(e.fixup_sectors);
        extents.push((e.lba as usize, n, what.clone()));
        let (first, stored, size) = (e.lba as usize, usize::from(e.stored), usize::from(e.size));
        if first + n > total {
            errs.push(format!(
                "{what}: LBA {first}+{n} is past the end of the disk ({total})"
            ));
            continue;
        }
        if sectors(stored) != usize::from(e.image_sectors) || stored > size {
            errs.push(format!("{what}: stored length {stored:04X}h, size {size:04X}h and {} image sectors disagree", e.image_sectors));
            continue;
        }
        let at = first * SECTOR;
        let mut bytes = disk[at..at + stored].to_vec();
        bytes.resize(size, 0);
        let fat = at + usize::from(e.image_sectors) * SECTOR;
        let fend = fat + usize::from(e.fixup_sectors) * SECTOR;
        let count = usize::from(be16(disk, fat));
        if fat + 2 + 2 * count > fend {
            errs.push(format!(
                "{what}: {count} fixups do not fit its {} fixup sectors",
                e.fixup_sectors
            ));
            continue;
        }
        let fixups: Vec<u16> = (0..count).map(|i| be16(disk, fat + 2 + 2 * i)).collect();
        if bytes.len() < HEADER_LEN + 2 {
            errs.push(format!("{what}: too short for a header"));
            continue;
        }
        if usize::from(be16(&bytes, 4)) != size
            || usize::from(be16(&bytes, STORED_OFFSET)) != stored
        {
            errs.push(format!(
                "{what}: the header's size or stored length differs from the catalog"
            ));
        }
        let slots: Vec<Option<String>> = (0..usize::from(bytes[HEADER_LEN + 1]))
            .map(|i| {
                let at = HEADER_LEN + 2 + 2 * i;
                (bytes.get(at..at + 2) != Some(&[0, 0][..])).then(|| format!("slot {i}"))
            })
            .collect();
        errs.extend(
            check_image(e.number, &slots, &bytes, &fixups)
                .into_iter()
                .map(|m| format!("{what}: {m}")),
        );
    }
    extents.sort();
    for w in extents.windows(2) {
        if w[0].0 + w[0].1 > w[1].0 {
            errs.push(format!("{} and {} overlap on the disk", w[0].2, w[1].2));
        }
    }
    if let Some(last) = extents.last() {
        if last.0 + last.1 > total {
            errs.push(format!("{} runs past the end of the disk", last.2));
        }
    }
    if errs.is_empty() {
        Ok(cat)
    } else {
        Err(errs)
    }
}

/// The `check` command's text: the catalog, one line each.
pub fn report(cat: &Catalog) -> String {
    let s = &cat.system;
    let mut out = format!(
        "catalog: {} sectors, {} segments, minimum banks {}\n\
         system:  LBA {}, {:04X}h bytes at {:04X}h, entry {:04X}h\n",
        cat.sectors(),
        cat.entries.len(),
        cat.minimum_banks,
        s.lba,
        s.len,
        s.load,
        s.entry
    );
    for e in &cat.entries {
        let mut how = if e.boot() {
            "boot".to_string()
        } else {
            "demand".into()
        };
        if e.flags & FLAG_BANK != 0 {
            how.push_str(&format!(", bank {}", e.bank));
        }
        if e.flags & FLAG_APART != 0 {
            how.push_str(&format!(", apart {:02X}h", e.apart));
        }
        out.push_str(&format!(
            "{:02X}h {:<8} LBA {}, {}+{} sectors, size {:04X}h, stored {:04X}h, {how}\n",
            e.number, e.name, e.lba, e.image_sectors, e.fixup_sectors, e.size, e.stored
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cat(k: usize) -> Catalog {
        Catalog {
            minimum_banks: 2,
            system: SystemEntry {
                load: 0x0500,
                len: 0x0C00,
                entry: 0x0F10,
                lba: 2,
            },
            entries: (0..k)
                .map(|i| CatEntry {
                    number: i as u8,
                    flags: FLAG_BOOT | FLAG_APART,
                    bank: 0,
                    apart: 3,
                    lba: 10 + i as u32,
                    image_sectors: 1,
                    fixup_sectors: 1,
                    size: 0x123,
                    stored: 0x100,
                    name: format!("S{i}"),
                })
                .collect(),
        }
    }

    #[test]
    fn the_catalog_round_trips() {
        for k in [0, 1, 20, 127] {
            let c = cat(k);
            let b = c.encode();
            assert_eq!(b.len(), c.sectors() * SECTOR);
            assert_eq!(Catalog::decode(&b).unwrap(), c, "{k} entries");
        }
        assert_eq!(cat(0).sectors(), 1);
        assert_eq!(cat(19).sectors(), 1, "32 + 24 * 19 + 2 = 490");
        assert_eq!(cat(20).sectors(), 2, "32 + 24 * 20 + 2 = 514");
        assert_eq!(cat(127).sectors(), 7);
    }

    #[test]
    fn a_damaged_catalog_is_refused() {
        let mut b = cat(3).encode();
        b[40] ^= 1;
        assert!(Catalog::decode(&b).unwrap_err().contains("checksum"));
        let mut b = cat(3).encode();
        b[0] = b'X';
        assert!(Catalog::decode(&b).unwrap_err().contains("not a catalog"));
        let mut b = cat(3).encode();
        b[4] = 2;
        assert!(Catalog::decode(&b).unwrap_err().contains("version 2"));
    }

    #[test]
    fn the_system_image_starts_at_0500() {
        // 0000: 71 00 C0 06 00 (the reset entry), 0500: 11 22, 0510: 33.
        let hex = ":050000007100C00600C4\n:020500001122C6\n:0105100033B7\n:00000001FF\n";
        let img = system_image(hex).unwrap();
        assert_eq!(img.len(), 0x11);
        assert_eq!((img[0], img[1], img[0x10]), (0x11, 0x22, 0x33));
        let low = ":0100300055 7A\n".replace(' ', "");
        assert!(system_image(&low).unwrap_err().contains("0030h"));
        assert!(
            hex_bytes(":0100300055 7B\n".replace(' ', "").as_str()).is_err(),
            "checksum"
        );
    }

    #[test]
    fn symbols_come_from_the_sym_file() {
        let sym = "APPMAIN    1000\nBOOT       0f80\n";
        assert_eq!(symbol(sym, "boot"), Some(0x0F80));
        assert_eq!(symbol(sym, "NONE"), None);
    }

    fn seg(name: &str, size: usize, bank: Option<u8>, apart: Option<&str>) -> ToPlace {
        ToPlace {
            name: name.into(),
            size,
            bank,
            apart: apart.map(Into::into),
        }
    }

    #[test]
    fn placement_is_largest_first_first_fit() {
        let p = place(
            &[
                seg("A", 0x100, None, None),
                seg("B", 0x7000, None, None),
                seg("C", 0x2000, None, None),
            ],
            2,
        )
        .unwrap();
        let got: Vec<_> = p
            .iter()
            .map(|p| (p.name.as_str(), p.bank, p.page))
            .collect();
        assert_eq!(got, [("B", 1, 0), ("C", 2, 0), ("A", 1, 0x70)]);
    }

    #[test]
    fn placement_honours_hints() {
        let p = place(
            &[
                seg("CHESS", 0x1000, None, None),
                seg("CHECKERS", 0x800, None, Some("CHESS")),
                seg("MENU", 0x400, Some(2), None),
            ],
            3,
        )
        .unwrap();
        let bank = |n: &str| p.iter().find(|p| p.name == n).unwrap().bank;
        assert_eq!(bank("CHESS"), 1);
        assert_ne!(bank("CHECKERS"), 1, "apart from CHESS");
        assert_eq!(bank("MENU"), 2);
        // The other way round: CHESS placed after CHECKERS still keeps apart.
        let p = place(
            &[
                seg("CHESS", 0x100, None, None),
                seg("CHECKERS", 0x800, None, Some("CHESS")),
            ],
            2,
        )
        .unwrap();
        assert_ne!(p[0].bank, p[1].bank);
    }

    #[test]
    fn placement_reports_what_does_not_fit() {
        let e = place(&[seg("BIG", 0x8001, None, None)], 7).unwrap_err();
        assert!(e[0].contains("BIG (129 pages) does not fit"), "{e:?}");
        let e = place(
            &[seg("A", 0x6000, None, None), seg("B", 0x6000, None, None)],
            1,
        )
        .unwrap_err();
        assert!(e[0].contains("B (96 pages)"), "{e:?}");
        let e = place(&[seg("H", 0x100, Some(5), None)], 2).unwrap_err();
        assert!(e[0].contains("must go in bank 5"), "{e:?}");
        let e = place(
            &[
                seg("X", 0x100, None, None),
                seg("Y", 0x100, None, Some("X")),
            ],
            1,
        )
        .unwrap_err();
        assert!(e[0].contains("Y (1 pages)"), "{e:?}");
    }
}
