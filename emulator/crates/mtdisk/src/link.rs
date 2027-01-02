//! `mtdisk link`: a segment image from its objects (design.md stages 0, 2 and 3).
//!
//! Link/02 links `FT_<seg>.obj`, the segment's objects in order, and `END_<seg>.obj`
//! twice:
//!
//! 1. **The image**, `-b -m`: the binary from address 0, its size at offset 4, and
//!    Link/02's fixup table (the offset of every high byte of an address).
//! 2. **The check**, `-b`, after a pad module (`ORG 0x00FF`, `DB 0`) so every PROC
//!    lands one page higher. Without the pad byte, the two binaries must be the same
//!    length, and the bytes that differ must be exactly the fixups, each by 1 (the size
//!    field aside: only `-m` writes it). Anything else would not relocate by adding
//!    the base page.
//!
//! The stored length (the image without its trailing zeros, design.md stage 2) goes in
//! the header at +6. The `.seg` file is the stored bytes, then the number of fixups and
//! the fixups, all big-endian.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::def::{DefError, Segment, SystemDef};
use crate::gen::{end_name, ft_name, FORMAT_VERSION, HEADER_LEN, MAGIC};

/// The offset of the size field Link/02 `-m` writes.
pub const SIZE_OFFSET: usize = 4;
/// The offset of the stored length, which `mtdisk` writes after the check.
pub const STORED_OFFSET: usize = 6;
/// The window a segment is loaded into: 8000-FFFF.
pub const WINDOW_LEN: usize = 0x8000;

/// The pad module for the check link: one byte at 00FF, so the PROCs start at 0100.
pub const PAD_OBJECT: &str = ".big\n:00ff 00\n";

/// A linked, checked segment image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    /// The image from offset 0 up to its size (Link/02's size field).
    pub bytes: Vec<u8>,
    /// Offsets of the high bytes to relocate, ascending.
    pub fixups: Vec<u16>,
    /// The bytes stored on the disk; the loader zero-fills the rest up to the size.
    pub stored: usize,
}

impl Image {
    pub fn size(&self) -> usize {
        self.bytes.len()
    }

    /// The `.seg` file: the stored bytes (the header's +6 holds their count), the
    /// number of fixups, the fixups.
    pub fn seg_file(&self) -> Vec<u8> {
        let mut out = self.bytes[..self.stored].to_vec();
        out.extend_from_slice(&(self.fixups.len() as u16).to_be_bytes());
        for f in &self.fixups {
            out.extend_from_slice(&f.to_be_bytes());
        }
        out
    }

    /// Read a `.seg` file back (the size and stored length come from the header).
    pub fn from_seg_file(data: &[u8]) -> Result<Image, String> {
        let len = data.len();
        if len < HEADER_LEN + 4 {
            return Err(format!("{len} bytes is too short for a segment file"));
        }
        let size = be16(data, SIZE_OFFSET) as usize;
        let stored = be16(data, STORED_OFFSET) as usize;
        if stored < HEADER_LEN + 2 || stored > size || stored + 2 > len {
            return Err(format!(
                "the header's stored length {stored:04X}h does not fit size {size:04X}h and {len} bytes"
            ));
        }
        let n = be16(data, stored) as usize;
        if stored + 2 + 2 * n != len {
            return Err(format!(
                "{stored:04X}h stored bytes and {n} fixups make {}, not {len} bytes",
                stored + 2 + 2 * n
            ));
        }
        let fixups = (0..n).map(|i| be16(data, stored + 2 + 2 * i)).collect();
        let mut bytes = data[..stored].to_vec();
        bytes.resize(size, 0);
        Ok(Image {
            bytes,
            fixups,
            stored,
        })
    }
}

fn be16(b: &[u8], at: usize) -> u16 {
    u16::from_be_bytes([b[at], b[at + 1]])
}

/// Split Link/02's `-m` output: the image (its size from offset 4) and the fixups.
pub fn parse_module(data: &[u8]) -> Result<(Vec<u8>, Vec<u16>), String> {
    if data.len() < SIZE_OFFSET + 2 {
        return Err(format!(
            "the -m output is {} bytes: no size field",
            data.len()
        ));
    }
    let size = be16(data, SIZE_OFFSET) as usize;
    if data.len() < size + 2 {
        return Err(format!(
            "the -m output is {} bytes, too short for size {size:04X}h and a fixup count",
            data.len()
        ));
    }
    let n = be16(data, size) as usize;
    if data.len() != size + 2 + 2 * n {
        return Err(format!(
            "the -m output is {} bytes, but size {size:04X}h and {n} fixups make {}",
            data.len(),
            size + 2 + 2 * n
        ));
    }
    // Link/02 lists them in the order it resolved them; keep them ascending.
    let mut fixups: Vec<u16> = (0..n).map(|i| be16(data, size + 2 + 2 * i)).collect();
    fixups.sort_unstable();
    Ok((data[..size].to_vec(), fixups))
}

/// The bytes the disk must hold: the image without its trailing zeros, but never less
/// than the header and table, nor short of the last fixup.
pub fn stored_length(image: &[u8], fixups: &[u16]) -> usize {
    let nonzero = image.iter().rposition(|&b| b != 0).map_or(0, |i| i + 1);
    let table_end = image
        .get(HEADER_LEN + 1)
        .map_or(image.len(), |&n| HEADER_LEN + 2 + 2 * n as usize);
    let last_fixup = fixups.iter().map(|&f| f as usize + 1).max().unwrap_or(0);
    nonzero.max(table_end).max(last_fixup).min(image.len())
}

/// Check an image against its segment and against the check link (`shifted`: the
/// one-page-higher binary without its pad byte). Returns every problem found.
pub fn verify(seg: &Segment, image: &[u8], fixups: &[u16], shifted: &[u8]) -> Vec<String> {
    let names: Vec<Option<String>> = seg
        .slots
        .iter()
        .map(|f| f.as_ref().map(|f| f.name.clone()))
        .collect();
    let mut errs = check_image(seg.number, &names, image, fixups);
    let size = image.len();
    if size < HEADER_LEN + 2 + 2 * names.len() {
        return errs;
    }
    check_shift(image, fixups, shifted, &mut errs);
    errs
}

/// Check an image on its own: the header (magic, version, `number`, size), the table
/// (`slots`: each slot's function name, `None` for a retired one), the entries inside
/// the image, and the fixups inside it, ascending. Returns every problem found.
pub fn check_image(
    number: u8,
    slots: &[Option<String>],
    image: &[u8],
    fixups: &[u16],
) -> Vec<String> {
    let mut errs = Vec::new();
    let size = image.len();
    let table_end = HEADER_LEN + 2 + 2 * slots.len();
    if size < table_end {
        errs.push(format!(
            "the image is {size} bytes, shorter than its header and table"
        ));
        return errs;
    }
    if size > WINDOW_LEN {
        errs.push(format!(
            "the image is {size:04X}h bytes, more than the 8000h window"
        ));
    }
    let ft = format!("FT_ module of segment {number:02X}h");
    if image[..2] != MAGIC || image[2] != FORMAT_VERSION {
        errs.push(format!(
            "the image does not start with the header: link the {ft} first"
        ));
    }
    if image[3] != number {
        errs.push(format!(
            "the header's segment number is {:02X}h, not {number:02X}h",
            image[3]
        ));
    }
    if image[HEADER_LEN] != 0 || image[HEADER_LEN + 1] as usize != slots.len() {
        errs.push(format!(
            "the table has bank {:02X}h and {} slots; want bank 0 and {} (is the {ft} stale?)",
            image[HEADER_LEN],
            image[HEADER_LEN + 1],
            slots.len()
        ));
    }
    if image[SIZE_OFFSET..SIZE_OFFSET + 2] != (size as u16).to_be_bytes() {
        errs.push("the size field does not match the image".into());
    }
    // The table's entries: live ones inside the image, retired ones 0.
    for (i, f) in slots.iter().enumerate() {
        let at = HEADER_LEN + 2 + 2 * i;
        let entry = be16(image, at) as usize;
        match f {
            Some(f) if entry < table_end || entry >= size => errs.push(format!(
                "{f}'s entry is {entry:04X}h, outside the segment's code ({table_end:04X}h-{:04X}h)",
                size - 1
            )),
            None if entry != 0 => errs.push(format!("retired slot {i} holds {entry:04X}h, not 0")),
            _ => {}
        }
    }
    // The fixups.
    let mut last = None;
    for &f in fixups {
        let f = f as usize;
        if f >= size || (SIZE_OFFSET..SIZE_OFFSET + 2).contains(&f) {
            errs.push(format!(
                "fixup {f:04X}h is outside the image or on the size field"
            ));
        }
        if last.is_some_and(|l| l >= f) {
            errs.push(format!("fixup {f:04X}h is out of order or listed twice"));
        }
        last = Some(f);
    }
    errs
}

/// The check link: `shifted` is the image linked one page higher. The same length, and
/// only the fixups differ, each by 1 (the size field aside).
pub(crate) fn check_shift(image: &[u8], fixups: &[u16], shifted: &[u8], errs: &mut Vec<String>) {
    let size = image.len();
    if shifted.len() != size {
        errs.push(format!(
            "linked one page higher the image is {:04X}h bytes, not {size:04X}h: its layout depends on the base",
            shifted.len()
        ));
        return;
    }
    let mut bad = 0;
    for i in (0..size).filter(|i| !(SIZE_OFFSET..SIZE_OFFSET + 2).contains(i)) {
        let fixed = fixups.binary_search(&(i as u16)).is_ok();
        let want = if fixed {
            image[i].wrapping_add(1)
        } else {
            image[i]
        };
        if shifted[i] == want {
            continue;
        }
        bad += 1;
        if bad > 10 {
            continue;
        }
        errs.push(if fixed {
            format!(
                "offset {i:04X}h is a fixup but went from {:02X}h to {:02X}h one page higher, not +1",
                image[i], shifted[i]
            )
        } else {
            format!(
                "offset {i:04X}h went from {:02X}h to {:02X}h one page higher but is not a fixup: \
                 a value computed from an address (a difference, or an address split other \
                 than into its high and low bytes) does not relocate",
                image[i], shifted[i]
            )
        });
    }
    if bad > 10 {
        errs.push(format!("... {} more differing bytes", bad - 10));
    }
}

/// The Link/02 to run: SYSTEM.DEF's `link02`, else `$LINK02`, else `link02` on the
/// PATH, else `c:\tools\link02.exe`.
pub fn find_link02(def: &SystemDef) -> PathBuf {
    if let Some(p) = &def.link02 {
        return def.resolve(p);
    }
    find_link02_default()
}

/// The Link/02 to run without a definition: `$LINK02`, else `link02` on the PATH, else
/// `c:\tools\link02.exe`.
pub fn find_link02_default() -> PathBuf {
    if let Some(p) = std::env::var_os("LINK02") {
        return PathBuf::from(p);
    }
    let exe = if cfg!(windows) {
        "link02.exe"
    } else {
        "link02"
    };
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            let c = dir.join(exe);
            if c.is_file() {
                return c;
            }
        }
    }
    PathBuf::from(r"c:\tools\link02.exe")
}

/// Run Link/02 with `flags` on `objects`, writing `out`; returns the binary.
pub(crate) fn run_link02(
    link02: &Path,
    flags: &[&str],
    out: &Path,
    objects: &[PathBuf],
) -> Result<Vec<u8>, String> {
    let _ = std::fs::remove_file(out);
    let result = Command::new(link02)
        .args(flags)
        .arg("-o")
        .arg(out)
        .args(objects)
        .output();
    let _ = std::fs::remove_file(out.with_extension("lkb"));
    let output = result.map_err(|e| format!("can't run {}: {e}", link02.display()))?;
    let text = String::from_utf8_lossy(&output.stdout);
    let problems: Vec<&str> = text
        .lines()
        .filter(|l| l.contains("rror") || l.contains("arning") || l.contains("not found"))
        .collect();
    if !output.status.success() || !problems.is_empty() {
        let mut msg = format!("{} {} failed", link02.display(), flags.join(" "));
        for p in if problems.is_empty() {
            text.lines().collect()
        } else {
            problems
        } {
            msg.push_str("\n    ");
            msg.push_str(p.trim());
        }
        return Err(msg);
    }
    std::fs::read(out).map_err(|e| format!("{}: {e}", out.display()))
}

/// Link one present segment. `build` holds FT_<seg>.obj and END_<seg>.obj and gets the
/// pad module and the two binaries.
pub fn link_segment(
    def: &SystemDef,
    seg: &Segment,
    build: &Path,
    link02: &Path,
) -> Result<Image, Vec<DefError>> {
    let err = |m: String| DefError {
        file: def.file.clone(),
        line: seg.line,
        message: format!("segment {}: {m}", seg.name),
    };
    let mut objects = vec![build.join(format!("{}.obj", ft_name(seg)))];
    objects.extend(seg.objects.iter().map(|o| def.resolve(o)));
    objects.push(build.join(format!("{}.obj", end_name(seg))));
    let missing: Vec<DefError> = objects
        .iter()
        .filter(|o| !o.is_file())
        .map(|o| err(format!("{} does not exist", o.display())))
        .collect();
    if !missing.is_empty() {
        return Err(missing);
    }
    let pad = build.join("PAD_PAGE.obj");
    std::fs::write(&pad, PAD_OBJECT).map_err(|e| vec![err(format!("{}: {e}", pad.display()))])?;
    let module = build.join(format!("{}.m.bin", seg.name));
    let data = run_link02(link02, &["-b", "-m", "-be", "-r"], &module, &objects)
        .map_err(|m| vec![err(m)])?;
    let (bytes, fixups) = parse_module(&data).map_err(|m| vec![err(m)])?;
    let mut padded = vec![pad];
    padded.extend(objects);
    let check = build.join(format!("{}.chk.bin", seg.name));
    let shifted =
        run_link02(link02, &["-b", "-be", "-r"], &check, &padded).map_err(|m| vec![err(m)])?;
    let shifted = shifted.get(1..).unwrap_or_default();
    let problems = verify(seg, &bytes, &fixups, shifted);
    if !problems.is_empty() {
        return Err(problems.into_iter().map(err).collect());
    }
    Ok(finish(bytes, fixups))
}

/// A checked image with its stored length, written into the header at +6.
pub fn finish(mut bytes: Vec<u8>, fixups: Vec<u16>) -> Image {
    let stored = stored_length(&bytes, &fixups);
    bytes[STORED_OFFSET..STORED_OFFSET + 2].copy_from_slice(&(stored as u16).to_be_bytes());
    Image {
        bytes,
        fixups,
        stored,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::def;

    fn seg() -> Segment {
        def::parse(
            "D",
            "segment 01h MENU\n  objects m.obj\n  functions MN_A -\n",
        )
        .unwrap()
        .segments
        .remove(0)
    }

    /// A good image at base 0: header, table (MN_A at 000E, retired slot), code that
    /// loads the address 0010 (F8 00 B? .. as bytes 00 10), then trailing zeros.
    fn image() -> (Vec<u8>, Vec<u16>) {
        let mut b = vec![b'S', b'G', 1, 1, 0, 0, 0, 0, 0, 2, 0x00, 0x0E, 0, 0];
        b.extend([0xC0, 0x00, 0x10, 0xD5, 0, 0, 0, 0]);
        let size = b.len() as u16;
        b[4..6].copy_from_slice(&size.to_be_bytes());
        (b, vec![0x000A, 0x000F])
    }

    fn shifted(b: &[u8], fixups: &[u16]) -> Vec<u8> {
        let mut s = b.to_vec();
        s[4] = 0;
        s[5] = 0;
        for &f in fixups {
            s[f as usize] += 1;
        }
        s
    }

    #[test]
    fn a_good_image_passes_and_strips_its_zeros() {
        let (b, f) = image();
        assert_eq!(
            verify(&seg(), &b, &f, &shifted(&b, &f)),
            Vec::<String>::new()
        );
        assert_eq!(stored_length(&b, &f), 18);
        let img = finish(b, f);
        assert_eq!(
            (img.stored, &img.bytes[6..8]),
            (18, &[0, 18][..]),
            "+6 holds it"
        );
        let file = img.seg_file();
        assert_eq!(file.len(), 18 + 2 + 4);
        assert_eq!(&file[18..], [0, 2, 0, 0x0A, 0, 0x0F]);
        assert_eq!(Image::from_seg_file(&file).unwrap(), img);
        assert!(Image::from_seg_file(&file[..file.len() - 1]).is_err());
    }

    #[test]
    fn the_last_fixup_is_always_stored() {
        let (mut b, mut f) = image();
        // An address 0000 at the end (a pointer to the header): both bytes zero.
        b[18] = 0;
        b[19] = 0;
        f.push(18);
        assert_eq!(stored_length(&b, &f), 19);
    }

    #[test]
    fn a_computed_difference_is_refused() {
        let (b, f) = image();
        let mut s = shifted(&b, &f);
        s[18] = 1; // an address-derived byte Link/02 didn't list
        let e = verify(&seg(), &b, &f, &s);
        assert!(
            e.iter()
                .any(|m| m.contains("offset 0012h") && m.contains("is not a fixup")),
            "{e:?}"
        );
        let mut s = shifted(&b, &f);
        s[15] += 1; // a fixup that moved by 2
        let e = verify(&seg(), &b, &f, &s);
        assert!(
            e.iter().any(|m| m.contains("offset 000Fh is a fixup")),
            "{e:?}"
        );
        let e = verify(&seg(), &b, &f, &s[..10]);
        assert!(
            e.iter().any(|m| m.contains("layout depends on the base")),
            "{e:?}"
        );
    }

    #[test]
    fn the_header_and_table_are_checked() {
        let (mut b, f) = image();
        b[0] = 0;
        b[3] = 2;
        b[9] = 3;
        let e = verify(&seg(), &b, &f, &shifted(&b, &f));
        for want in [
            "link the FT_ module of segment 01h first",
            "segment number is 02h",
            "3 slots; want bank 0 and 2",
        ] {
            assert!(e.iter().any(|m| m.contains(want)), "{want:?} in {e:?}");
        }
        let (mut b, f) = image();
        b[11] = 0x40; // MN_A outside the image
        b[13] = 1; // the retired slot not 0
        let e = verify(&seg(), &b, &f, &shifted(&b, &f));
        assert!(
            e.iter().any(|m| m.contains("MN_A's entry is 0040h")),
            "{e:?}"
        );
        assert!(
            e.iter().any(|m| m.contains("retired slot 1 holds 0001h")),
            "{e:?}"
        );
    }

    #[test]
    fn the_module_format_splits() {
        let (b, f) = image();
        let mut data = b.clone();
        data.extend([0, 2, 0, 0x0A, 0, 0x0F]);
        assert_eq!(parse_module(&data).unwrap(), (b, f));
        assert!(parse_module(&data[..data.len() - 1]).is_err());
    }
}
