//! `rvemu`: command-line front end for the emulator.
//!
//! ```text
//! rvemu run firmware.elf [--max-steps N] [--ram-mib M] [--trace]
//! ```
//!
//! The process exit status is the program's own exit code (the low 8 bits of
//! `a0` at `exit`). Emulator-level conditions use these statuses instead:
//!
//! | Status | Meaning                                                  |
//! |--------|----------------------------------------------------------|
//! | 1      | emulator error (bad file, illegal instruction, ...)      |
//! | 2      | invalid command line (reported by `clap`)                |
//! | 124    | `--max-steps` reached (same as coreutils `timeout`)      |
//! | 133    | the program executed `ebreak` (128 + SIGTRAP)            |

use std::fs;
use std::io::{LineWriter, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Args, Parser, Subcommand};
use rv32_emu::bus::Bus;
use rv32_emu::cpu::Cpu;
use rv32_emu::devices::Uart;
use rv32_emu::elf;
use rv32_emu::run::{Outcome, run, run_traced};

const EXIT_ERROR: u8 = 1;
const EXIT_STEP_LIMIT: u8 = 124;
const EXIT_BREAKPOINT: u8 = 133;

const MIB: u32 = 1024 * 1024;

#[derive(Parser)]
#[command(version, about = "A small RISC-V (RV32I) emulator")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Run an RV32I ELF executable
    Run(RunArgs),
}

#[derive(Args)]
struct RunArgs {
    /// Path to the ELF executable
    elf: PathBuf,

    /// Stop after this many instructions (exit status 124)
    #[arg(long, value_name = "N")]
    max_steps: Option<u64>,

    /// Amount of RAM, in MiB
    #[arg(long, value_name = "MIB", default_value_t = 16)]
    ram_mib: u32,

    /// Print every executed instruction (PC, disassembly, effects) to stderr
    #[arg(long)]
    trace: bool,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let result = match cli.command {
        Command::Run(args) => run_command(&args),
    };
    match result {
        Ok(code) => code,
        Err(message) => {
            eprintln!("rvemu: {message}");
            ExitCode::from(EXIT_ERROR)
        }
    }
}

fn run_command(args: &RunArgs) -> Result<ExitCode, String> {
    let image =
        fs::read(&args.elf).map_err(|e| format!("cannot read {}: {e}", args.elf.display()))?;

    let ram_size = args
        .ram_mib
        .checked_mul(MIB)
        .ok_or_else(|| format!("--ram-mib {} is too large", args.ram_mib))?;
    let mut bus = Bus::standard(ram_size, Uart::stdout()).map_err(|e| e.to_string())?;

    let entry = elf::load(&mut bus, &image).map_err(|e| format!("{}: {e}", args.elf.display()))?;

    let mut cpu = Cpu::new(entry);
    let result = if args.trace {
        // stderr keeps stdout clean for the program's UART output. Write
        // errors (e.g. a closed pipe) must not change the program's run.
        let mut err = LineWriter::new(std::io::stderr().lock());
        run_traced(&mut cpu, &mut bus, args.max_steps, |record| {
            let _ = writeln!(err, "{record}");
        })
    } else {
        run(&mut cpu, &mut bus, args.max_steps)
    };
    let summary = result.map_err(|e| format!("{e} (pc = {:#010x})", cpu.pc))?;

    Ok(match summary.outcome {
        Outcome::Exit { code } => ExitCode::from((code & 0xff) as u8),
        Outcome::StepLimit => {
            eprintln!(
                "rvemu: stopped after {} instructions (--max-steps)",
                summary.steps
            );
            ExitCode::from(EXIT_STEP_LIMIT)
        }
        Outcome::Breakpoint => {
            eprintln!("rvemu: ebreak at pc = {:#010x}", cpu.pc.wrapping_sub(4));
            ExitCode::from(EXIT_BREAKPOINT)
        }
    })
}
