//! `mtdisk prog`: an MT1802 program file from Link/02 objects (MT1802 kernel spec,
//! design section 6.1).
//!
//! A program is linked like a segment (`link`), but with a header module of its own in
//! place of `FT_<seg>`: the image is
//!
//! ```text
//! +0 "SG"  +2 version 1  +3 FFh (a program, not a segment)  +4 size  +6 stored length
//! +8 the entry address (relocated, so the loaded copy holds the real address)
//! ...  the code and data, up to +size
//! ```
//!
//! The file, in sectors, so the loader reads it as it reads a segment from a disk:
//!
//! ```text
//! sector 0   the Elf/OS header: load address 0000 (relocatable), size, start (the
//!            entry's offset); then "MP", version 1, the stored length; zeros
//! sector 1-  the stored bytes (zero-padded to a sector)
//! then       the number of fixups and the fixups (the offsets of the high bytes to
//!            relocate), at a sector's start
//! ```
//!
//! All words are big-endian. Real Mini/DOS cannot run the file (load address 0000),
//! which is intended: the program calls our kernel.

use std::path::{Path, PathBuf};

use crate::gen::{FORMAT_VERSION, HEADER_LEN, MAGIC};
use crate::link::{self, parse_module, run_link02, PAD_OBJECT, SIZE_OFFSET, STORED_OFFSET};

/// The segment byte of a program's image header.
pub const PROG_SEG: u8 = 0xFF;
/// The entry word's offset in the image.
pub const ENTRY_OFFSET: usize = HEADER_LEN;
/// The image header's length: the segment header and the entry word.
pub const PROG_HEADER_LEN: usize = HEADER_LEN + 2;
/// The program file's magic, after the Elf/OS header.
pub const FILE_MAGIC: [u8; 2] = *b"MP";
pub const FILE_VERSION: u8 = 1;
/// A sector.
pub const SECTOR: usize = 512;
/// The default entry label.
pub const DEFAULT_ENTRY: &str = "MAIN";

/// A linked, checked program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
    /// The image from offset 0 up to its size, the stored length at +6.
    pub bytes: Vec<u8>,
    /// Offsets of the high bytes to relocate, ascending (the entry word's among them).
    pub fixups: Vec<u16>,
    /// The bytes stored in the file; the loader zero-fills the rest up to the size.
    pub stored: usize,
}

fn be16(b: &[u8], at: usize) -> u16 {
    u16::from_be_bytes([b[at], b[at + 1]])
}

/// The header module (Link/02 object text): the image header, with a reference to the
/// entry label for the entry word. Page-aligned, first, so the image starts with it.
pub fn header_object(entry: &str) -> String {
    format!(
        ".big\n.align page\n{{PRGHDR\n:0000 {:02x} {:02x} {FORMAT_VERSION:02x} {PROG_SEG:02x} 00 00 00 00 00 00\n?{entry} {ENTRY_OFFSET:04x}\n}}\n",
        MAGIC[0], MAGIC[1]
    )
}

/// The end module: last, so Link/02's size covers the program's own trailing DS.
pub const END_OBJECT: &str = ".big\n{PRGEND\n:0000 00\n}\n";

impl Program {
    pub fn size(&self) -> usize {
        self.bytes.len()
    }

    /// The entry's offset in the image.
    pub fn entry(&self) -> u16 {
        be16(&self.bytes, ENTRY_OFFSET)
    }

    /// A checked program from the linked image and its fixups (base 0).
    pub fn new(mut bytes: Vec<u8>, fixups: Vec<u16>) -> Result<Program, Vec<String>> {
        let errs = check_image(&bytes, &fixups);
        if !errs.is_empty() {
            return Err(errs);
        }
        let nonzero = bytes.iter().rposition(|&b| b != 0).map_or(0, |i| i + 1);
        let last_fixup = fixups.iter().map(|&f| f as usize + 1).max().unwrap_or(0);
        let stored = nonzero
            .max(PROG_HEADER_LEN)
            .max(last_fixup)
            .min(bytes.len());
        bytes[STORED_OFFSET..STORED_OFFSET + 2].copy_from_slice(&(stored as u16).to_be_bytes());
        Ok(Program {
            bytes,
            fixups,
            stored,
        })
    }

    /// The program file.
    pub fn file(&self) -> Vec<u8> {
        let mut out = vec![0u8; SECTOR];
        out[2..4].copy_from_slice(&(self.size() as u16).to_be_bytes());
        out[4..6].copy_from_slice(&self.entry().to_be_bytes());
        out[6..8].copy_from_slice(&FILE_MAGIC);
        out[8] = FILE_VERSION;
        out[9..11].copy_from_slice(&(self.stored as u16).to_be_bytes());
        out.extend_from_slice(&self.bytes[..self.stored]);
        out.resize(out.len().div_ceil(SECTOR) * SECTOR, 0);
        out.extend_from_slice(&(self.fixups.len() as u16).to_be_bytes());
        for f in &self.fixups {
            out.extend_from_slice(&f.to_be_bytes());
        }
        out
    }

    /// Read a program file back.
    pub fn from_file(data: &[u8]) -> Result<Program, String> {
        if data.len() < SECTOR + PROG_HEADER_LEN {
            return Err(format!("{} bytes is too short for a program", data.len()));
        }
        if be16(data, 0) != 0 || data[6..8] != FILE_MAGIC || data[8] != FILE_VERSION {
            return Err("not an MT1802 program (load address 0000, \"MP\", version 1)".into());
        }
        let (size, start, stored) = (
            be16(data, 2) as usize,
            be16(data, 4),
            be16(data, 9) as usize,
        );
        let image_sectors = stored.div_ceil(SECTOR);
        let fix_at = SECTOR * (1 + image_sectors);
        if stored < PROG_HEADER_LEN || stored > size || data.len() < fix_at + 2 {
            return Err(format!(
                "stored length {stored:04X}h, size {size:04X}h and {} bytes do not fit",
                data.len()
            ));
        }
        let n = be16(data, fix_at) as usize;
        if data.len() != fix_at + 2 + 2 * n {
            return Err(format!(
                "{n} fixups at {fix_at:04X}h make {} bytes, not {}",
                fix_at + 2 + 2 * n,
                data.len()
            ));
        }
        let fixups: Vec<u16> = (0..n).map(|i| be16(data, fix_at + 2 + 2 * i)).collect();
        let mut bytes = data[SECTOR..SECTOR + stored].to_vec();
        bytes.resize(size, 0);
        let errs = check_image(&bytes, &fixups);
        if !errs.is_empty() {
            return Err(errs.join("; "));
        }
        let p = Program {
            bytes,
            fixups,
            stored,
        };
        if be16(&p.bytes, STORED_OFFSET) as usize != stored || p.entry() != start {
            return Err("the image header and the file header disagree".into());
        }
        Ok(p)
    }
}

/// Check a program image (base 0): the header, the size field, the entry inside the
/// code, and the fixups inside the image, ascending, the entry word's high byte among
/// them. Returns every problem found.
pub fn check_image(image: &[u8], fixups: &[u16]) -> Vec<String> {
    let mut errs = Vec::new();
    let size = image.len();
    if size < PROG_HEADER_LEN {
        errs.push(format!(
            "the image is {size} bytes, shorter than its header"
        ));
        return errs;
    }
    if size > link::WINDOW_LEN {
        errs.push(format!(
            "the image is {size:04X}h bytes, more than the 8000h window"
        ));
    }
    if image[..2] != MAGIC || image[2] != FORMAT_VERSION || image[3] != PROG_SEG {
        errs.push("the image does not start with the program header".into());
    }
    if be16(image, SIZE_OFFSET) as usize != size {
        errs.push("the size field does not match the image".into());
    }
    let entry = be16(image, ENTRY_OFFSET) as usize;
    if entry < PROG_HEADER_LEN || entry >= size {
        errs.push(format!(
            "the entry is {entry:04X}h, outside the program's code ({PROG_HEADER_LEN:04X}h-{:04X}h)",
            size - 1
        ));
    }
    if fixups.binary_search(&(ENTRY_OFFSET as u16)).is_err() {
        errs.push("the entry word is not relocated".into());
    }
    let mut last = None;
    for &f in fixups {
        let f = f as usize;
        if f >= size || (SIZE_OFFSET..SIZE_OFFSET + 4).contains(&f) {
            errs.push(format!(
                "fixup {f:04X}h is outside the image or on the size fields"
            ));
        }
        if last.is_some_and(|l| l >= f) {
            errs.push(format!("fixup {f:04X}h is out of order or listed twice"));
        }
        last = Some(f);
    }
    errs
}

/// Link a program from `objects` (in order, after the header module and before the end
/// module, both written into `build`), entered at the label `entry`, and check it by a
/// second link one page higher.
pub fn link_program(
    objects: &[PathBuf],
    entry: &str,
    build: &Path,
    link02: &Path,
) -> Result<Program, Vec<String>> {
    let missing: Vec<String> = objects
        .iter()
        .filter(|o| !o.is_file())
        .map(|o| format!("{} does not exist", o.display()))
        .collect();
    if !missing.is_empty() {
        return Err(missing);
    }
    let write = |name: &str, text: &str| -> Result<PathBuf, Vec<String>> {
        let p = build.join(name);
        std::fs::write(&p, text).map_err(|e| vec![format!("{}: {e}", p.display())])?;
        Ok(p)
    };
    let hdr = write("PRGHDR.obj", &header_object(entry))?;
    let end = write("PRGEND.obj", END_OBJECT)?;
    let pad = write("PAD_PAGE.obj", PAD_OBJECT)?;
    let mut all = vec![hdr];
    all.extend(objects.iter().cloned());
    all.push(end);
    let data = run_link02(
        link02,
        &["-b", "-m", "-be", "-r"],
        &build.join("PRG.m.bin"),
        &all,
    )
    .map_err(|m| vec![m])?;
    let (bytes, fixups) = parse_module(&data).map_err(|m| vec![m])?;
    let mut padded = vec![pad];
    padded.extend(all);
    let shifted = run_link02(
        link02,
        &["-b", "-be", "-r"],
        &build.join("PRG.chk.bin"),
        &padded,
    )
    .map_err(|m| vec![m])?;
    let shifted = shifted.get(1..).unwrap_or_default();
    let mut errs = check_image(&bytes, &fixups);
    if errs.is_empty() {
        link::check_shift(&bytes, &fixups, shifted, &mut errs);
    }
    if !errs.is_empty() {
        return Err(errs);
    }
    Program::new(bytes, fixups)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A program at base 0: the header (entry 000A), code that loads the address 000E
    /// (F8 00 .. F8 0E), a byte of data, trailing zeros.
    fn image() -> (Vec<u8>, Vec<u16>) {
        let mut b = vec![b'S', b'G', 1, 0xFF, 0, 0, 0, 0, 0x00, 0x0A];
        b.extend([0xF8, 0x00, 0xF8, 0x0E, 0x42, 0, 0, 0]);
        let size = b.len() as u16;
        b[4..6].copy_from_slice(&size.to_be_bytes());
        (b, vec![0x0008, 0x000B])
    }

    #[test]
    fn a_program_file_holds_its_header_image_and_fixups() {
        let (b, f) = image();
        let p = Program::new(b, f).unwrap();
        assert_eq!((p.stored, p.entry(), p.size()), (15, 0x0A, 18));
        let file = p.file();
        assert_eq!(&file[..11], [0, 0, 0, 18, 0, 0x0A, b'M', b'P', 1, 0, 15]);
        assert_eq!(&file[512..527], &p.bytes[..15]);
        assert_eq!(file.len(), 1024 + 2 + 4, "the fixups at the next sector");
        assert_eq!(&file[1024..], [0, 2, 0, 8, 0, 0x0B]);
        assert_eq!(Program::from_file(&file).unwrap(), p);
        assert!(Program::from_file(&file[..file.len() - 1]).is_err());
        let mut elf = file.clone();
        elf[1] = 0x20; // an Elf/OS program loaded at 0020: not ours
        assert!(Program::from_file(&elf).is_err());
    }

    #[test]
    fn the_header_entry_and_fixups_are_checked() {
        let (mut b, f) = image();
        b[3] = 1;
        b[9] = 0x40;
        let e = check_image(&b, &f);
        for want in ["program header", "the entry is 0040h"] {
            assert!(e.iter().any(|m| m.contains(want)), "{want:?} in {e:?}");
        }
        let (b, _) = image();
        let e = check_image(&b, &[0x000B, 0x0005]);
        for want in ["not relocated", "fixup 0005h", "out of order"] {
            assert!(e.iter().any(|m| m.contains(want)), "{want:?} in {e:?}");
        }
    }

    #[test]
    fn the_header_module_refers_to_the_entry() {
        let h = header_object("MAIN");
        assert!(
            h.contains(":0000 53 47 01 ff 00 00 00 00 00 00\n?MAIN 0008\n"),
            "{h}"
        );
    }
}
