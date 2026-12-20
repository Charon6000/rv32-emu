//! Compliance: runs the official `riscv-tests` rv32ui programs on the emulator.
//!
//! Build the programs first with `compliance/build.sh`; they land in
//! `target/riscv-tests/build/` (override with `RISCV_TESTS_BUILD`). Without
//! them the compliance test is skipped with a message, so a plain
//! `cargo test` works on any machine. CI sets `REQUIRE_RISCV_TESTS=1`, which
//! turns "not built" (or "suspiciously few tests") into a failure.
//!
//! Result protocol (see `compliance/env/riscv_test.h`): the program ends with
//! the `exit` environment call; `a0 == 0` is a pass, otherwise
//! `a0 == (sub-test number << 1) | 1`, where the sub-test number is the first
//! argument of the `TEST_CASE(...)` that failed in `isa/rv64ui/<name>.S`.

mod common;

use std::error::Error;
use std::fmt;
use std::path::{Path, PathBuf};

use common::{ElfBuilder, RAM_BASE, Segment, code, insn};
use rv32_emu::bus::Bus;
use rv32_emu::cpu::Cpu;
use rv32_emu::devices::{SharedBuffer, Uart};
use rv32_emu::elf;
use rv32_emu::run::{Outcome, run};

/// The slowest test needs a few thousand instructions; this only guards
/// against a runaway program.
const MAX_STEPS: u64 = 1_000_000;

/// With `REQUIRE_RISCV_TESTS` set, fewer results than this means the build
/// step silently produced less than the full rv32ui suite.
const MIN_TESTS: usize = 40;

#[derive(Debug, PartialEq, Eq)]
enum Verdict {
    Pass,
    Fail { subtest: u32 },
    Timeout,
    Error(String),
}

impl fmt::Display for Verdict {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Pass => write!(f, "pass"),
            Self::Fail { subtest } => write!(f, "FAIL (sub-test {subtest})"),
            Self::Timeout => write!(f, "TIMEOUT (> {MAX_STEPS} instructions)"),
            Self::Error(message) => write!(f, "ERROR: {message}"),
        }
    }
}

/// Loads `image` into a fresh machine and runs it to completion.
/// Returns the verdict and the number of instructions executed.
fn run_image(image: &[u8]) -> (Verdict, u64) {
    let mut bus = match Bus::standard(0x10_0000, Uart::new(Box::new(SharedBuffer::new()))) {
        Ok(bus) => bus,
        Err(e) => return (Verdict::Error(e.to_string()), 0),
    };
    let entry = match elf::load(&mut bus, image) {
        Ok(entry) => entry,
        Err(e) => return (Verdict::Error(e.to_string()), 0),
    };
    let mut cpu = Cpu::new(entry);
    match run(&mut cpu, &mut bus, Some(MAX_STEPS)) {
        Ok(summary) => {
            let verdict = match summary.outcome {
                Outcome::Exit { code: 0 } => Verdict::Pass,
                Outcome::Exit { code } => Verdict::Fail { subtest: code >> 1 },
                Outcome::StepLimit => Verdict::Timeout,
                Outcome::Breakpoint => Verdict::Error("unexpected ebreak".into()),
            };
            (verdict, summary.steps)
        }
        Err(e) => (Verdict::Error(format!("{e} (pc = {:#010x})", cpu.pc)), 0),
    }
}

fn build_dir() -> PathBuf {
    std::env::var_os("RISCV_TESTS_BUILD").map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("target/riscv-tests/build"),
        PathBuf::from,
    )
}

/// All `rv32ui-*.elf` files in `dir`, sorted by name.
fn list_tests(dir: &Path) -> Vec<PathBuf> {
    let mut tests: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension().is_some_and(|ext| ext == "elf")
                && path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.starts_with("rv32ui-"))
        })
        .collect();
    tests.sort();
    tests
}

#[test]
fn official_rv32ui_tests_pass() -> Result<(), Box<dyn Error>> {
    let required = std::env::var_os("REQUIRE_RISCV_TESTS").is_some();
    let dir = build_dir();
    let tests = list_tests(&dir);

    if tests.is_empty() {
        if required {
            return Err(format!(
                "no rv32ui-*.elf files in {}; run compliance/build.sh",
                dir.display()
            )
            .into());
        }
        eprintln!(
            "skipped: no rv32ui tests in {} (run compliance/build.sh)",
            dir.display()
        );
        return Ok(());
    }

    let mut failures = Vec::new();
    println!("| test | result | instructions |");
    println!("|------|--------|--------------|");
    for path in &tests {
        let name = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or("?");
        let (verdict, steps) = match std::fs::read(path) {
            Ok(image) => run_image(&image),
            Err(e) => (Verdict::Error(format!("cannot read file: {e}")), 0),
        };
        println!("| {name} | {verdict} | {steps} |");
        if verdict != Verdict::Pass {
            failures.push(format!("{name}: {verdict}"));
        }
    }
    println!("{} of {} passed", tests.len() - failures.len(), tests.len());

    assert!(
        failures.is_empty(),
        "{} of {} rv32ui tests failed:\n  {}\n(the sub-test number is the first argument of the \
         failing TEST_CASE in isa/rv64ui/<name>.S)",
        failures.len(),
        tests.len(),
        failures.join("\n  ")
    );
    if required {
        assert!(
            tests.len() >= MIN_TESTS,
            "only {} tests found, expected at least {MIN_TESTS}",
            tests.len()
        );
    }
    Ok(())
}

// --- the runner itself ------------------------------------------------------
//
// A compliance runner that cannot fail is worthless, so check that it
// recognises each outcome. These use hand-built ELF files and need no toolchain.

fn program(words: &[u32]) -> Vec<u8> {
    ElfBuilder::riscv(RAM_BASE, vec![Segment::new(RAM_BASE, &code(words))]).build()
}

#[test]
fn runner_reports_a_pass() {
    // The same ending as RVTEST_PASS: exit(0).
    let (verdict, steps) = run_image(&program(&[insn::LI_A7_EXIT, insn::LI_A0_0, insn::ECALL]));
    assert_eq!(verdict, Verdict::Pass);
    assert_eq!(steps, 3);
}

#[test]
fn runner_decodes_the_failing_subtest_number() {
    // gp = 3 and exit((3 << 1) | 1) = exit(7), as RVTEST_FAIL does.
    let (verdict, _) = run_image(&program(&[
        0x0030_0193, // addi gp, x0, 3
        insn::LI_A7_EXIT,
        0x0070_0513, // addi a0, x0, 7
        insn::ECALL,
    ]));
    assert_eq!(verdict, Verdict::Fail { subtest: 3 });
}

#[test]
fn runner_reports_timeouts() {
    let (verdict, steps) = run_image(&program(&[insn::SPIN]));
    assert_eq!(verdict, Verdict::Timeout);
    assert_eq!(steps, MAX_STEPS);
}

#[test]
fn runner_reports_emulator_errors() {
    let (verdict, _) = run_image(&program(&[0x0000_0000]));
    assert!(
        matches!(&verdict, Verdict::Error(m) if m.contains("illegal instruction")),
        "{verdict:?}"
    );
    let (verdict, _) = run_image(b"not an ELF file");
    assert!(matches!(verdict, Verdict::Error(_)), "{verdict:?}");
}
