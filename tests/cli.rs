//! End-to-end tests of the `rvemu` binary on hand-built ELF files.

mod common;

use std::error::Error;
use std::path::PathBuf;
use std::process::{Command, Output};

use common::{ElfBuilder, RAM_BASE, Segment, code, insn::*};

/// A file in the temp directory that is removed when dropped.
struct TempFile(PathBuf);

impl TempFile {
    fn new(name: &str, contents: &[u8]) -> Result<Self, Box<dyn Error>> {
        let path = std::env::temp_dir().join(format!("rvemu-{}-{name}", std::process::id()));
        std::fs::write(&path, contents)?;
        Ok(Self(path))
    }

    fn elf(name: &str, words: &[u32]) -> Result<Self, Box<dyn Error>> {
        let image = ElfBuilder::riscv(RAM_BASE, vec![Segment::new(RAM_BASE, &code(words))]).build();
        Self::new(name, &image)
    }
}

impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn rvemu(args: &[&str], file: Option<&TempFile>) -> Result<Output, Box<dyn Error>> {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rvemu"));
    command.args(args);
    if let Some(file) = file {
        command.arg(&file.0);
    }
    Ok(command.output()?)
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn exit_code_of_the_program_becomes_the_exit_status() -> Result<(), Box<dyn Error>> {
    let elf = TempFile::elf("exit42.elf", &[LI_A7_EXIT, LI_A0_42, ECALL])?;
    let output = rvemu(&["run"], Some(&elf))?;
    assert_eq!(output.status.code(), Some(42));
    assert!(output.stdout.is_empty());
    Ok(())
}

#[test]
fn uart_output_goes_to_stdout() -> Result<(), Box<dyn Error>> {
    let elf = TempFile::elf(
        "print_a.elf",
        &[LUI_A1_UART, LI_A2_A, SB_A2_A1, LI_A7_EXIT, LI_A0_0, ECALL],
    )?;
    let output = rvemu(&["run"], Some(&elf))?;
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(output.stdout, b"A");
    Ok(())
}

#[test]
fn max_steps_stops_an_infinite_loop_with_status_124() -> Result<(), Box<dyn Error>> {
    let elf = TempFile::elf("spin.elf", &[SPIN])?;
    let output = rvemu(&["run", "--max-steps", "1000"], Some(&elf))?;
    // The path argument is appended last, after the options.
    assert_eq!(output.status.code(), Some(124));
    assert!(stderr(&output).contains("1000 instructions"));
    Ok(())
}

#[test]
fn ebreak_exits_with_status_133() -> Result<(), Box<dyn Error>> {
    let elf = TempFile::elf("ebreak.elf", &[EBREAK])?;
    let output = rvemu(&["run"], Some(&elf))?;
    assert_eq!(output.status.code(), Some(133));
    assert!(stderr(&output).contains("0x80000000"));
    Ok(())
}

#[test]
fn illegal_instruction_is_reported_with_the_pc() -> Result<(), Box<dyn Error>> {
    let elf = TempFile::elf("illegal.elf", &[0x0000_0000])?;
    let output = rvemu(&["run"], Some(&elf))?;
    assert_eq!(output.status.code(), Some(1));
    let message = stderr(&output);
    assert!(message.contains("illegal instruction"), "{message}");
    assert!(message.contains("pc = 0x80000000"), "{message}");
    Ok(())
}

#[test]
fn unsupported_ecall_is_reported() -> Result<(), Box<dyn Error>> {
    let elf = TempFile::elf("badcall.elf", &[LI_A7_64, ECALL])?;
    let output = rvemu(&["run"], Some(&elf))?;
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("unsupported ecall 64"));
    Ok(())
}

#[test]
fn missing_file_is_reported() -> Result<(), Box<dyn Error>> {
    let output = rvemu(&["run", "/nonexistent/firmware.elf"], None)?;
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("cannot read"));
    Ok(())
}

#[test]
fn a_file_that_is_not_elf_is_rejected() -> Result<(), Box<dyn Error>> {
    let file = TempFile::new("garbage.elf", b"definitely not an ELF")?;
    let output = rvemu(&["run"], Some(&file))?;
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("invalid ELF"));
    Ok(())
}

#[test]
fn too_little_ram_for_the_program_is_reported() -> Result<(), Box<dyn Error>> {
    // The segment sits 2 MiB into RAM, but we only give the machine 1 MiB.
    let image = ElfBuilder::riscv(
        RAM_BASE + 0x20_0000,
        vec![Segment::new(RAM_BASE + 0x20_0000, &code(&[ECALL]))],
    )
    .build();
    let file = TempFile::new("far.elf", &image)?;
    let output = rvemu(&["run", "--ram-mib", "1"], Some(&file))?;
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("unmapped memory access"));
    Ok(())
}

#[test]
fn bad_command_lines_are_rejected_by_clap() -> Result<(), Box<dyn Error>> {
    let output = rvemu(&["run"], None)?; // missing the ELF path
    assert_eq!(output.status.code(), Some(2));
    let output = rvemu(&["frobnicate"], None)?;
    assert_eq!(output.status.code(), Some(2));
    Ok(())
}

#[test]
fn help_mentions_the_run_command() -> Result<(), Box<dyn Error>> {
    let output = rvemu(&["--help"], None)?;
    assert_eq!(output.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&output.stdout).contains("run"));
    Ok(())
}

#[test]
fn trace_goes_to_stderr_and_leaves_stdout_alone() -> Result<(), Box<dyn Error>> {
    let elf = TempFile::elf(
        "trace.elf",
        &[LUI_A1_UART, LI_A2_A, SB_A2_A1, LI_A7_EXIT, LI_A0_0, ECALL],
    )?;
    let output = rvemu(&["run", "--trace"], Some(&elf))?;
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(output.stdout, b"A");
    let expected = "\
80000000  100005b7  lui a1, 0x10000               a1=0x10000000
80000004  04100613  addi a2, zero, 65             a2=0x00000041
80000008  00c58023  sb a2, 0(a1)                  [0x10000000] <- 0x41
8000000c  05d00893  addi a7, zero, 93             a7=0x0000005d
80000010  00000513  addi a0, zero, 0              a0=0x00000000
80000014  00000073  ecall
";
    assert_eq!(stderr(&output), expected);
    Ok(())
}

#[test]
fn without_trace_stderr_is_empty() -> Result<(), Box<dyn Error>> {
    let elf = TempFile::elf("notrace.elf", &[LI_A7_EXIT, LI_A0_0, ECALL])?;
    let output = rvemu(&["run"], Some(&elf))?;
    assert!(output.stderr.is_empty());
    Ok(())
}
