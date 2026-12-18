//! Runs the real C firmware (built by `make -C firmware`) in the emulator.
//!
//! These tests need a RISC-V compiler. If the ELF files have not been built
//! they are skipped with a message, so `cargo test` still works on a machine
//! without a toolchain. CI sets `REQUIRE_FIRMWARE=1`, which turns "not built"
//! into a failure so the check can never silently pass without running.

use std::error::Error;
use std::path::PathBuf;
use std::process::{Command, Output};

/// Runs `firmware/build/<name>.elf`; `None` means it was skipped.
fn run_firmware(name: &str) -> Result<Option<Output>, Box<dyn Error>> {
    let elf: PathBuf = [env!("CARGO_MANIFEST_DIR"), "firmware", "build", name]
        .iter()
        .collect::<PathBuf>()
        .with_extension("elf");

    if !elf.exists() {
        if std::env::var_os("REQUIRE_FIRMWARE").is_some() {
            return Err(format!("{} is missing; run `make -C firmware`", elf.display()).into());
        }
        eprintln!(
            "skipped: {} not built (run `make -C firmware`)",
            elf.display()
        );
        return Ok(None);
    }

    let output = Command::new(env!("CARGO_BIN_EXE_rvemu"))
        .arg("run")
        .arg(&elf)
        .output()?;
    Ok(Some(output))
}

#[test]
fn hello_prints_a_greeting() -> Result<(), Box<dyn Error>> {
    let Some(output) = run_firmware("hello")? else {
        return Ok(());
    };
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "Hello from RISC-V!\n"
    );
    Ok(())
}

#[test]
fn fibonacci_matches_a_reference_computed_on_the_host() -> Result<(), Box<dyn Error>> {
    let Some(output) = run_firmware("fibonacci")? else {
        return Ok(());
    };

    let (mut a, mut b) = (0u32, 1u32);
    let mut expected = String::new();
    for i in 0..=20 {
        expected.push_str(&format!("fib({i}) = {a}\n"));
        (a, b) = (b, a + b);
    }

    assert_eq!(output.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&output.stdout), expected);
    Ok(())
}

#[test]
fn return_value_of_main_becomes_the_exit_status() -> Result<(), Box<dyn Error>> {
    let Some(output) = run_firmware("exitcode")? else {
        return Ok(());
    };
    assert_eq!(output.status.code(), Some(42));
    assert!(output.stdout.is_empty());
    Ok(())
}
