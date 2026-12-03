//! VID-1 video display terminal: the screen end of the serial link (requirement 8).
//!
//! The VID-1 has its own UART and 1 KB of screen RAM. Characters received on its
//! serial input are drawn at the cursor; a few control codes move the cursor, scroll
//! or clear the screen. It is full duplex with no local echo: a key typed on the
//! keyboard goes out on the serial line and appears here only if the Elf II sends it
//! back.
//!
//! Behaviour that is not documented (marked [verify]): the cursor wraps to the next
//! line as soon as the last column is written; BS and cursor-left stop at the first
//! column; the codes for cursor up/down/right/home and erase-to-end are not bound
//! until the configuration lists them.

use crate::config::{Vid1Action, Vid1Config};

/// Lines on the screen.
pub const ROWS: usize = 16;

/// Escape-sequence parser state, used only when `ansi` is enabled.
#[derive(Debug, Clone, PartialEq, Eq)]
enum EscState {
    /// Normal text; no escape in progress.
    Ground,
    /// Saw `ESC`; waiting for `[` (CSI introducer) or another byte.
    Esc,
    /// Inside a CSI sequence `ESC [`; accumulating parameter text until a
    /// final letter (`@`-`~`) ends it. `params` holds the raw digits/`;`.
    Csi { params: String },
}

pub struct Vid1Terminal {
    cols: usize,
    pub(crate) cells: Vec<u8>,
    pub(crate) row: usize,
    pub(crate) col: usize,
    /// Action for each 7-bit code.
    actions: [Option<Vid1Action>; 128],
    /// Honor ANSI/VT100 CSI escape sequences (practical subset).
    ansi: bool,
    /// Escape-sequence parser state (always `Ground` when `ansi` is off).
    esc: EscState,
    /// Saved cursor (row, col) for `ESC[s` / `ESC[u`.
    saved: (usize, usize),
}

impl Vid1Terminal {
    pub fn new(cfg: &Vid1Config) -> Self {
        let mut actions = [None; 128];
        for c in &cfg.codes {
            actions[(c.code & 0x7F) as usize] = Some(c.action);
        }
        let cols = cfg.columns as usize;
        Vid1Terminal {
            cols,
            cells: vec![b' '; ROWS * cols],
            row: 0,
            col: 0,
            actions,
            ansi: cfg.ansi,
            esc: EscState::Ground,
            saved: (0, 0),
        }
    }

    /// Characters per line (32 or 64).
    pub fn columns(&self) -> usize {
        self.cols
    }

    /// Screen contents, `ROWS` lines of `columns()` characters, row by row.
    pub fn screen(&self) -> &[u8] {
        &self.cells
    }

    /// One line of the screen.
    pub fn line(&self, row: usize) -> &[u8] {
        &self.cells[row * self.cols..(row + 1) * self.cols]
    }

    /// Cursor position as (row, column), both from 0.
    pub fn cursor(&self) -> (usize, usize) {
        (self.row, self.col)
    }

    /// Process one received character. Bit 7 is ignored (7-bit ASCII).
    pub fn put(&mut self, byte: u8) {
        let c = byte & 0x7F;
        // ANSI mode runs a small CSI parser; when off (or in `Ground` with a
        // byte that doesn't start an escape), behaviour is exactly as before.
        if self.ansi && self.esc != EscState::Ground {
            self.esc_byte(c);
            return;
        }
        if self.ansi && c == 0x1B {
            self.esc = EscState::Esc;
            return;
        }
        match c {
            0x20..=0x7E => self.print(c),
            _ => {
                if let Some(a) = self.actions[c as usize] {
                    self.act(a);
                }
            }
        }
    }

    /// Feed one byte to the escape-sequence parser (only reached in ANSI mode
    /// while an escape is in progress).
    fn esc_byte(&mut self, c: u8) {
        match std::mem::replace(&mut self.esc, EscState::Ground) {
            EscState::Ground => unreachable!("esc_byte only runs mid-escape"),
            EscState::Esc => {
                // Only `ESC [` (CSI) is supported; `ESC` followed by anything
                // else drops both bytes (swallow, don't print).
                if c == b'[' {
                    self.esc = EscState::Csi {
                        params: String::new(),
                    };
                }
            }
            EscState::Csi { mut params } => {
                match c {
                    // Parameter bytes: digits and `;` accumulate.
                    b'0'..=b'9' | b';' => {
                        params.push(c as char);
                        self.esc = EscState::Csi { params };
                    }
                    // A final byte (`@`-`~`) ends the sequence.
                    0x40..=0x7E => self.csi_final(c, &params),
                    // Anything else (an intermediate or a stray control byte):
                    // abandon the sequence quietly.
                    _ => {}
                }
            }
        }
    }

    /// Act on a completed CSI sequence `ESC [ <params> <final>`. Implements the
    /// practical subset; unrecognized finals are swallowed. Parameters are
    /// 1-based in the protocol; a missing/zero parameter defaults to 1.
    fn csi_final(&mut self, final_byte: u8, params: &str) {
        // Split the parameter string into numeric values (empty -> default).
        let nums: Vec<usize> = if params.is_empty() {
            Vec::new()
        } else {
            params.split(';').map(|p| p.parse().unwrap_or(0)).collect()
        };
        let nth = |i: usize, default: usize| -> usize {
            match nums.get(i).copied() {
                None | Some(0) => default,
                Some(v) => v,
            }
        };
        match final_byte {
            // Cursor position: `ESC[row;colH` / `ESC[row;colf` (1-based),
            // clamped to the screen. No params = home (1;1).
            b'H' | b'f' => {
                let row = nth(0, 1).min(ROWS) - 1;
                let col = nth(1, 1).min(self.cols) - 1;
                self.row = row;
                self.col = col;
            }
            // Cursor up/down/right/left by N (default 1), clamped.
            b'A' => self.row = self.row.saturating_sub(nth(0, 1)),
            b'B' => self.row = (self.row + nth(0, 1)).min(ROWS - 1),
            b'C' => self.col = (self.col + nth(0, 1)).min(self.cols - 1),
            b'D' => self.col = self.col.saturating_sub(nth(0, 1)),
            // Erase in display: 0 = cursor..end (default), 1 = start..cursor,
            // 2 = whole screen.
            b'J' => {
                let here = self.row * self.cols + self.col;
                match nums.first().copied().unwrap_or(0) {
                    1 => self.cells[..=here].fill(b' '),
                    2 => self.erase(0),
                    _ => self.erase(here),
                }
            }
            // Erase in line: 0 = cursor..eol (default), 1 = bol..cursor, 2 = line.
            b'K' => {
                let line = self.row * self.cols;
                let here = line + self.col;
                let eol = line + self.cols;
                match nums.first().copied().unwrap_or(0) {
                    1 => self.cells[line..=here].fill(b' '),
                    2 => self.cells[line..eol].fill(b' '),
                    _ => self.cells[here..eol].fill(b' '),
                }
            }
            // Save / restore cursor.
            b's' => self.saved = (self.row, self.col),
            b'u' => {
                self.row = self.saved.0.min(ROWS - 1);
                self.col = self.saved.1.min(self.cols - 1);
            }
            // Anything else in the subset-not-supported: swallowed.
            _ => {}
        }
    }

    fn print(&mut self, c: u8) {
        self.cells[self.row * self.cols + self.col] = c;
        self.col += 1;
        if self.col == self.cols {
            self.col = 0;
            self.line_feed();
        }
    }

    fn line_feed(&mut self) {
        if self.row + 1 == ROWS {
            self.cells.copy_within(self.cols.., 0);
            let last = (ROWS - 1) * self.cols;
            self.cells[last..].fill(b' ');
        } else {
            self.row += 1;
        }
    }

    fn erase(&mut self, from: usize) {
        self.cells[from..].fill(b' ');
    }

    fn act(&mut self, a: Vid1Action) {
        let here = self.row * self.cols + self.col;
        match a {
            Vid1Action::CursorLeft => self.col = self.col.saturating_sub(1),
            Vid1Action::CursorRight => self.col = (self.col + 1).min(self.cols - 1),
            Vid1Action::CursorUp => self.row = self.row.saturating_sub(1),
            Vid1Action::LineFeed => self.line_feed(),
            Vid1Action::CursorDown => self.row = (self.row + 1).min(ROWS - 1),
            Vid1Action::CarriageReturn => self.col = 0,
            Vid1Action::Home => {
                self.row = 0;
                self.col = 0;
            }
            Vid1Action::ClearScreen => {
                self.erase(0);
                self.row = 0;
                self.col = 0;
            }
            Vid1Action::EraseToEol => {
                let end = (self.row + 1) * self.cols;
                self.cells[here..end].fill(b' ');
            }
            Vid1Action::EraseToEos => self.erase(here),
            Vid1Action::Delete => self.cells[here] = b' ',
            Vid1Action::Rubout => {
                self.col = self.col.saturating_sub(1);
                self.cells[self.row * self.cols + self.col] = b' ';
            }
        }
    }

    /// Clear the screen and home the cursor.
    pub fn clear(&mut self) {
        self.act(Vid1Action::ClearScreen);
    }

    /// The screen as text, one string per line with trailing spaces removed.
    pub fn text(&self) -> Vec<String> {
        (0..ROWS)
            .map(|r| String::from_utf8_lossy(self.line(r)).trim_end().to_string())
            .collect()
    }
}
