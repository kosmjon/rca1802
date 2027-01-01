//! `mtdisk`: builds MT1802 program disks (`.kiro/specs/mt1802-enhancements/design.md`,
//! stage 3).
//!
//! - [`def`]: SYSTEM.DEF, the one definition of a disk's segments and functions.
//! - [`lock`]: SYSTEM.LOCK, the record of published function numbers.
//! - [`gen`]: the generated files: FARDEFS.INC, and each segment's header and end
//!   modules (`FT_<seg>.m18`, `END_<seg>.m18`).
//!
//! Segment images, the catalog and the CF image come in later stages.

pub mod def;
pub mod gen;
pub mod lock;

pub use def::{parse, DefError, Function, Load, Segment, SystemDef};
