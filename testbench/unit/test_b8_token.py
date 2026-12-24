"""T-B8-17 (B10.2 item 5): the forced cases and the judgement of a token; the part without token.set. No network.
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest

from testbench import core, t_b8_token as T
from testbench.p2 import ARM_MAGIC


class Token(unittest.TestCase):
    def test_never(self):
        for t in (0, 0xFFFF_FFFF, ARM_MAGIC, None):
            self.assertFalse(T.token_ok(t))
        self.assertTrue(T.token_ok(0xFFFF_0001))

    def test_cases(self):
        self.assertEqual([(b, n) for _, b, n in T.AT_RESET], [(0xFFFF, 0), (0xFFFF_FFFF, 0)])
        # the model's token: boot counter low half << 16 | (n + 1) low half; c and d land on the forbidden values
        cand = [((b & 0xFFFF) << 16) | ((n + 1) & 0xFFFF) for _, b, n in T.IN_BOOT]
        self.assertEqual(cand, [0xFFFF_FFFF, ARM_MAGIC])

    def test_a_part_without_the_fixture(self):
        ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": ["reset.wdt", "power.cycle"]})
        with self.assertRaises(core.PartSkip) as e:
            T.t_b8_17(ctx)
        self.assertIn("reference model only", str(e.exception))

    def test_registered_whole(self):
        import testbench.__main__  # noqa: F401
        self.assertTrue(core.REGISTRY["T-B8-17"].whole)


if __name__ == "__main__":
    unittest.main()
