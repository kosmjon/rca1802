//! Runs the blocks of a test file and reports.

use crate::build::{self, Tools};
use crate::eval::{eval, parse_reg, Expr, Part, SymEnv};
use crate::lang::{self, Action, Block, Domain, Keeps, Kind, Script};
use crate::rig::{run_case, Case, Ctx, Hooks, Outcome, Plan, DEFAULT_STACK};
use std::collections::HashMap;
use std::path::Path;
use std::process::ExitCode;
use std::rc::Rc;

/// Cycle limit for one call unless the file says `limit N`.
const DEFAULT_LIMIT: u64 = 2_000_000;
/// Failures printed per block.
const SHOW_FAILS: usize = 10;
/// Values `edges` tries for every variable (cut to the variable's width).
const EDGES: [i64; 22] = [
    0, 1, 2, 3, 4, 7, 8, 0x0F, 0x10, 0x7F, 0x80, 0x81, 0xFF, 0x100, 0x101, 0x5555, 0x7FFF, 0x8000,
    0x8001, 0xAAAA, 0xFFFE, 0xFFFF,
];

#[derive(Debug, Clone, Default)]
pub struct Options {
    pub tools: Tools,
    /// Print every case, not just failures and block summaries.
    pub verbose: bool,
    /// Run only blocks whose name contains this text.
    pub only: Option<String>,
}

/// Totals of one or more files.
#[derive(Debug, Clone, Copy, Default)]
pub struct Report {
    pub passed: usize,
    pub failed: usize,
    /// Cases a `where` condition left out.
    pub skipped: usize,
}

impl Report {
    fn add(&mut self, o: Report) {
        self.passed += o.passed;
        self.failed += o.failed;
        self.skipped += o.skipped;
    }
}

/// Runs test files. Register Rust hooks with [`Runner::hook`] first.
#[derive(Default)]
pub struct Runner {
    hooks: Hooks,
    pub options: Options,
}

impl Runner {
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a Rust function that test files call as `rust:name`: as a mock
    /// action, in `given`, or in `expect` (return `Err(message)` to fail).
    pub fn hook(
        &mut self,
        name: &str,
        f: impl FnMut(&mut Ctx<'_>) -> Result<(), String> + 'static,
    ) -> &mut Self {
        self.hooks.insert(name, Box::new(f));
        self
    }

    /// Builds and runs one test file. `Err` means the file could not be run at
    /// all (syntax error, assembler or linker failure); failed cases are in the report.
    pub fn run_file(&mut self, path: &Path) -> Result<Report, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let script = lang::parse(path, &text)?;
        let built = build::build(&script, &self.options.tools)?;
        let syms = Rc::new(built.syms);
        let mut mock_addr = HashMap::new();
        let mut streams: Vec<String> = script.streams.clone();
        for (i, m) in script.mocks.iter().enumerate() {
            let a = syms.get(&m.name.to_uppercase()).ok_or_else(|| {
                format!(
                    "{}:{}: mock {} is not in the linked program",
                    path.display(),
                    m.line,
                    m.name
                )
            })?;
            mock_addr.insert(*a, i);
            for act in &m.actions {
                if let Action::Capture { stream, .. } = act {
                    if !streams.contains(stream) {
                        streams.push(stream.clone());
                    }
                }
            }
        }
        let plan = Plan {
            image: built.image,
            syms,
            stack: script.stack.unwrap_or(DEFAULT_STACK),
            limit: script.limit.unwrap_or(DEFAULT_LIMIT),
            mocks: script.mocks.clone(),
            mock_addr,
            keeps: script.keeps.clone(),
            streams,
            scrt: script.scrt,
        };
        println!("{}", path.display());
        let mut rep = Report::default();
        for b in &script.blocks {
            if let Some(o) = &self.options.only {
                if !b.name.to_lowercase().contains(&o.to_lowercase()) {
                    continue;
                }
            }
            let r = self.block(&plan, &script, b);
            rep.add(r);
        }
        println!(
            "  {} passed, {} failed{}",
            rep.passed,
            rep.failed,
            if rep.skipped > 0 {
                format!(", {} left out by 'where'", rep.skipped)
            } else {
                String::new()
            }
        );
        Ok(rep)
    }

    fn block(&mut self, plan: &Plan, script: &Script, b: &Block) -> Report {
        let keeps: &Keeps = b.keeps.as_ref().unwrap_or(&plan.keeps);
        let mut rep = Report::default();
        let loc = format!("{}:{}", script.path.display(), b.line);
        match &b.kind {
            Kind::Test { target } => {
                let case = Case {
                    target: target.as_deref().unwrap_or(""),
                    given: &b.given,
                    inline: &b.inline,
                    inputs: Vec::new(),
                    filter: None,
                    expect: &b.expect,
                    outputs: Vec::new(),
                    keeps,
                };
                match run_case(plan, &mut self.hooks, &case) {
                    Outcome::Pass { cycles } => {
                        rep.passed += 1;
                        println!("  ok    {} ({cycles} cycles)", b.name);
                    }
                    Outcome::Fail(msgs) => {
                        rep.failed += 1;
                        print_fail(&format!("{} ({loc})", b.name), &msgs);
                    }
                    Outcome::Skipped => {}
                }
            }
            Kind::Table {
                target,
                ins,
                outs,
                rows,
            } => {
                let env = SymEnv(&plan.syms);
                let mut worst = 0;
                let mut shown = 0;
                for (n, row) in rows.iter().enumerate() {
                    let label = format!(
                        "{} row {} ({}:{})",
                        b.name,
                        n + 1,
                        script.path.display(),
                        row.line
                    );
                    let cells = |es: &[Expr]| -> Result<Vec<i64>, String> {
                        es.iter()
                            .map(|e| eval(e, &env).and_then(|v| v.int()))
                            .collect()
                    };
                    let (iv, ov) = match (cells(&row.ins), cells(&row.outs)) {
                        (Ok(i), Ok(o)) => (i, o),
                        (Err(e), _) | (_, Err(e)) => {
                            rep.failed += 1;
                            print_fail(&label, &[e]);
                            continue;
                        }
                    };
                    let case = Case {
                        target,
                        given: &b.given,
                        inline: &b.inline,
                        inputs: ins.iter().zip(iv).map(|((_, e), v)| (e, v)).collect(),
                        filter: None,
                        expect: &b.expect,
                        outputs: outs
                            .iter()
                            .zip(ov)
                            .map(|((t, e), v)| (t.as_str(), e, v))
                            .collect(),
                        keeps,
                    };
                    match run_case(plan, &mut self.hooks, &case) {
                        Outcome::Pass { cycles } => {
                            rep.passed += 1;
                            worst = worst.max(cycles);
                            if self.options.verbose {
                                println!("        row {} ok ({cycles} cycles)", n + 1);
                            }
                        }
                        Outcome::Fail(msgs) => {
                            rep.failed += 1;
                            if shown < SHOW_FAILS {
                                print_fail(&label, &msgs);
                            }
                            shown += 1;
                        }
                        Outcome::Skipped => {}
                    }
                }
                summary(&b.name, &rep, shown, "rows", worst);
            }
            Kind::Forall {
                target,
                vars,
                domain,
                filter,
            } => {
                let env = SymEnv(&plan.syms);
                let tuples = match tuples(vars, domain, &env, script.seed) {
                    Ok(t) => t,
                    Err(e) => {
                        rep.failed += 1;
                        print_fail(&format!("{} ({loc})", b.name), &[e]);
                        return rep;
                    }
                };
                let mut worst = 0;
                let mut shown = 0;
                for tuple in &tuples {
                    let case = Case {
                        target,
                        given: &b.given,
                        inline: &b.inline,
                        inputs: vars.iter().zip(tuple).map(|((_, e), v)| (e, *v)).collect(),
                        filter: filter.as_ref(),
                        expect: &b.expect,
                        outputs: Vec::new(),
                        keeps,
                    };
                    match run_case(plan, &mut self.hooks, &case) {
                        Outcome::Pass { cycles } => {
                            rep.passed += 1;
                            worst = worst.max(cycles);
                        }
                        Outcome::Skipped => rep.skipped += 1,
                        Outcome::Fail(msgs) => {
                            rep.failed += 1;
                            if shown < SHOW_FAILS {
                                let inputs: Vec<String> = vars
                                    .iter()
                                    .zip(tuple)
                                    .map(|((t, _), v)| {
                                        if *v <= 0xFF {
                                            format!("{t}=#{v:02X}")
                                        } else {
                                            format!("{t}=#{v:04X}")
                                        }
                                    })
                                    .collect();
                                print_fail(
                                    &format!("{} [{}] ({loc})", b.name, inputs.join(" ")),
                                    &msgs,
                                );
                            }
                            shown += 1;
                        }
                    }
                }
                summary(&b.name, &rep, shown, "cases", worst);
            }
        }
        rep
    }

    /// The command line: `test1802 [options] FILE.t1802 ...`. Returns the exit status
    /// (0 all passed, 1 a case failed, 2 a file could not be run).
    pub fn main(mut self) -> ExitCode {
        let mut files = Vec::new();
        let mut args = std::env::args().skip(1);
        while let Some(a) = args.next() {
            let mut value = |what: &str| {
                args.next().unwrap_or_else(|| {
                    eprintln!("test1802: {what} needs a value");
                    std::process::exit(2)
                })
            };
            match a.as_str() {
                "-v" | "--verbose" => self.options.verbose = true,
                "--only" => self.options.only = Some(value("--only")),
                "--asm" => self.options.tools.asm = Some(value("--asm").into()),
                "--mol" => self.options.tools.mol = Some(value("--mol").into()),
                "--link" => self.options.tools.link = Some(value("--link").into()),
                "-h" | "--help" => {
                    println!("{USAGE}");
                    return ExitCode::SUCCESS;
                }
                s if s.starts_with('-') => {
                    eprintln!("test1802: unknown option {s}\n\n{USAGE}");
                    return ExitCode::from(2);
                }
                _ => files.push(a),
            }
        }
        if files.is_empty() {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
        let mut total = Report::default();
        let mut broken = false;
        for f in &files {
            match self.run_file(Path::new(f)) {
                Ok(r) => total.add(r),
                Err(e) => {
                    eprintln!("test1802: {e}");
                    broken = true;
                }
            }
        }
        if files.len() > 1 {
            println!("total: {} passed, {} failed", total.passed, total.failed);
        }
        ExitCode::from(if broken {
            2
        } else if total.failed > 0 {
            1
        } else {
            0
        })
    }
}

const USAGE: &str = "usage: test1802 [options] FILE.t1802 ...

  -v, --verbose   print every table row
  --only TEXT     run only the blocks whose name contains TEXT
  --asm PATH      the asm1802 executable (default: next to this program, in
                  emulator/target, on PATH, or $ASM1802)
  --mol PATH      the mol1802 executable, used for .m18 sources (found like asm1802;
                  $MOL1802)
  --link PATH     the Link/02 executable (default: $LINK02, PATH, c:\\tools\\link02.exe)

exit status: 0 all passed, 1 a case failed, 2 a file could not be built or parsed";

fn print_fail(label: &str, msgs: &[String]) {
    println!("  FAIL  {label}");
    for m in msgs {
        for (i, l) in m.lines().enumerate() {
            println!("        {}{l}", if i == 0 { "" } else { "  " });
        }
    }
}

fn summary(name: &str, rep: &Report, shown: usize, unit: &str, worst: u64) {
    let total = rep.passed + rep.failed;
    if rep.failed == 0 {
        let left = if rep.skipped > 0 {
            format!(", {} left out by 'where'", rep.skipped)
        } else {
            String::new()
        };
        println!("  ok    {name}: {total} {unit}{left}, longest {worst} cycles");
    } else {
        if shown > SHOW_FAILS {
            println!("        ... and {} more failures", shown - SHOW_FAILS);
        }
        println!("  FAIL  {name}: {} of {total} {unit} failed", rep.failed);
    }
}

/// Bits a target holds, or `None` if it can't be assigned.
fn width(e: &Expr) -> Option<u32> {
    match e {
        Expr::Name(n) => match n.to_lowercase().as_str() {
            "d" => Some(8),
            "df" | "q" => Some(1),
            low => parse_reg(low).map(|(_, p)| if p == Part::Whole { 16 } else { 8 }),
        },
        Expr::Mem {
            wide, pre: false, ..
        } => Some(if *wide { 16 } else { 8 }),
        _ => None,
    }
}

fn mask(w: u32) -> i64 {
    (1i64 << w) - 1
}

/// The input tuples of a `forall`.
fn tuples(
    vars: &[(String, Expr)],
    domain: &[Domain],
    env: &SymEnv<'_>,
    seed: u64,
) -> Result<Vec<Vec<i64>>, String> {
    let widths: Vec<u32> = vars
        .iter()
        .map(|(t, e)| {
            width(e).ok_or_else(|| format!("forall: '{t}' is not a register or memory byte"))
        })
        .collect::<Result<_, _>>()?;
    let num = |e: &Expr| eval(e, env).and_then(|v| v.int());
    let mut lists: Vec<Vec<i64>> = vec![Vec::new(); vars.len()];
    let mut grid = false;
    let mut randoms = 0usize;
    let push = |lists: &mut Vec<Vec<i64>>, vals: &[i64]| {
        for (l, w) in lists.iter_mut().zip(&widths) {
            for v in vals {
                let m = v & mask(*w);
                if !l.contains(&m) {
                    l.push(m);
                }
            }
        }
    };
    for d in domain {
        match d {
            Domain::Edges => {
                grid = true;
                push(&mut lists, &EDGES);
            }
            Domain::Values(items) => {
                grid = true;
                let vals = items.iter().map(&num).collect::<Result<Vec<_>, _>>()?;
                push(&mut lists, &vals);
            }
            Domain::Range(lo, hi) => {
                grid = true;
                let (lo, hi) = (num(lo)?, num(hi)?);
                if hi < lo || hi - lo > 0xFFFF {
                    return Err(format!("range({lo},{hi}) is empty or longer than 65536"));
                }
                let vals: Vec<i64> = (lo..=hi).collect();
                push(&mut lists, &vals);
            }
            Domain::Random(n) => {
                randoms += usize::try_from(num(n)?).map_err(|_| "random(N): N must be positive")?
            }
        }
    }
    let mut out: Vec<Vec<i64>> = Vec::new();
    if grid {
        out.push(Vec::new());
        for l in &lists {
            if out.len().saturating_mul(l.len()) > 1_000_000 {
                return Err(
                    "forall: more than a million combinations; use random(N) or a smaller domain"
                        .into(),
                );
            }
            out = out
                .iter()
                .flat_map(|t| {
                    l.iter().map(move |v| {
                        let mut t = t.clone();
                        t.push(*v);
                        t
                    })
                })
                .collect();
        }
    }
    let mut x = if seed == 0 {
        0x9E37_79B9_7F4A_7C15
    } else {
        seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1
    };
    for _ in 0..randoms {
        out.push(
            widths
                .iter()
                .map(|w| {
                    x ^= x << 13;
                    x ^= x >> 7;
                    x ^= x << 17;
                    ((x >> 11) as i64) & mask(*w)
                })
                .collect(),
        );
    }
    Ok(out)
}
