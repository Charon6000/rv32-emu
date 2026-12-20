//! Differential test of the disassembler against `llvm-objdump`.
//!
//! Every instruction in the firmware and riscv-tests ELF files is disassembled
//! twice, once by this crate (`Display for Instruction`) and once by
//! `llvm-objdump -d -M no-aliases`, and the two texts must agree after a small
//! normalisation (numbers are compared by value, absolute branch/`jal` targets
//! are turned into offsets, and `fence` operands are ignored).
//!
//! Skipped (with a message) when `llvm-objdump` or the ELF files are missing.
//! With `REQUIRE_OBJDUMP` set, that is an error instead.

use std::collections::BTreeSet;
use std::error::Error;
use std::path::{Path, PathBuf};
use std::process::Command;

use rv32_emu::decode::decode;

type TestResult = Result<(), Box<dyn Error>>;

fn elf_files() -> Vec<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    for dir in ["firmware/build", "target/riscv-tests/build"] {
        let Ok(entries) = std::fs::read_dir(root.join(dir)) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().is_some_and(|e| e == "elf") {
                files.push(path);
            }
        }
    }
    files.sort();
    files
}

/// Parses an integer token (`0x1f`, `-16`, `42`) into a value modulo 2^32.
fn parse_int(token: &str) -> Option<u32> {
    let (negative, digits) = token
        .strip_prefix('-')
        .map_or((false, token), |rest| (true, rest));
    let value = match digits.strip_prefix("0x") {
        Some(hex) => u64::from_str_radix(hex, 16).ok()?,
        None => digits.parse::<u64>().ok()?,
    };
    let value = value as u32;
    Some(if negative {
        value.wrapping_neg()
    } else {
        value
    })
}

/// Rewrites every standalone integer in `text` as `{value:#x}` (mod 2^32).
/// Digits that belong to a register name (`a0`, `s11`) are left alone.
fn normalise_numbers(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let prev_alnum = i > 0 && chars[i - 1].is_ascii_alphanumeric();
        let starts_number = !prev_alnum
            && (c.is_ascii_digit()
                || (c == '-' && chars.get(i + 1).is_some_and(char::is_ascii_digit)));
        if starts_number {
            let mut j = i + 1;
            while j < chars.len() && chars[j].is_ascii_alphanumeric() {
                j += 1;
            }
            let token: String = chars[i..j].iter().collect();
            match parse_int(&token) {
                Some(v) => out.push_str(&format!("{v:#x}")),
                None => out.push_str(&token),
            }
            i = j;
        } else {
            out.push(c);
            i += 1;
        }
    }
    out
}

/// Turns one `llvm-objdump` instruction text into the form `Display` produces.
fn normalise_objdump(addr: u32, text: &str) -> String {
    let text = text.split('#').next().unwrap_or("");
    let text = match text.find('<') {
        Some(i) => &text[..i],
        None => text,
    };
    let words = text.split_whitespace().collect::<Vec<_>>();
    let (mnemonic, rest) = words.split_first().map_or(("", &[][..]), |(m, r)| (*m, r));
    let operands = rest.join(" ");
    let mut operands: Vec<String> = operands
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    if mnemonic == "fence" {
        return "fence".to_string();
    }
    let is_pc_relative = mnemonic == "jal" || (mnemonic.starts_with('b') && mnemonic.len() <= 4);
    if is_pc_relative
        && let Some(last) = operands.last_mut()
        && let Some(target) = parse_int(last)
    {
        *last = format!("{:#x}", target.wrapping_sub(addr));
    }
    let joined = if operands.is_empty() {
        mnemonic.to_string()
    } else {
        format!("{mnemonic} {}", operands.join(", "))
    };
    normalise_numbers(&joined)
}

/// Parses one instruction line of `llvm-objdump -d` into (addr, word, text).
///
/// Two layouts exist, depending on the LLVM version:
/// `80000000: 17 01 10 00  \tauipc\tsp, 0x100` (bytes) and
/// `80000000: 00100117      \tauipc\tsp, 0x100` (one 32-bit word).
fn parse_line(line: &str) -> Option<(u32, u32, String)> {
    let (addr, rest) = line.split_once(':')?;
    let addr = u32::from_str_radix(addr.trim(), 16).ok()?;
    let tokens: Vec<&str> = rest.split_whitespace().collect();
    let is_hex = |t: &str, len: usize| t.len() == len && t.chars().all(|c| c.is_ascii_hexdigit());
    let first = *tokens.first()?;
    let (word, used) = if is_hex(first, 8) {
        (u32::from_str_radix(first, 16).ok()?, 1)
    } else {
        let bytes: Vec<u8> = tokens
            .iter()
            .take(4)
            .filter(|t| is_hex(t, 2))
            .filter_map(|t| u8::from_str_radix(t, 16).ok())
            .collect();
        (u32::from_le_bytes(bytes.try_into().ok()?), 4)
    };
    Some((addr, word, tokens[used..].join(" ")))
}

#[test]
fn parses_both_objdump_layouts() {
    let bytes = parse_line("80000000: 17 01 10 00  \tauipc\tsp, 0x100");
    let word = parse_line("    80000000: 00100117      \tauipc\tsp, 0x100");
    let expected = Some((0x8000_0000, 0x0010_0117, "auipc sp, 0x100".to_string()));
    assert_eq!(bytes, expected);
    assert_eq!(word, expected);
    assert_eq!(parse_line("80000000 <_start>:"), None);
    assert_eq!(parse_line("Disassembly of section .text:"), None);
}

#[test]
fn disassembly_matches_llvm_objdump() -> TestResult {
    let required = std::env::var_os("REQUIRE_OBJDUMP").is_some();
    let files = elf_files();
    let probe = Command::new("llvm-objdump").arg("--version").output();
    if probe.is_err() || files.is_empty() {
        assert!(
            !required,
            "REQUIRE_OBJDUMP is set but llvm-objdump or the ELF files are missing"
        );
        eprintln!("skipped: need llvm-objdump and built firmware/riscv-tests ELF files");
        return Ok(());
    }

    let mut checked = 0usize;
    let mut mnemonics = BTreeSet::new();
    let mut mismatches = Vec::new();
    for file in &files {
        let output = Command::new("llvm-objdump")
            .args(["-d", "-M", "no-aliases"])
            .arg(file)
            .output()?;
        assert!(
            output.status.success(),
            "llvm-objdump failed on {}",
            file.display()
        );
        let listing = String::from_utf8_lossy(&output.stdout);
        for line in listing.lines() {
            let Some((addr, word, text)) = parse_line(line) else {
                continue;
            };
            let expected = normalise_objdump(addr, &text);
            match decode(word) {
                Ok(instruction) => {
                    let ours = normalise_numbers(&instruction.to_string());
                    let ours = if ours.starts_with("fence ") {
                        "fence".into()
                    } else {
                        ours
                    };
                    // Fence encodings with non-zero reserved fields (or the
                    // `fence.tso` form) are accepted on purpose and have no
                    // single objdump spelling, so only the family is checked.
                    let loose_fence = word & 0x7f == 0x0f
                        && (ours == "fence" || ours == "fence.i")
                        && (expected.is_empty() || expected.starts_with("fence"));
                    if ours == expected || loose_fence {
                        checked += 1;
                        mnemonics.insert(ours.split(' ').next().unwrap_or("").to_string());
                    } else {
                        mismatches.push(format!(
                            "{}: {addr:08x} {word:08x}: ours `{ours}` vs objdump `{expected}`",
                            file.display()
                        ));
                    }
                }
                // Words this emulator rejects must not be real RV32I
                // instructions: objdump has to show them as unknown/unimp.
                Err(_) => {
                    if !(text.starts_with("unimp") || text.starts_with("<unknown>")) {
                        mismatches.push(format!(
                            "{}: {addr:08x} {word:08x}: rejected by us but objdump says `{text}`",
                            file.display()
                        ));
                    }
                }
            }
        }
    }
    eprintln!(
        "{checked} instructions agree across {} files; {} distinct mnemonics: {}",
        files.len(),
        mnemonics.len(),
        mnemonics.iter().cloned().collect::<Vec<_>>().join(" ")
    );
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
    assert!(
        checked > 100,
        "suspiciously few instructions checked: {checked}"
    );
    Ok(())
}
