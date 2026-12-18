//! Integration tests for `rv32_emu::elf::load`, using hand-built ELF files.

mod common;

use common::{
    EM_X86_64, ET_DYN, ElfBuilder, RAM_BASE, Segment, code,
    insn::{ECALL, LI_A0_42},
};
use rv32_emu::bus::{Bus, Memory, Width};
use rv32_emu::devices::{SharedBuffer, Uart};
use rv32_emu::elf::load;
use rv32_emu::error::{Error, Result};

fn bus() -> Result<Bus> {
    Bus::standard(0x1000, Uart::new(Box::new(SharedBuffer::new())))
}

/// Asserts that `result` is an `InvalidElf` error whose message contains `needle`.
fn assert_invalid(result: Result<u32>, needle: &str) {
    match result {
        Err(Error::InvalidElf(message)) => assert!(
            message.contains(needle),
            "message {message:?} does not contain {needle:?}"
        ),
        other => panic!("expected InvalidElf containing {needle:?}, got {other:?}"),
    }
}

#[test]
fn loads_a_segment_and_returns_the_entry_point() -> Result<()> {
    let mut bus = bus()?;
    let image = ElfBuilder::riscv(
        RAM_BASE + 4,
        vec![Segment::new(RAM_BASE, &[1, 2, 3, 4, 5, 6, 7, 8])],
    )
    .build();

    assert_eq!(load(&mut bus, &image)?, RAM_BASE + 4);
    assert_eq!(bus.load(RAM_BASE, Width::Word)?, 0x0403_0201);
    assert_eq!(bus.load(RAM_BASE + 4, Width::Word)?, 0x0807_0605);
    Ok(())
}

#[test]
fn zero_fills_the_part_of_a_segment_beyond_its_file_data() -> Result<()> {
    let mut bus = bus()?;
    // Dirty the memory first, so "zero" cannot just mean "untouched".
    for offset in (0..16).step_by(4) {
        bus.store(RAM_BASE + offset, Width::Word, 0xffff_ffff)?;
    }
    let image = ElfBuilder::riscv(
        RAM_BASE,
        vec![Segment::new(RAM_BASE, &[0xaa, 0xbb]).with_memsz(12)],
    )
    .build();

    load(&mut bus, &image)?;
    assert_eq!(bus.load(RAM_BASE, Width::Half)?, 0xbbaa);
    assert_eq!(bus.load(RAM_BASE + 2, Width::Word)?, 0);
    assert_eq!(bus.load(RAM_BASE + 8, Width::Word)?, 0);
    // The byte just past memsz is untouched.
    assert_eq!(bus.load(RAM_BASE + 12, Width::Word)?, 0xffff_ffff);
    Ok(())
}

#[test]
fn loads_several_segments() -> Result<()> {
    let mut bus = bus()?;
    let image = ElfBuilder::riscv(
        RAM_BASE,
        vec![
            Segment::new(RAM_BASE, &[1, 0, 0, 0]),
            Segment::new(RAM_BASE + 0x100, &[2, 0, 0, 0]),
        ],
    )
    .build();

    load(&mut bus, &image)?;
    assert_eq!(bus.load(RAM_BASE, Width::Word)?, 1);
    assert_eq!(bus.load(RAM_BASE + 0x100, Width::Word)?, 2);
    Ok(())
}

#[test]
fn rejects_files_that_are_not_elf() -> Result<()> {
    let mut bus = bus()?;
    assert_invalid(load(&mut bus, b""), "");
    assert_invalid(load(&mut bus, b"hello, this is not an ELF file at all"), "");
    Ok(())
}

#[test]
fn rejects_64_bit_files() -> Result<()> {
    let mut builder = ElfBuilder::riscv(RAM_BASE, vec![Segment::new(RAM_BASE, &[0; 4])]);
    builder.class = 2; // ELFCLASS64
    assert_invalid(load(&mut bus()?, &builder.build()), "");
    Ok(())
}

#[test]
fn rejects_big_endian_files() -> Result<()> {
    let mut builder = ElfBuilder::riscv(RAM_BASE, vec![Segment::new(RAM_BASE, &[0; 4])]);
    builder.data_encoding = 2; // ELFDATA2MSB
    assert_invalid(load(&mut bus()?, &builder.build()), "big-endian");
    Ok(())
}

#[test]
fn rejects_other_architectures() -> Result<()> {
    let mut builder = ElfBuilder::riscv(RAM_BASE, vec![Segment::new(RAM_BASE, &[0; 4])]);
    builder.machine = EM_X86_64;
    assert_invalid(load(&mut bus()?, &builder.build()), "RISC-V");
    Ok(())
}

#[test]
fn rejects_shared_objects() -> Result<()> {
    let mut builder = ElfBuilder::riscv(RAM_BASE, vec![Segment::new(RAM_BASE, &[0; 4])]);
    builder.elf_type = ET_DYN;
    assert_invalid(load(&mut bus()?, &builder.build()), "ET_EXEC");
    Ok(())
}

#[test]
fn rejects_the_compressed_extension_with_a_helpful_message() -> Result<()> {
    let mut builder = ElfBuilder::riscv(RAM_BASE, vec![Segment::new(RAM_BASE, &[0; 4])]);
    builder.flags = 0x1; // EF_RISCV_RVC
    assert_invalid(load(&mut bus()?, &builder.build()), "compressed");
    Ok(())
}

#[test]
fn rejects_hard_float_abis() -> Result<()> {
    for flags in [0x2, 0x4, 0x6] {
        let mut builder = ElfBuilder::riscv(RAM_BASE, vec![Segment::new(RAM_BASE, &[0; 4])]);
        builder.flags = flags;
        assert_invalid(load(&mut bus()?, &builder.build()), "hard-float");
    }
    Ok(())
}

#[test]
fn rejects_files_without_loadable_segments() -> Result<()> {
    let image = ElfBuilder::riscv(RAM_BASE, vec![]).build();
    assert_invalid(load(&mut bus()?, &image), "no loadable segments");
    Ok(())
}

#[test]
fn rejects_segments_whose_file_size_exceeds_the_memory_size() -> Result<()> {
    let image = ElfBuilder::riscv(
        RAM_BASE,
        vec![Segment::new(RAM_BASE, &[0; 8]).with_memsz(4)],
    )
    .build();
    assert_invalid(load(&mut bus()?, &image), "file size");
    Ok(())
}

#[test]
fn rejects_truncated_files() -> Result<()> {
    let mut image = ElfBuilder::riscv(RAM_BASE, vec![Segment::new(RAM_BASE, &[7; 64])]).build();
    image.truncate(image.len() - 10); // segment data now runs past the end
    assert_invalid(load(&mut bus()?, &image), "outside the file");
    Ok(())
}

#[test]
fn rejects_segments_that_wrap_around_the_address_space() -> Result<()> {
    let image = ElfBuilder::riscv(
        0xffff_fff0,
        vec![Segment::new(0xffff_fff0, &[0; 4]).with_memsz(0x20)],
    )
    .build();
    assert_invalid(load(&mut bus()?, &image), "address space");
    Ok(())
}

#[test]
fn segments_outside_ram_fail_with_an_unmapped_error() -> Result<()> {
    let image = ElfBuilder::riscv(0, vec![Segment::new(0x0000_1000, &[0; 4])]).build();
    assert_eq!(
        load(&mut bus()?, &image),
        Err(Error::Unmapped { addr: 0x0000_1000 })
    );
    Ok(())
}

#[test]
fn segments_that_do_not_fit_in_ram_fail_with_an_unmapped_error() -> Result<()> {
    // The test bus has 0x1000 bytes of RAM; this segment's last byte is past it.
    let image =
        ElfBuilder::riscv(RAM_BASE, vec![Segment::new(RAM_BASE + 0xff0, &[1; 0x20])]).build();
    assert_eq!(
        load(&mut bus()?, &image),
        Err(Error::Unmapped {
            addr: RAM_BASE + 0x1000
        })
    );
    Ok(())
}

#[test]
fn a_loaded_program_can_be_executed() -> Result<()> {
    use rv32_emu::cpu::Cpu;
    use rv32_emu::run::{Outcome, run};

    let mut bus = bus()?;
    let image = ElfBuilder::riscv(
        RAM_BASE,
        vec![Segment::new(
            RAM_BASE,
            &code(&[common::insn::LI_A7_EXIT, LI_A0_42, ECALL]),
        )],
    )
    .build();

    let entry = load(&mut bus, &image)?;
    let mut cpu = Cpu::new(entry);
    let summary = run(&mut cpu, &mut bus, Some(100))?;
    assert_eq!(summary.outcome, Outcome::Exit { code: 42 });
    Ok(())
}
