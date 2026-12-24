//! Debug Adapter Protocol session for the Elf II emulator.
//!
//! This crate has no file, clock or thread access, so it builds for both the
//! native adapter (`dap1802`) and WebAssembly. The host reads files, builds the
//! `Machine`, gives the session cycle budgets, and relays its messages.

mod session;
pub mod sourcemap;

pub use session::{b64_decode, b64_encode, json_addr, BankImage, Host, Launch, Program, Session};
pub use sourcemap::{lexical_norm, path_key};
