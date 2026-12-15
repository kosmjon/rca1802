//! Unit tests for CDP1802 subroutines.
//!
//! A test file (`.t1802`) names the modules to test, says how the routines they
//! call are mocked, and lists cases. Each case runs on the bare CPU with a
//! typical environment: P = R3, X = R2 = the stack, R4/R5 the SCRT call and
//! return routines, the routine entered by an SCRT call. See `README.md` in this
//! crate for the language; the Rust side is [`Runner`] and [`Ctx`].
//!
//! ```no_run
//! fn main() -> std::process::ExitCode {
//!     let mut t = test1802::Runner::new();
//!     t.hook("scmpc", |cx| {
//!         let c = cx.d();
//!         cx.emit("out", c);
//!         Ok(())
//!     });
//!     t.main()
//! }
//! ```

mod build;
mod eval;
mod lang;
mod rig;
mod run;

pub use build::Tools;
pub use eval::Val;
pub use rig::Ctx;
pub use run::{Options, Report, Runner};
