import os
import subprocess
import sys
import tempfile
import unittest

TOOL = os.path.join(os.path.dirname(__file__), "tracediff.py")
OURS = (
    "80000000  100005b7  lui a1, 0x10000               a1=0x10000000\n"
    "80000004  04100613  addi a2, zero, 65             a2=0x00000041\n"
    "80000008  00000073  ecall\n"
)
RENODE_OK = (
    "0x80000000:   100005b7  lui a1, 0x10000\n"
    "0x80000004:   04100613  addi a2, zero, 65\n"
    "0x80000008:   00000073  ecall\n"
    "0x00000000:   00000000  unimp\n"
)


def run(ours, renode, *flags):
    with tempfile.TemporaryDirectory() as d:
        a, b = os.path.join(d, "a"), os.path.join(d, "b")
        open(a, "w").write(ours)
        open(b, "w").write(renode)
        p = subprocess.run([sys.executable, TOOL, *flags, a, b], capture_output=True, text=True)
        return p.returncode, p.stdout


class TraceDiff(unittest.TestCase):
    def test_equal_with_longer_renode(self):
        self.assertEqual(run(OURS, RENODE_OK)[0], 0)

    def test_wrong_word(self):
        code, out = run(OURS, RENODE_OK.replace("04100613", "04200613"))
        self.assertEqual(code, 1)
        self.assertIn("instruction #2", out)

    def test_wrong_pc(self):
        code, _ = run(OURS, RENODE_OK.replace("0x80000004", "0x80000008"))
        self.assertEqual(code, 1)

    def test_renode_too_short(self):
        code, out = run(OURS, "\n".join(RENODE_OK.splitlines()[:2]) + "\n")
        self.assertEqual(code, 1)
        self.assertIn("ends after 2", out)

    def test_trap_tail_is_accepted_only_with_the_flag(self):
        short = "\n".join(RENODE_OK.splitlines()[:2]) + "\n"
        code, out = run(OURS, short, "--allow-trap-tail")
        self.assertEqual(code, 0)
        self.assertIn("did not record the last 1", out)

    def test_flag_does_not_hide_a_real_mismatch(self):
        short = "\n".join(RENODE_OK.replace("04100613", "04200613").splitlines()[:2]) + "\n"
        self.assertEqual(run(OURS, short, "--allow-trap-tail")[0], 1)

    def test_flag_needs_the_missing_tail_to_end_in_a_trap(self):
        ours = OURS.replace("00000073  ecall", "04100613  addi a2, zero, 65")
        short = "\n".join(RENODE_OK.splitlines()[:2]) + "\n"
        self.assertEqual(run(ours, short, "--allow-trap-tail")[0], 1)

    def test_garbage_is_a_usage_error(self):
        self.assertEqual(run(OURS, "hello\n")[0], 2)


if __name__ == "__main__":
    unittest.main()
