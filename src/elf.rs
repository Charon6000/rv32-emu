//! ELF loader.
//!
//! [`load`] copies the loadable segments (`PT_LOAD`) of a 32-bit little-endian
//! RISC-V ELF executable into memory and returns the entry point.
//!
//! Parsing is done by the [`object`] crate; this module decides what is
//! acceptable and what to do with it:
//!
//! - only `ET_EXEC` files for `EM_RISCV` are accepted (no shared objects),
//! - files that use the compressed extension or a hard-float ABI are rejected
//!   up front, because this emulator would otherwise fail much later with a
//!   confusing "illegal instruction",
//! - each segment is placed at its **physical** address (`p_paddr`), which is
//!   where a loader puts code on a bare-metal target; for firmware linked
//!   to run from RAM it equals the virtual address.
//!
//! Bytes are written through the [`Memory`] trait, so the loader works with
//! any memory (the real [`crate::bus::Bus`], or a test double) and fails with
//! the usual [`Error::Unmapped`] if a segment does not fit in RAM.

use object::Endianness;
use object::elf::{EF_RISCV_FLOAT_ABI, EF_RISCV_RVC, EM_RISCV, ET_EXEC, FileHeader32, PT_LOAD};
use object::read::elf::{ElfFile32, FileHeader, ProgramHeader};

use crate::bus::{Memory, Width};
use crate::error::{Error, Result};

/// Shorthand for building an [`Error::InvalidElf`].
fn invalid(reason: impl Into<String>) -> Error {
    Error::InvalidElf(reason.into())
}

/// Loads the ELF executable in `image` into `mem` and returns its entry point.
///
/// # Errors
///
/// - [`Error::InvalidElf`] if `image` is not a supported ELF file (not ELF,
///   wrong class/endianness/machine/type, uses the C extension or a hard-float
///   ABI, has no loadable segment, or a segment is malformed),
/// - [`Error::Unmapped`] (or any other error from `mem`) if a segment does not
///   fit in the mapped memory.
pub fn load<M: Memory>(mem: &mut M, image: &[u8]) -> Result<u32> {
    // Look at the identification bytes first: parsing the rest of a
    // big-endian file as little-endian would only produce a confusing error.
    let ident = FileHeader32::<Endianness>::parse(image).map_err(|e| invalid(e.to_string()))?;
    if !ident.is_little_endian() {
        return Err(invalid("big-endian files are not supported"));
    }

    let file = ElfFile32::<Endianness>::parse(image).map_err(|e| invalid(e.to_string()))?;
    let endian = file.endian();
    let header = file.elf_header();

    if header.e_type(endian) != ET_EXEC {
        return Err(invalid("not an executable (expected ET_EXEC)"));
    }
    if header.e_machine(endian) != EM_RISCV {
        return Err(invalid("not a RISC-V file"));
    }
    let flags = header.e_flags(endian);
    if flags.0 & EF_RISCV_RVC.0 != 0 {
        return Err(invalid(
            "uses the compressed (C) extension, which is not supported; build with -march=rv32i",
        ));
    }
    if flags.0 & EF_RISCV_FLOAT_ABI != 0 {
        return Err(invalid(
            "uses a hard-float ABI, which is not supported; build with -mabi=ilp32",
        ));
    }

    let mut loaded_segments = 0usize;
    for ph in file.elf_program_headers() {
        if ph.p_type(endian) != PT_LOAD {
            continue;
        }
        let addr = ph.p_paddr(endian);
        let file_size = ph.p_filesz(endian);
        let mem_size = ph.p_memsz(endian);

        if file_size > mem_size {
            return Err(invalid(
                "segment's file size is larger than its memory size",
            ));
        }
        if u64::from(addr) + u64::from(mem_size) > 1 << 32 {
            return Err(invalid("segment runs past the end of the address space"));
        }
        let data = ph
            .data(endian, image)
            .map_err(|()| invalid("segment data lies outside the file"))?;

        // File-backed part...
        for (i, byte) in (0u32..).zip(data) {
            mem.store(addr + i, Width::Byte, u32::from(*byte))?;
        }
        // ...and the zero-initialised tail (.bss).
        for i in file_size..mem_size {
            mem.store(addr + i, Width::Byte, 0)?;
        }
        loaded_segments += 1;
    }
    if loaded_segments == 0 {
        return Err(invalid("no loadable segments"));
    }

    Ok(header.e_entry(endian))
}
