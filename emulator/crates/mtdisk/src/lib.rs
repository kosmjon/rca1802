//! `mtdisk`: builds MT1802 program disks (`.kiro/specs/mt1802-enhancements/design.md`,
//! stage 3).
//!
//! - [`def`]: SYSTEM.DEF, the one definition of a disk's segments and functions.
//! - [`lock`]: SYSTEM.LOCK, the record of published function numbers.
//! - [`gen`]: the generated files: FARDEFS.INC, and each segment's header and end
//!   modules (`FT_<seg>.m18`, `END_<seg>.m18`).
//! - [`link`]: a segment's image and fixups, linked and checked with Link/02.
//! - [`image`]: the program disk (boot sector, catalog, system image, segments), the
//!   minimum-configuration check, and reading a disk back.
//! - [`elfs`]: the Elf/OS 4 file system as Mini/DOS writes it (the MT1802 kernel's
//!   disks), read-only for now.
//! - [`prog`]: an MT1802 program file (the kernel's `o_exec`) from Link/02 objects.

pub mod def;
pub mod elfs;
pub mod elfs_write;
pub mod gen;
pub mod image;
pub mod link;
pub mod lock;
pub mod prog;

pub use def::{parse, DefError, Function, Load, Segment, SystemDef};
