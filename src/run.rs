//! Running a program: the step loop and the tiny environment-call interface.
//!
//! [`run`] keeps calling [`Cpu::step`] until the program asks to stop. The
//! only environment call implemented is **exit**, using the same convention
//! as the RISC-V Linux ABI and most bare-metal runtimes:
//!
//! | Register | Meaning                  |
//! |----------|--------------------------|
//! | `a7`     | call number, `93` = exit |
//! | `a0`     | exit code                |
//!
//! Anything else is reported as [`Error::UnsupportedEcall`], so a program
//! cannot silently rely on a call that does nothing.

use crate::bus::Memory;
use crate::cpu::{Cpu, StepEvent};
use crate::error::{Error, Result};
use crate::trace::{TraceRecord, step_traced};

/// `a7` value of the `exit` environment call.
pub const SYS_EXIT: u32 = 93;

/// Register `a0` (x10): first argument / return value.
const A0: u8 = 10;
/// Register `a7` (x17): environment-call number.
const A7: u8 = 17;

/// Why [`run`] stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// The program called `exit` with this code.
    Exit {
        /// Value of `a0` at the time of the call.
        code: u32,
    },
    /// The program executed `ebreak`.
    Breakpoint,
    /// The instruction limit was reached before the program finished.
    StepLimit,
}

/// Result of a completed [`run`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Summary {
    /// Why the run stopped.
    pub outcome: Outcome,
    /// Number of instructions executed (including the final `ecall`/`ebreak`).
    pub steps: u64,
}

/// Runs `cpu` against `mem` until the program exits, hits `ebreak`, or has
/// executed `max_steps` instructions (`None` means no limit).
///
/// # Errors
///
/// Any error from [`Cpu::step`] (illegal instruction, unmapped access,
/// misaligned jump), or [`Error::UnsupportedEcall`]. On error `cpu.pc` still
/// points at the failing instruction, except for an unsupported `ecall`,
/// where it points just past it.
pub fn run<M: Memory>(cpu: &mut Cpu, mem: &mut M, max_steps: Option<u64>) -> Result<Summary> {
    run_loop(cpu, mem, max_steps, |cpu, mem| cpu.step(mem))
}

/// Like [`run`], but calls `on_step` with a [`TraceRecord`] after every
/// executed instruction (including the final `ecall`/`ebreak`).
///
/// # Errors
///
/// The same as [`run`]. The instruction that fails is not reported.
pub fn run_traced<M: Memory>(
    cpu: &mut Cpu,
    mem: &mut M,
    max_steps: Option<u64>,
    mut on_step: impl FnMut(&TraceRecord),
) -> Result<Summary> {
    run_loop(cpu, mem, max_steps, |cpu, mem| {
        let (event, record) = step_traced(cpu, mem)?;
        on_step(&record);
        Ok(event)
    })
}

fn run_loop<M: Memory>(
    cpu: &mut Cpu,
    mem: &mut M,
    max_steps: Option<u64>,
    mut step: impl FnMut(&mut Cpu, &mut M) -> Result<StepEvent>,
) -> Result<Summary> {
    let mut steps: u64 = 0;
    loop {
        if max_steps.is_some_and(|limit| steps >= limit) {
            return Ok(Summary {
                outcome: Outcome::StepLimit,
                steps,
            });
        }
        let event = step(cpu, mem)?;
        steps += 1;
        match event {
            StepEvent::Executed => {}
            StepEvent::Ebreak => {
                return Ok(Summary {
                    outcome: Outcome::Breakpoint,
                    steps,
                });
            }
            StepEvent::Ecall => match cpu.reg(A7) {
                SYS_EXIT => {
                    return Ok(Summary {
                        outcome: Outcome::Exit { code: cpu.reg(A0) },
                        steps,
                    });
                }
                number => return Err(Error::UnsupportedEcall { number }),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{self as t, BASE, TestMemory};

    fn setup(program: &[u32]) -> (Cpu, TestMemory) {
        (Cpu::new(BASE), TestMemory::with_program(program))
    }

    /// `exit(code)` for a small non-negative code.
    fn exit_with(code: i32) -> [u32; 3] {
        [t::addi(17, 0, 93), t::addi(10, 0, code), t::ECALL]
    }

    #[test]
    fn exit_returns_a0_and_counts_every_instruction() -> Result<()> {
        let (mut cpu, mut mem) = setup(&exit_with(42));
        let summary = run(&mut cpu, &mut mem, None)?;
        assert_eq!(summary.outcome, Outcome::Exit { code: 42 });
        assert_eq!(summary.steps, 3);
        Ok(())
    }

    #[test]
    fn exit_code_is_the_full_register_value() -> Result<()> {
        let program = [
            t::addi(17, 0, 93),
            t::addi(10, 0, -1), // a0 = 0xffff_ffff
            t::ECALL,
        ];
        let (mut cpu, mut mem) = setup(&program);
        assert_eq!(
            run(&mut cpu, &mut mem, None)?.outcome,
            Outcome::Exit { code: u32::MAX }
        );
        Ok(())
    }

    #[test]
    fn step_limit_stops_an_infinite_loop() -> Result<()> {
        let (mut cpu, mut mem) = setup(&[t::jal(0, 0)]); // jump to self
        let summary = run(&mut cpu, &mut mem, Some(5))?;
        assert_eq!(summary.outcome, Outcome::StepLimit);
        assert_eq!(summary.steps, 5);
        Ok(())
    }

    #[test]
    fn zero_step_limit_executes_nothing() -> Result<()> {
        let (mut cpu, mut mem) = setup(&exit_with(0));
        let summary = run(&mut cpu, &mut mem, Some(0))?;
        assert_eq!(summary.outcome, Outcome::StepLimit);
        assert_eq!(summary.steps, 0);
        assert_eq!(cpu.pc, BASE);
        Ok(())
    }

    #[test]
    fn limit_is_inclusive_of_the_final_instruction() -> Result<()> {
        // Exactly 3 instructions are needed: a limit of 3 is enough...
        let (mut cpu, mut mem) = setup(&exit_with(7));
        assert_eq!(
            run(&mut cpu, &mut mem, Some(3))?.outcome,
            Outcome::Exit { code: 7 }
        );
        // ...a limit of 2 stops before the ecall runs.
        let (mut cpu, mut mem) = setup(&exit_with(7));
        let summary = run(&mut cpu, &mut mem, Some(2))?;
        assert_eq!(summary.outcome, Outcome::StepLimit);
        assert_eq!(summary.steps, 2);
        Ok(())
    }

    #[test]
    fn ebreak_stops_the_run() -> Result<()> {
        let (mut cpu, mut mem) = setup(&[t::addi(1, 0, 1), t::EBREAK]);
        let summary = run(&mut cpu, &mut mem, None)?;
        assert_eq!(summary.outcome, Outcome::Breakpoint);
        assert_eq!(summary.steps, 2);
        assert_eq!(cpu.pc, BASE + 8);
        Ok(())
    }

    #[test]
    fn unknown_ecall_is_an_error() {
        let program = [t::addi(17, 0, 64), t::ECALL];
        let (mut cpu, mut mem) = setup(&program);
        assert_eq!(
            run(&mut cpu, &mut mem, None),
            Err(Error::UnsupportedEcall { number: 64 })
        );
    }

    #[test]
    fn cpu_errors_propagate_and_leave_pc_on_the_faulting_instruction() {
        let (mut cpu, mut mem) = setup(&[t::addi(1, 0, 1), 0x0000_0000]);
        assert_eq!(
            run(&mut cpu, &mut mem, None),
            Err(Error::IllegalInstruction { word: 0 })
        );
        assert_eq!(cpu.pc, BASE + 4);
    }
}
