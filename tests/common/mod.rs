//! Shared helpers for the integration tests: a minimal ELF32 writer.
//!
//! Building ELF files by hand (instead of invoking a compiler) keeps these
//! tests independent of any toolchain, and lets them produce *malformed*
//! files on purpose.

// Each test crate uses a different subset of these helpers.
#![allow(dead_code)]

pub const EM_RISCV: u16 = 243;
pub const EM_X86_64: u16 = 62;
pub const ET_EXEC: u16 = 2;
pub const ET_DYN: u16 = 3;

pub const RAM_BASE: u32 = 0x8000_0000;

/// One `PT_LOAD` segment.
pub struct Segment {
    pub paddr: u32,
    pub data: Vec<u8>,
    /// Size in memory; anything above `data.len()` is zero-filled (.bss).
    pub memsz: u32,
}

impl Segment {
    pub fn new(paddr: u32, data: &[u8]) -> Self {
        Self {
            paddr,
            data: data.to_vec(),
            memsz: data.len() as u32,
        }
    }

    pub fn with_memsz(mut self, memsz: u32) -> Self {
        self.memsz = memsz;
        self
    }
}

/// Description of an ELF32 file; every field can be broken on purpose.
pub struct ElfBuilder {
    pub class: u8,
    pub data_encoding: u8,
    pub elf_type: u16,
    pub machine: u16,
    pub flags: u32,
    pub entry: u32,
    pub segments: Vec<Segment>,
}

impl ElfBuilder {
    /// A valid RV32I executable.
    pub fn riscv(entry: u32, segments: Vec<Segment>) -> Self {
        Self {
            class: 1,         // ELFCLASS32
            data_encoding: 1, // little-endian
            elf_type: ET_EXEC,
            machine: EM_RISCV,
            flags: 0,
            entry,
            segments,
        }
    }

    /// Serialises the file: ELF header, program headers, then segment data.
    pub fn build(&self) -> Vec<u8> {
        const EHDR_SIZE: u32 = 52;
        const PHDR_SIZE: u32 = 32;

        let mut out = Vec::new();
        // e_ident
        out.extend_from_slice(&[0x7f, b'E', b'L', b'F', self.class, self.data_encoding, 1]);
        out.extend_from_slice(&[0; 9]);
        out.extend_from_slice(&self.elf_type.to_le_bytes());
        out.extend_from_slice(&self.machine.to_le_bytes());
        out.extend_from_slice(&1u32.to_le_bytes()); // e_version
        out.extend_from_slice(&self.entry.to_le_bytes());
        out.extend_from_slice(&EHDR_SIZE.to_le_bytes()); // e_phoff
        out.extend_from_slice(&0u32.to_le_bytes()); // e_shoff
        out.extend_from_slice(&self.flags.to_le_bytes());
        out.extend_from_slice(&(EHDR_SIZE as u16).to_le_bytes()); // e_ehsize
        out.extend_from_slice(&(PHDR_SIZE as u16).to_le_bytes()); // e_phentsize
        out.extend_from_slice(&(self.segments.len() as u16).to_le_bytes()); // e_phnum
        out.extend_from_slice(&0u16.to_le_bytes()); // e_shentsize
        out.extend_from_slice(&0u16.to_le_bytes()); // e_shnum
        out.extend_from_slice(&0u16.to_le_bytes()); // e_shstrndx
        assert_eq!(out.len(), EHDR_SIZE as usize);

        let mut offset = EHDR_SIZE + PHDR_SIZE * self.segments.len() as u32;
        for seg in &self.segments {
            out.extend_from_slice(&1u32.to_le_bytes()); // PT_LOAD
            out.extend_from_slice(&offset.to_le_bytes()); // p_offset
            out.extend_from_slice(&seg.paddr.to_le_bytes()); // p_vaddr
            out.extend_from_slice(&seg.paddr.to_le_bytes()); // p_paddr
            out.extend_from_slice(&(seg.data.len() as u32).to_le_bytes()); // p_filesz
            out.extend_from_slice(&seg.memsz.to_le_bytes()); // p_memsz
            out.extend_from_slice(&7u32.to_le_bytes()); // p_flags = RWX
            out.extend_from_slice(&4u32.to_le_bytes()); // p_align
            offset += seg.data.len() as u32;
        }
        for seg in &self.segments {
            out.extend_from_slice(&seg.data);
        }
        out
    }
}

/// Machine code as little-endian bytes.
pub fn code(words: &[u32]) -> Vec<u8> {
    words.iter().flat_map(|w| w.to_le_bytes()).collect()
}

/// Hand-assembled instruction words used by several tests.
pub mod insn {
    pub const ECALL: u32 = 0x0000_0073;
    pub const EBREAK: u32 = 0x0010_0073;
    /// `jal x0, 0`: jump to itself forever.
    pub const SPIN: u32 = 0x0000_006f;
    /// `addi a7, x0, 93` (exit call number).
    pub const LI_A7_EXIT: u32 = 0x05d0_0893;
    /// `addi a0, x0, 0`.
    pub const LI_A0_0: u32 = 0x0000_0513;
    /// `addi a0, x0, 42`.
    pub const LI_A0_42: u32 = 0x02a0_0513;
    /// `addi a7, x0, 64` (not an implemented call).
    pub const LI_A7_64: u32 = 0x0400_0893;
    /// `lui a1, 0x10000` (a1 = UART base).
    pub const LUI_A1_UART: u32 = 0x1000_05b7;
    /// `addi a2, x0, 'A'`.
    pub const LI_A2_A: u32 = 0x0410_0613;
    /// `sb a2, 0(a1)` (print the byte).
    pub const SB_A2_A1: u32 = 0x00c5_8023;
}
