//! The emulated machine, symbols from the build, and a player at the keys.

use elf2::{Config, Machine, Switch};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Machine cycles in one CDP1861 frame.
pub const FRAME: u64 = 3668;
/// Machine cycles a second at the Elf II's 1.79 MHz clock.
pub const CPS: f64 = 1789773.0 / 8.0;

/// Symbols of a linked game: the PUBLIC ones from the `.sym` file, and the
/// local labels of each listing, placed at its PROC's address.
pub struct Syms {
    global: HashMap<String, u16>,
    local: Vec<(String, HashMap<String, u16>)>,
}

impl Syms {
    /// `listings`: (key, listing file, PROC name) for each module whose local
    /// labels are wanted.
    pub fn load(build: &Path, sym_file: &str, listings: &[(&str, &str, &str)]) -> Syms {
        let mut global = HashMap::new();
        let text = std::fs::read_to_string(build.join(sym_file))
            .unwrap_or_else(|e| panic!("{}: {e}", build.join(sym_file).display()));
        for l in text.lines() {
            let p: Vec<&str> = l.split_whitespace().collect();
            if p.len() == 2 {
                if let Ok(v) = u16::from_str_radix(p[1], 16) {
                    global.insert(p[0].to_uppercase(), v);
                }
            }
        }
        let mut local = vec![];
        for (key, file, proc_name) in listings {
            let base = *global.get(&proc_name.to_uppercase()).unwrap_or_else(|| panic!("no PROC {proc_name} in {sym_file}"));
            let mut m = HashMap::new();
            let text = std::fs::read_to_string(build.join(file)).unwrap_or_else(|e| panic!("{file}: {e}"));
            for l in text.lines() {
                let p: Vec<&str> = l.split_whitespace().collect();
                if p.len() == 2 && p[1].len() == 4 && p[0].chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                    if let Ok(v) = u16::from_str_radix(p[1], 16) {
                        m.insert(p[0].to_uppercase(), v.wrapping_add(base));
                    }
                }
            }
            local.push((key.to_string(), m));
        }
        Syms { global, local }
    }

    /// Every local label of the listing `key`, with its address.
    pub fn labels(&self, key: &str) -> Vec<(String, u16)> {
        self.local
            .iter()
            .filter(|(k, _)| k.eq_ignore_ascii_case(key))
            .flat_map(|(_, m)| m.iter().map(|(n, a)| (n.clone(), *a)))
            .collect()
    }

    /// `NAME` (a PUBLIC symbol, or a local label found in exactly one
    /// listing) or `key.NAME` (a local label of that listing).
    pub fn get(&self, name: &str) -> u16 {
        self.try_get(name).unwrap_or_else(|| panic!("symbol {name} not found"))
    }

    pub fn try_get(&self, name: &str) -> Option<u16> {
        let name = name.to_uppercase();
        if let Some((key, n)) = name.split_once('.') {
            return self.local.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).and_then(|(_, m)| m.get(n).copied());
        }
        if let Some(v) = self.global.get(&name) {
            return Some(*v);
        }
        let found: Vec<u16> = self.local.iter().filter_map(|(_, m)| m.get(&name).copied()).collect();
        match found.as_slice() {
            [] => None,
            [v, rest @ ..] if rest.iter().all(|x| x == v) => Some(*v),
            _ => panic!("symbol {name} is in more than one listing: qualify it"),
        }
    }
}

/// The machine and the player's hands.
pub struct H {
    pub m: Machine,
    pub syms: Syms,
    pub keyboard: bool,
}

impl H {
    /// A machine with `ram_size` bytes of RAM, the parallel keyboard fitted,
    /// and the game's hex loaded.
    pub fn new(emulator_dir: &Path, build: &Path, hex: &str, ram_size: u32, syms: Syms, keyboard: bool) -> H {
        let mut cfg = std::fs::read_to_string(emulator_dir.join("config/default.json")).expect("config/default.json");
        let re = cfg.find("\"ram_size\"").expect("ram_size in config");
        let end = re + cfg[re..].find(',').unwrap();
        cfg.replace_range(re..end, &format!("\"ram_size\": {ram_size}"));
        if !cfg.contains("parallel_keyboard") {
            let i = cfg.rfind('}').unwrap();
            cfg.insert_str(i, ", \"parallel_keyboard\": { \"ef\": 2, \"port\": 5 }");
        }
        let mut m = Machine::new(Config::from_json(&cfg).expect("config")).expect("machine");
        let text = std::fs::read_to_string(build.join(hex)).unwrap_or_else(|e| panic!("{hex}: {e}"));
        m.load_hex(&text).expect("load hex");
        H { m, syms, keyboard }
    }

    pub fn sym(&self, name: &str) -> u16 {
        self.syms.get(name)
    }

    pub fn byte(&self, name: &str) -> u8 {
        self.m.peek(self.sym(name), 1)[0]
    }

    pub fn power_on(&mut self) {
        self.m.set_switch(Switch::Run, true);
    }

    /// Run `n` frames. A breakpoint on the way only pauses; the wait goes on.
    pub fn frames(&mut self, n: u64) {
        let mut left = n * FRAME;
        while left > 0 {
            let r = self.m.run(left);
            left = left.saturating_sub(r.cycles.max(1));
        }
    }

    /// Press and release INPUT, then wait for the program's debounce.
    pub fn input(&mut self) {
        self.m.press_in(true);
        self.frames(6);
        self.m.press_in(false);
        self.frames(8);
    }

    /// The first key (choosing the input) or "press to continue".
    pub fn any_key(&mut self) {
        if self.keyboard {
            self.m.parallel_key(b' ');
            self.frames(10);
        } else {
            self.input();
        }
    }

    /// Type a square as a person would and confirm it (INPUT, or space /
    /// Enter). With `last`, control comes back as soon as the program has
    /// the key, so that breakpoints right after it are seen.
    pub fn square(&mut self, kb_keys: [u8; 2], kp_digits: [u8; 2], last: bool) {
        if self.keyboard {
            self.m.parallel_key(kb_keys[0]);
            self.frames(8);
            self.m.parallel_key(kb_keys[1]);
            self.frames(8);
            self.m.parallel_key(if last { b'\r' } else { b' ' });
            if last {
                while self.m.ef(2) {
                    self.m.run(50);
                }
            } else {
                self.frames(8);
            }
        } else {
            self.m.hex_key(kp_digits[0]);
            self.frames(8);
            self.m.hex_key(kp_digits[1]);
            self.frames(8);
            if last {
                self.m.press_in(true);
                self.frames(6);
                self.m.press_in(false);
            } else {
                self.input();
            }
        }
    }
}

/// The emulator folder (where `config/` is), found from this crate.
pub fn emulator_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().expect("emulator folder")
}

/// A small xorshift generator for the harness player's choices.
pub struct Rng(pub u32);

impl Rng {
    pub fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0
    }

    pub fn below(&mut self, n: usize) -> usize {
        (self.next() as usize) % n.max(1)
    }
}
