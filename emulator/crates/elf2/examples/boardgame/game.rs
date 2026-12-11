//! What the harness needs to know about a game: its build, its memory map,
//! the symbols of its turn loop, and a reference implementation of its rules
//! (written independently of the 1802 code, to check it).

use crate::harness::H;
use std::collections::HashSet;

/// A move as the UI lists it: from, to (0-63 UI squares) and the game's
/// extra byte (checkers: the jumped square or FF).
pub type Mv = (u8, u8, u8);

/// Where things are in RAM, for the checks after a run.
pub struct MemMap {
    pub ram_size: u32,
    /// The stack area (low, high inclusive); filled with a marker at start.
    pub stack: (u16, u16),
    /// Areas nothing may write (filled with a marker, checked at the end).
    pub free: Vec<(u16, u16)>,
}

/// Symbol names the harness stops at. A `key.NAME` form names a local label
/// of one listing (see `Game::listings`).
pub struct TurnSyms {
    /// The keypad and keyboard input loops of the player's turn.
    pub wait_keypad: &'static str,
    pub wait_keyboard: &'static str,
    /// Entry of the player's whole turn (a scenario position is poked here).
    pub player_turn: &'static str,
    /// Entry and return of the CPU's turn (D = 1 at the return if it moved).
    pub cpu_turn: &'static str,
    pub cpu_return: &'static str,
    /// The game's end paths: (result name, label).
    pub ends: Vec<(&'static str, &'static str)>,
}

pub trait Game {
    fn name(&self) -> &'static str;
    /// Build folder relative to the emulator folder.
    fn build_dir(&self) -> &'static str;
    fn hex(&self) -> &'static str;
    fn sym_file(&self) -> &'static str;
    /// (key, listing file, PROC name) for the modules with local labels used.
    fn listings(&self) -> Vec<(&'static str, &'static str, &'static str)>;
    fn mem(&self) -> MemMap;
    fn turn_syms(&self) -> TurnSyms;
    /// Code regions for the profiler: (name, symbol of its start).
    fn regions(&self) -> Vec<(&'static str, &'static str)>;
    /// Re-arm tick sites for the profiler: symbol names.
    fn tick_sites(&self) -> Vec<&'static str>;

    // ---- State of the running game, read from memory
    fn board(&self, h: &H) -> Vec<u8>;
    fn ui_moves(&self, h: &H) -> Vec<Mv>;
    /// The square the player must continue from (a multi-step move), if any.
    fn forced(&self, h: &H) -> Option<u8>;
    /// The square the UI has locked as the only piece to move, if any.
    fn locked(&self, h: &H) -> Option<u8>;
    /// The cursor square (FF = none).
    fn cursor(&self, h: &H) -> u8;

    // ---- Reference rules
    fn player_moves(&self, board: &[u8], forced: Option<u8>) -> Vec<Mv>;
    fn apply(&self, board: &[u8], mv: Mv) -> Vec<u8>;
    /// Every position the CPU's whole turn can lead to.
    fn cpu_outcomes(&self, board: &[u8]) -> HashSet<Vec<u8>>;
    /// A move the harness player prefers (doesn't hand the CPU a capture).
    fn safe(&self, board: &[u8], mv: Mv) -> bool;
    /// The player's pieces (for picking a wrong one on purpose).
    fn own_pieces(&self, board: &[u8]) -> Vec<u8>;

    // ---- How the player names a square
    fn kb_keys(&self, sq: u8) -> [u8; 2];
    fn kp_digits(&self, sq: u8) -> [u8; 2];

    /// A position to start game `n` from (poked at the player's first turn),
    /// with a description. Game 1 is always the normal start.
    fn scenario(&self, n: u32) -> Option<(&'static str, Vec<u8>)>;
    /// Address of the board in memory, for the scenario poke.
    fn board_addr(&self, h: &H) -> u16;
}
