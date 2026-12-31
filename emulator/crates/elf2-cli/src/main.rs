//! elf2-cli: run the Netronics Elf II emulator from a shell.
//!
//! The VID-1 terminal is connected to stdin/stdout: characters the Elf II sends on
//! the serial port are written to stdout; text read from stdin is typed into the
//! terminal (with the configured paste pacing; LF becomes CR).
//!
//! With a console UART configured, the UART is the console instead: bytes the Elf II
//! sends are written to stdout untouched (your terminal does the ANSI/VT100 work)
//! and stdin bytes go to the UART receive path unchanged. When stdin is a terminal
//! it is put in raw mode so keys reach the guest immediately, and Ctrl-] quits.
//!
//! Run `elf2-cli --help` for options.

mod filestore;
use elf2::{Config, Event, Machine, MediaDevice, Switch};
use filestore::{parse_size, FileStore};
use std::io::{IsTerminal, Read, Write};
use std::sync::mpsc;
use std::time::{Duration, Instant};

const HELP: &str = "\
elf2-cli - Netronics Elf II emulator

USAGE:
  elf2-cli [OPTIONS]

PROGRAMS AND ROMS:
  --config FILE        machine configuration (JSON); defaults otherwise
  --rom FILE@ADDR      load a ROM image (.bin at ADDR, or .hex with its own addresses)
  --load FILE[@ADDR]   load a program into RAM (.bin needs @ADDR; .hex does not)
  --boot-f000          put C0 F0 00 (LBR F000) at 0000, as you would key it in to
                       start the Giant Board monitor
  ADDR is hex, e.g. F000 or 0x0100.

SERIAL / VID-1 (override the configuration):
  --baud N             baud rate
  --rx-ef 3|4          EF line for serial receive
  --tx-inverted        invert Q as the transmit line
  --rx-inverted        invert the receive EF line
  --columns 32|64      VID-1 characters per line

RUNNING:
  --cycles N           stop after N machine cycles (default: run until Ctrl-C,
                       or until --exit-after-input)
  --exit-after-input MS  after stdin ends and all input has been sent, run MS more
                       milliseconds of emulated time, then stop
  --hold-in            hold the IN button (EF4) while the machine starts, and let go after
                       50 ms of emulated time. On an 1802/Mini this makes the reset
                       code run the Mini/ROM utility (type `boot rom` to start Mini/DOS
                       from the ROM disk) instead of booting the disk
  --fast               do not pace to real time
  --show-display       print hex display changes to stderr
  --show-q             print Q changes to stderr
  --wav FILE           record the speaker on Q to FILE (16-bit mono WAV) and write it
                       when stopping; fits a speaker (22050 Hz) if the configuration
                       has none
  --screen             print the VID-1 screen to stderr when stopping
  --dump START-END     print memory START..END (inclusive, hex) to stderr when stopping
  --disasm START-END   print a disassembly of START..END to stderr when stopping
  --no-stdin           do not read stdin
  --trace-io           print every INP and OUT to stderr: direction, port, value and
                       the device that answered
DISKS (the configuration needs sd_card or ide and a port_expander, or the
       1802/Mini Compact Flash card, which takes --ide):
  --sd FILE            insert FILE as the SD card image
  --ide FILE           insert FILE as the IDE/CompactFlash image
  --disk-ro            open the images read-only
  --create-disk SIZE   create a missing --sd/--ide file of SIZE (e.g. 64M, 512K)
                       instead of failing; an existing file is never overwritten
                       (images are a multiple of 512 bytes, written through to
                       the file and flushed on exit)
REAL-TIME CLOCK (1802/Mini Expander-RTC card):
  The clock starts at the host's local time.
  --rtc TIME           start it at TIME instead (YYYY-MM-DDTHH:MM:SS, 2000-2099)
CONSOLE UART (when the configuration has a uart):
  stdin/stdout are the UART. On a terminal, stdin is raw (every key goes to the
  guest, including Ctrl-C) and Ctrl-] quits.
  -h, --help           this text
";

#[derive(Debug, Default, PartialEq)]
struct Options {
    config: Option<String>,
    roms: Vec<(String, Option<u16>)>,
    loads: Vec<(String, Option<u16>)>,
    boot_f000: bool,
    baud: Option<u32>,
    rx_ef: Option<u8>,
    tx_inverted: bool,
    rx_inverted: bool,
    columns: Option<u8>,
    cycles: Option<u64>,
    exit_after_input_ms: Option<u64>,
    hold_in: bool,
    fast: bool,
    show_display: bool,
    show_q: bool,
    wav: Option<String>,
    screen: bool,
    dump: Option<(u16, u16)>,
    disasm: Option<(u16, u16)>,
    no_stdin: bool,
    trace_io: bool,
    sd: Option<String>,
    ide: Option<String>,
    disk_ro: bool,
    create_disk: Option<u64>,
    rtc: Option<String>,
    help: bool,
}

fn parse_hex16(s: &str) -> Result<u16, String> {
    let t = s.trim_start_matches("0x").trim_start_matches("0X");
    u16::from_str_radix(t, 16).map_err(|_| format!("'{s}' is not a hex address"))
}

fn parse_file_addr(s: &str) -> Result<(String, Option<u16>), String> {
    match s.rsplit_once('@') {
        Some((f, a)) => Ok((f.to_string(), Some(parse_hex16(a)?))),
        None => Ok((s.to_string(), None)),
    }
}

fn parse_args(args: &[String]) -> Result<Options, String> {
    let mut o = Options::default();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut val = |name: &str| {
            it.next()
                .cloned()
                .ok_or_else(|| format!("{name} needs a value"))
        };
        match a.as_str() {
            "-h" | "--help" => o.help = true,
            "--config" => o.config = Some(val(a)?),
            "--rom" => o.roms.push(parse_file_addr(&val(a)?)?),
            "--load" => o.loads.push(parse_file_addr(&val(a)?)?),
            "--boot-f000" => o.boot_f000 = true,
            "--baud" => o.baud = Some(val(a)?.parse().map_err(|_| "--baud: not a number")?),
            "--rx-ef" => o.rx_ef = Some(val(a)?.parse().map_err(|_| "--rx-ef: 3 or 4")?),
            "--tx-inverted" => o.tx_inverted = true,
            "--rx-inverted" => o.rx_inverted = true,
            "--columns" => o.columns = Some(val(a)?.parse().map_err(|_| "--columns: 32 or 64")?),
            "--cycles" => o.cycles = Some(val(a)?.parse().map_err(|_| "--cycles: not a number")?),
            "--exit-after-input" => {
                o.exit_after_input_ms = Some(
                    val(a)?
                        .parse()
                        .map_err(|_| "--exit-after-input: milliseconds")?,
                )
            }
            "--hold-in" => o.hold_in = true,
            "--fast" => o.fast = true,
            "--show-display" => o.show_display = true,
            "--show-q" => o.show_q = true,
            "--wav" => o.wav = Some(val(a)?),
            "--screen" => o.screen = true,
            "--no-stdin" => o.no_stdin = true,
            "--trace-io" => o.trace_io = true,
            "--sd" => o.sd = Some(val(a)?),
            "--ide" => o.ide = Some(val(a)?),
            "--disk-ro" => o.disk_ro = true,
            "--create-disk" => o.create_disk = Some(parse_size(&val(a)?)?),
            "--rtc" => o.rtc = Some(val(a)?),
            "--dump" | "--disasm" => {
                let v = val(a)?;
                let (s, e) = v
                    .split_once('-')
                    .ok_or_else(|| format!("{a}: '{v}' is not START-END"))?;
                let r = Some((parse_hex16(s)?, parse_hex16(e)?));
                if a == "--dump" {
                    o.dump = r;
                } else {
                    o.disasm = r;
                }
            }
            other => return Err(format!("unknown option '{other}' (try --help)")),
        }
    }
    Ok(o)
}

fn build_config(o: &Options) -> Result<Config, String> {
    let mut cfg = match &o.config {
        Some(path) => {
            let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
            Config::from_json(&text).map_err(|e| format!("{path}: {e}"))?
        }
        None => Config::default(),
    };
    if let Some(s) = cfg.serial.as_mut() {
        if let Some(b) = o.baud {
            s.baud = b;
        }
        if let Some(e) = o.rx_ef {
            s.rx_ef = e;
        }
        s.tx_inverted |= o.tx_inverted;
        s.rx_inverted |= o.rx_inverted;
    }
    if let Some(c) = o.columns {
        cfg.vid1.columns = c;
    }
    if o.wav.is_some() && cfg.speaker.is_none() {
        cfg.speaker = Some(elf2::SpeakerConfig::default());
    }
    cfg.validate().map_err(|e| e.to_string())?;
    Ok(cfg)
}

/// A 16-bit PCM mono WAV file of `samples` (-1.0..=1.0) at `rate` Hz.
fn wav_bytes(rate: u32, samples: &[f32]) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let mut w = Vec::with_capacity(44 + samples.len() * 2);
    w.extend_from_slice(b"RIFF");
    w.extend_from_slice(&(36 + data_len).to_le_bytes());
    w.extend_from_slice(b"WAVEfmt ");
    w.extend_from_slice(&16u32.to_le_bytes()); // fmt chunk size
    w.extend_from_slice(&1u16.to_le_bytes()); // PCM
    w.extend_from_slice(&1u16.to_le_bytes()); // mono
    w.extend_from_slice(&rate.to_le_bytes());
    w.extend_from_slice(&(rate * 2).to_le_bytes()); // bytes per second
    w.extend_from_slice(&2u16.to_le_bytes()); // block align
    w.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    w.extend_from_slice(b"data");
    w.extend_from_slice(&data_len.to_le_bytes());
    for s in samples {
        let v = (s.clamp(-1.0, 1.0) * f32::from(i16::MAX)).round() as i16;
        w.extend_from_slice(&v.to_le_bytes());
    }
    w
}

fn is_hex_file(path: &str) -> bool {
    path.to_ascii_lowercase().ends_with(".hex")
}

/// Read a file as (base address, bytes). Intel HEX must be one contiguous block.
fn read_image(path: &str, addr: Option<u16>) -> Result<(u16, Vec<u8>), String> {
    if is_hex_file(path) {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
        let chunks = elf2::hexfile::parse(&text).map_err(|e| format!("{path}: {e}"))?;
        let mut chunks = chunks;
        chunks.sort_by_key(|c| c.addr);
        let base = chunks
            .first()
            .map(|c| c.addr)
            .ok_or(format!("{path}: no data"))?;
        let mut bytes = Vec::new();
        for c in chunks {
            if usize::from(c.addr) != usize::from(base) + bytes.len() {
                return Err(format!("{path}: data is not one contiguous block"));
            }
            bytes.extend_from_slice(&c.data);
        }
        Ok((addr.unwrap_or(base), bytes))
    } else {
        let base = addr.ok_or(format!("{path}: binary files need @ADDR"))?;
        let bytes = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
        Ok((base, bytes))
    }
}

fn file_stem(path: &str) -> String {
    std::path::Path::new(path)
        .file_stem()
        .map_or_else(|| path.to_string(), |s| s.to_string_lossy().into_owned())
}

/// Open (or create) a disk image file.
fn open_disk(path: &str, o: &Options) -> Result<FileStore, String> {
    let p = std::path::Path::new(path);
    if !p.exists() {
        match o.create_disk {
            Some(size) => {
                FileStore::create(p, size)?;
                eprintln!("created {path} ({size} bytes)");
            }
            None => {
                return Err(format!(
                    "{path}: no such file (use --create-disk SIZE to create it)"
                ))
            }
        }
    }
    FileStore::open(p, o.disk_ro)
}
fn attach_disks(o: &Options, m: &mut Machine) -> Result<(), String> {
    if let Some(path) = &o.sd {
        let warning = m
            .attach_sd(Box::new(open_disk(path, o)?))
            .map_err(|e| format!("--sd {path}: {e}"))?;
        if let Some(w) = warning {
            eprintln!("warning: {path}: {w}");
        }
    }
    if let Some(path) = &o.ide {
        m.attach_ide(Box::new(open_disk(path, o)?))
            .map_err(|e| format!("--ide {path}: {e}"))?;
    }
    Ok(())
}
fn setup(o: &Options) -> Result<Machine, String> {
    let mut m = Machine::new(build_config(o)?).map_err(|e| e.to_string())?;
    for (path, addr) in &o.roms {
        let (base, bytes) = read_image(path, *addr)?;
        m.load_rom(&file_stem(path), base, &bytes)
            .map_err(|e| format!("{path}: {e}"))?;
        eprintln!(
            "ROM {} at {base:04X} ({} bytes)",
            file_stem(path),
            bytes.len()
        );
    }
    attach_disks(o, &mut m)?;
    m.set_trace_io(o.trace_io);
    for missing in m.missing_roms() {
        eprintln!(
            "warning: ROM '{}' (SHA-256 {}) listed in the configuration was not loaded",
            missing.name, missing.sha256
        );
    }
    for (path, addr) in &o.loads {
        if is_hex_file(path) && addr.is_none() {
            let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
            let (low, n) = m.load_hex(&text).map_err(|e| format!("{path}: {e}"))?;
            eprintln!("loaded {path}: {n} bytes from {low:04X}");
        } else {
            let (base, bytes) = read_image(path, *addr)?;
            m.load_bin(base, &bytes)
                .map_err(|e| format!("{path}: {e}"))?;
            eprintln!("loaded {path}: {} bytes at {base:04X}", bytes.len());
        }
    }
    if o.boot_f000 {
        m.load_bin(0x0000, &[0xC0, 0xF0, 0x00])
            .map_err(|e| format!("--boot-f000: {e}"))?;
    }
    Ok(m)
}

/// Start a thread reading stdin; chunks of text arrive on the channel, `None` at EOF.
fn stdin_reader() -> mpsc::Receiver<Option<Vec<u8>>> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut buf = [0u8; 256];
        let mut stdin = std::io::stdin();
        loop {
            match stdin.read(&mut buf) {
                Ok(0) | Err(_) => {
                    let _ = tx.send(None);
                    return;
                }
                Ok(n) => {
                    if tx.send(Some(buf[..n].to_vec())).is_err() {
                        return;
                    }
                }
            }
        }
    });
    rx
}

fn device_name(d: MediaDevice) -> &'static str {
    match d {
        MediaDevice::Sd => "SD",
        MediaDevice::Ide => "IDE",
    }
}

/// The host's local time as seconds since 1970, counted as if local time were UTC
/// (the RTC chip has no time zone: it shows the wall-clock time).
fn now_as_unix() -> i64 {
    chrono::Local::now().naive_local().and_utc().timestamp()
}

/// Set the real-time clock from `--rtc`, or else from `host_now` (see `now_as_unix`).
/// A machine without a clock ignores the host time and warns about `--rtc`.
fn set_clock(o: &Options, m: &mut Machine, host_now: i64) -> Result<(), String> {
    match &o.rtc {
        Some(t) => {
            let time: elf2::RtcTime = t.parse().map_err(|e: String| format!("--rtc: {e}"))?;
            if !m.set_rtc_time(time) {
                eprintln!("warning: --rtc ignored: the configuration has no real-time clock");
            }
        }
        None => {
            m.set_rtc_unix(host_now);
        }
    }
    Ok(())
}
/// How long `--hold-in` keeps IN down, in milliseconds of emulated time. The reset code
/// tests EF4 within microseconds; this is the same margin as the web page's button.
const HOLD_IN_MS: u64 = 50;

/// Ctrl-] : leaves the UART console.
const QUIT_KEY: u8 = 0x1D;

/// Puts the terminal in raw mode until dropped.
struct RawMode;

impl RawMode {
    fn enter() -> Option<RawMode> {
        crossterm::terminal::enable_raw_mode()
            .ok()
            .map(|()| RawMode)
    }
}

impl Drop for RawMode {
    fn drop(&mut self) {
        let _ = crossterm::terminal::disable_raw_mode();
    }
}

fn run(o: &Options) -> Result<(), String> {
    let mut m = setup(o)?;

    set_clock(o, &mut m, now_as_unix())?;
    let cps = u64::from(m.config().cycles_per_second());
    let slice = cps / 100; // 10 ms of emulated time per pass
    let uart = m.has_console_uart();
    let input = (!o.no_stdin).then(stdin_reader);
    // Raw keyboard for the UART console; restored when _raw drops.
    let _raw = (uart && !o.no_stdin && std::io::stdin().is_terminal()).then(RawMode::enter);
    let mut input_done = o.no_stdin;
    let mut drain_until: Option<u64> = None;
    let mut out = std::io::stdout();
    let start = Instant::now();
    let mut total: u64 = 0;
    let mut framing_errors = 0u64;
    let mut audio: Vec<f32> = Vec::new();
    // IN is held through the reset, as a person holds the button while pressing RUN.
    let mut hold_in_until = o.hold_in.then(|| HOLD_IN_MS * cps / 1000);
    if o.hold_in {
        m.press_in(true);
    }

    m.set_switch(Switch::Run, true);
    'run: loop {
        if let Some(rx) = &input {
            while let Ok(msg) = rx.try_recv() {
                match msg {
                    Some(bytes) if uart => {
                        if let Some(i) = bytes.iter().position(|&b| b == QUIT_KEY) {
                            m.term_bytes(&bytes[..i]);
                            break 'run;
                        }
                        m.term_bytes(&bytes);
                    }
                    Some(bytes) => m.term_paste(&String::from_utf8_lossy(&bytes)),
                    None => input_done = true,
                }
            }
        }
        if let Some(limit) = o.cycles {
            if total >= limit {
                break;
            }
        }
        if let Some(ms) = o.exit_after_input_ms {
            if input_done && m.term_pending() == 0 && drain_until.is_none() {
                drain_until = Some(total + ms * cps / 1000);
            }
            if drain_until.is_some_and(|d| total >= d) {
                break;
            }
        }

        let budget = o.cycles.map_or(slice, |l| slice.min(l - total));
        let r = m.run(budget.max(1));
        total += r.cycles;
        if o.wav.is_some() {
            audio.extend(m.take_speaker_samples());
        }
        if hold_in_until.is_some_and(|t| total >= t) {
            m.press_in(false);
            hold_in_until = None;
        }
        let mut wrote = false;
        for e in m.events() {
            match *e {
                Event::TermChar(c) => {
                    let _ = out.write_all(&[c]);
                    wrote = true;
                }
                Event::TermFramingError => framing_errors += 1,
                Event::Io {
                    port,
                    value,
                    write,
                    device,
                } => eprintln!(
                    "[{} {port} {} {value:02X}  {device}]",
                    if write { "OUT" } else { "INP" },
                    if write { "<-" } else { "->" }
                ),
                Event::StoreError(d) => eprintln!(
                    "[{} disk error: the image could not be read or written]",
                    device_name(d)
                ),
                Event::BusConflict { addr } => eprintln!(
                    "[bus conflict: two memory cards claim {addr:04X}; the bank card wins]"
                ),
                Event::HexDisplay(v) if o.show_display => eprintln!("[display {v:02X}]"),
                Event::Q(q) if o.show_q => eprintln!("[Q {}]", u8::from(q)),
                Event::Halted => eprintln!("[IDL at {:04X}]", m.cpu().r[m.cpu().p as usize]),
                _ => {}
            }
        }
        if wrote {
            let _ = out.flush();
        }
        if !o.fast {
            let target = Duration::from_secs_f64(total as f64 / cps as f64);
            let elapsed = start.elapsed();
            if target > elapsed {
                std::thread::sleep(target - elapsed);
            }
        }
    }
    let _ = out.flush();
    // Flush the disk images (the file stores also flush when dropped).
    drop(m.detach_sd());
    drop(m.detach_ide());

    if framing_errors > 0 {
        eprintln!("[{framing_errors} serial framing errors: check --baud and polarity options]");
    }
    if let (Some(path), Some(rate)) = (&o.wav, m.speaker_rate()) {
        std::fs::write(path, wav_bytes(rate, &audio)).map_err(|e| format!("{path}: {e}"))?;
        eprintln!(
            "[{path}: {:.2} s of speaker audio at {rate} Hz]",
            audio.len() as f64 / f64::from(rate)
        );
    }
    if o.screen {
        eprintln!("--- VID-1 screen ---");
        for line in m.vid1_text() {
            eprintln!("|{line}");
        }
    }
    if let Some((s, e)) = o.disasm {
        let bytes = m.save_bin(s, e);
        let mut k = 0usize;
        while k < bytes.len() {
            let ins = elf2::cdp1802::disasm(&bytes[k..], s.wrapping_add(k as u16));
            let raw: Vec<String> = bytes[k..(k + ins.len as usize).min(bytes.len())]
                .iter()
                .map(|b| format!("{b:02X}"))
                .collect();
            eprintln!("{:04X}  {:<9} {ins}", ins.addr, raw.join(" "));
            k += ins.len as usize;
        }
    }
    if let Some((s, e)) = o.dump {
        let bytes = m.save_bin(s, e);
        for (k, row) in bytes.chunks(16).enumerate() {
            let hex: Vec<String> = row.iter().map(|b| format!("{b:02X}")).collect();
            eprintln!("{:04X}: {}", usize::from(s) + k * 16, hex.join(" "));
        }
    }
    let c = m.cpu();
    eprintln!(
        "[stopped after {total} machine cycles ({:.2} s emulated); P={:X} R(P)={:04X} D={:02X} Q={}]",
        total as f64 / cps as f64,
        c.p,
        c.r[c.p as usize],
        c.d,
        u8::from(m.q())
    );
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let o = match parse_args(&args) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("elf2-cli: {e}");
            std::process::exit(2);
        }
    };
    if o.help {
        print!("{HELP}");
        return;
    }
    if let Err(e) = run(&o) {
        eprintln!("elf2-cli: {e}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(s: &str) -> Vec<String> {
        s.split_whitespace().map(String::from).collect()
    }

    #[test]
    fn parses_options() {
        let o = parse_args(&args(
            "--rom mon.hex --rom a.bin@F000 --load p.bin@0x0100 --boot-f000 --baud 110 \
             --rx-ef 4 --tx-inverted --cycles 1000 --fast --hold-in --dump 0000-00FF --screen",
        ))
        .unwrap();
        assert_eq!(
            o.roms,
            [("mon.hex".into(), None), ("a.bin".into(), Some(0xF000))]
        );
        assert_eq!(o.loads, [("p.bin".into(), Some(0x0100))]);
        assert!(o.boot_f000 && o.tx_inverted && o.fast && o.screen && o.hold_in);
        assert!(!parse_args(&args("--fast")).unwrap().hold_in);
        assert_eq!(
            (o.baud, o.rx_ef, o.cycles),
            (Some(110), Some(4), Some(1000))
        );
        assert_eq!(o.dump, Some((0x0000, 0x00FF)));
    }

    #[test]
    fn rejects_bad_options() {
        assert!(parse_args(&args("--bogus")).is_err());
        assert!(parse_args(&args("--rom")).is_err());
        assert!(parse_args(&args("--load x.bin@ZZZZ")).is_err());
        assert!(parse_args(&args("--dump 0000")).is_err());
    }

    #[test]
    fn config_overrides_are_validated() {
        // Any EF 1-4 is valid (non-standard wiring); anything else is rejected.
        let o = parse_args(&args("--rx-ef 2")).unwrap();
        assert!(build_config(&o).is_ok());
        let o = parse_args(&args("--rx-ef 5")).unwrap();
        assert!(build_config(&o).is_err());
        let o = parse_args(&args("--baud 110 --columns 32")).unwrap();
        let c = build_config(&o).unwrap();
        assert_eq!(c.serial.unwrap().baud, 110);
        assert_eq!(c.vid1.columns, 32);
    }

    #[test]
    fn wav_option_fits_a_speaker_and_writes_pcm() {
        let o = parse_args(&args("--wav out.wav")).unwrap();
        assert_eq!(o.wav.as_deref(), Some("out.wav"));
        let c = build_config(&o).unwrap();
        assert_eq!(c.speaker, Some(elf2::SpeakerConfig::default()));
        assert_eq!(build_config(&parse_args(&[]).unwrap()).unwrap().speaker, None);

        let w = wav_bytes(22050, &[0.0, 1.0, -1.0, 0.5]);
        assert_eq!(&w[0..4], b"RIFF");
        assert_eq!(&w[8..16], b"WAVEfmt ");
        assert_eq!(u32::from_le_bytes(w[24..28].try_into().unwrap()), 22050);
        assert_eq!(&w[36..40], b"data");
        assert_eq!(u32::from_le_bytes(w[40..44].try_into().unwrap()), 8);
        let pcm: Vec<i16> = w[44..]
            .chunks(2)
            .map(|b| i16::from_le_bytes([b[0], b[1]]))
            .collect();
        assert_eq!(pcm, [0, 32767, -32767, 16384]);
        assert_eq!(w.len(), 44 + 8);
    }

    #[test]
    fn parses_disk_options() {
        let o = parse_args(&args("--sd a.img --ide b.img --disk-ro --create-disk 64M")).unwrap();
        assert_eq!(o.sd.as_deref(), Some("a.img"));
        assert_eq!(o.ide.as_deref(), Some("b.img"));
        assert!(o.disk_ro);
        assert_eq!(o.create_disk, Some(64 << 20));
        assert!(parse_args(&args("--create-disk lots")).is_err());
        assert!(parse_args(&args("--sd")).is_err());
    }

    fn fuzix_config_path() -> String {
        concat!(env!("CARGO_MANIFEST_DIR"), "/../../config/fuzix.json").to_string()
    }

    fn temp(name: &str) -> String {
        let p = std::env::temp_dir().join(format!("elf2cli-main-{}-{name}", std::process::id()));
        let _ = std::fs::remove_file(&p);
        p.to_string_lossy().into_owned()
    }

    #[test]
    fn a_missing_disk_is_an_error_unless_create_disk_is_given() {
        let img = temp("sd.img");
        let mut o = parse_args(&args(&format!(
            "--config {} --sd {img}",
            fuzix_config_path()
        )))
        .unwrap();
        let mut m = Machine::new(build_config(&o).unwrap()).unwrap();
        let e = attach_disks(&o, &mut m).unwrap_err();
        assert!(e.contains("--create-disk"), "{e}");
        o.create_disk = Some(1 << 20);
        attach_disks(&o, &mut m).unwrap();
        assert!(m.sd_present());
        assert_eq!(std::fs::metadata(&img).unwrap().len(), 1 << 20);
        drop(m.detach_sd());
        let _ = std::fs::remove_file(&img);
    }

    #[test]
    fn an_existing_disk_is_opened_not_overwritten() {
        let img = temp("ide.img");
        std::fs::write(&img, vec![0x5Au8; 4096]).unwrap();
        let mut o = parse_args(&args(&format!(
            "--config {} --ide {img} --disk-ro",
            fuzix_config_path()
        )))
        .unwrap();
        o.create_disk = Some(1 << 20); // ignored: the file exists
        let mut m = Machine::new(build_config(&o).unwrap()).unwrap();
        attach_disks(&o, &mut m).unwrap();
        assert!(m.ide_present());
        drop(m.detach_ide());
        assert_eq!(std::fs::read(&img).unwrap(), vec![0x5Au8; 4096]);
        let _ = std::fs::remove_file(&img);
    }

    fn mini_config_path() -> String {
        concat!(env!("CARGO_MANIFEST_DIR"), "/../../config/mini.json").to_string()
    }

    fn mini_with(extra: &str) -> (Options, Machine) {
        let o = parse_args(&args(&format!("--config {} {extra}", mini_config_path()))).unwrap();
        let m = Machine::new(build_config(&o).unwrap()).unwrap();
        (o, m)
    }

    #[test]
    fn rtc_option_sets_a_fixed_time() {
        let (o, mut m) = mini_with("--rtc 2024-12-15T14:30:45");
        assert_eq!(o.rtc.as_deref(), Some("2024-12-15T14:30:45"));
        set_clock(&o, &mut m, 0).unwrap();
        assert_eq!(m.rtc_time().unwrap().to_string(), "2024-12-15T14:30:45");
    }

    #[test]
    fn without_rtc_option_the_host_time_is_used() {
        let (o, mut m) = mini_with("");
        set_clock(&o, &mut m, 1_704_067_200).unwrap(); // 2024-01-01T00:00:00
        assert_eq!(m.rtc_time().unwrap().to_string(), "2024-01-01T00:00:00");
    }

    #[test]
    fn host_time_is_local_wall_clock_time() {
        let local = chrono::Local::now().naive_local().and_utc().timestamp();
        assert!((now_as_unix() - local).abs() <= 2);
    }

    #[test]
    fn a_bad_rtc_time_is_an_error() {
        for bad in ["2024-13-01T00:00:00", "1999-12-31T23:59:59", "noon"] {
            let (o, mut m) = mini_with(&format!("--rtc {bad}"));
            let e = set_clock(&o, &mut m, 0).unwrap_err();
            assert!(e.starts_with("--rtc:"), "{e}");
        }
    }

    #[test]
    fn rtc_on_a_machine_without_a_clock_is_only_a_warning() {
        let o = parse_args(&args("--rtc 2024-12-15T14:30:45")).unwrap();
        let mut m = Machine::new(build_config(&o).unwrap()).unwrap();
        set_clock(&o, &mut m, 0).unwrap();
        assert!(m.rtc_time().is_none());
    }

    #[test]
    fn sd_is_refused_on_a_mini_and_ide_goes_to_the_cf_card() {
        let img = temp("mini.img");
        let (o, mut m) = mini_with(&format!("--sd {img} --create-disk 1M"));
        let e = attach_disks(&o, &mut m).unwrap_err();
        assert!(e.starts_with("--sd") && e.contains("sd_card"), "{e}");
        let _ = std::fs::remove_file(&img);
        let (o, mut m) = mini_with(&format!("--ide {img} --create-disk 1M"));
        attach_disks(&o, &mut m).unwrap();
        assert!(m.ide_present(), "the CF card takes the --ide image");
        drop(m.detach_ide());
        let _ = std::fs::remove_file(&img);
    }

    #[test]
    fn disks_need_the_matching_device_in_the_configuration() {
        let img = temp("none.img");
        let o = parse_args(&args(&format!("--sd {img} --create-disk 1M"))).unwrap();
        let mut m = Machine::new(build_config(&o).unwrap()).unwrap();
        let e = attach_disks(&o, &mut m).unwrap_err();
        assert!(e.contains("sd_card"), "{e}");
        let _ = std::fs::remove_file(&img);
    }
}
