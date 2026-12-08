"""T-B8-02, -03, -09, -15: the token rule and the WRITE_STATUS filter. No network. GPL-3.0-or-later, (c) 2026 ON8ST."""
import unittest

from testbench import t_p2
from testbench.p2 import ARM_MAGIC, TX_ARM, TX_ARM_TOKEN, WRITE_STATUS


class Helpers(unittest.TestCase):
    def test_token_rule(self):
        for bad in (None, 0, 0xFFFFFFFF, ARM_MAGIC):
            self.assertFalse(t_p2.token_ok(bad), bad)
        self.assertTrue(t_p2.token_ok(0x12345678))

    def test_ws_for_names_only_its_address(self):
        from testbench.p2 import WR
        code = {v: k for k, v in WR.items()}
        ws = lambda addr, why, n=1: (WRITE_STATUS, addr << 16 | n << 8 | code[why])
        pairs = [(TX_ARM_TOKEN, 5), ws(TX_ARM_TOKEN, "READ_ONLY"), ws(TX_ARM, "NOT_OWNER", 2)]
        self.assertEqual(t_p2.ws_for(pairs, TX_ARM), ["NOT_OWNER"])
        self.assertEqual(t_p2.ws_for(pairs, TX_ARM_TOKEN), ["READ_ONLY"])
        self.assertEqual(t_p2.ws_for([(TX_ARM_TOKEN, 5)], TX_ARM), [])

    def test_registered_and_whole(self):
        from testbench.core import REGISTRY
        for tid in ("T-B8-02", "T-B8-03", "T-B8-09", "T-B8-15"):
            self.assertIn(tid, REGISTRY)
        self.assertTrue(REGISTRY["T-B8-03"].whole)


if __name__ == "__main__":
    unittest.main()
