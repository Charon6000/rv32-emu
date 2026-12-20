#!/usr/bin/env python3
"""Compare an `rvemu --trace` log with a Renode execution trace.

Both are reduced to a sequence of (pc, instruction word) pairs and compared in
order. The first difference is reported with a few lines of context.

    tracediff.py [--allow-trap-tail] OURS RENODE

OURS     stderr of `rvemu run --trace prog.elf` (lines: `80000000  100005b7  lui ...`)
RENODE   text trace from `cpu CreateExecutionTracing "name" @file Disassembly` (use this mode;
         the `PCAndOpcode` mode prints unpadded `0x...` opcodes) (lines: `0x80000000:   100005b7  lui a1, 0x10000 ...`)

Renode keeps running after the program's final `ecall` (this emulator stops
there), so extra trailing Renode lines are fine; the reverse is a failure.

Option --allow-trap-tail: Renode's tracer was observed not to record the last
basic block when it ends in a trap (the final `fence .. ecall` block of the
riscv-tests). With this flag a Renode trace that is SHORTER is accepted when
every instruction up to its end matches AND the missing tail of our trace ends
with `ecall` or `ebreak`. The missing count is printed, never hidden.

Exit status: 0 traces agree, 1 first divergence found, 2 usage/parse problem.

NOTE: the Renode line format is taken from Renode's documentation, not from a
run on this machine; if your Renode version prints something else, adjust
RENODE_LINE below.
"""
import re
import sys

OURS_LINE = re.compile(r"^([0-9a-f]{8})  ([0-9a-f]{8})  ")
RENODE_LINE = re.compile(r"^\s*0x([0-9a-fA-F]+):\s+([0-9a-fA-F]+)\b")


def parse(path, pattern):
    entries = []
    with open(path, encoding="utf-8", errors="replace") as handle:
        for text in handle:
            m = pattern.match(text)
            if m:
                entries.append((int(m.group(1), 16), int(m.group(2), 16), text.rstrip("\n")))
    return entries


TRAPS = (0x00000073, 0x00100073)  # ecall, ebreak


def compare(ours, renode, allow_trap_tail=False):
    """Returns None if equal, else (index, message)."""
    for i, (a, b) in enumerate(zip(ours, renode)):
        if a[:2] != b[:2]:
            return i, f"instruction #{i + 1} differs"
    if len(renode) < len(ours):
        if allow_trap_tail and ours[-1][1] in TRAPS:
            return None
        return len(renode), (
            f"Renode trace ends after {len(renode)} instructions, "
            f"ours has {len(ours)}"
        )
    return None


def main(argv):
    argv = list(argv)
    allow = "--allow-trap-tail" in argv
    if allow:
        argv.remove("--allow-trap-tail")
    if len(argv) != 3:
        print(__doc__, file=sys.stderr)
        return 2
    ours = parse(argv[1], OURS_LINE)
    renode = parse(argv[2], RENODE_LINE)
    if not ours:
        print(f"{argv[1]}: no trace lines recognised", file=sys.stderr)
        return 2
    if not renode:
        print(f"{argv[2]}: no Renode trace lines recognised", file=sys.stderr)
        return 2
    result = compare(ours, renode, allow)
    if result is None:
        if len(renode) < len(ours):
            missing = len(ours) - len(renode)
            print(
                f"OK (with --allow-trap-tail): the first {len(renode)} instructions "
                f"match; Renode did not record the last {missing} "
                f"(block ending in ecall/ebreak)"
            )
        else:
            print(f"OK: {len(ours)} instructions match (Renode trace has {len(renode)} lines)")
        return 0
    index, message = result
    print(f"DIVERGENCE: {message}")
    for k in range(max(0, index - 3), min(len(ours), index + 2)):
        marker = ">>" if k == index else "  "
        print(f"{marker} ours   : {ours[k][2]}")
        if k < len(renode):
            print(f"{marker} renode : {renode[k][2]}")
    return 1


if __name__ == "__main__":
    sys.exit(main(sys.argv))
