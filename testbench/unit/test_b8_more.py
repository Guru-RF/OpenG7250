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



class PushLatency(unittest.TestCase):
    """T-B8-01 on the emulator: from the cause's arrival (the host's last datagram to the cause port before the push)
    to the push's send (net.log, the push found by its sequence number)."""

    def entries(self):
        e = lambda d, port, t, head="": {"dir": d, "radio_port": port, "peer": f"10.0.0.2:{50000}", "t_us": t, "head": head}
        push = (77).to_bytes(4, "big") + bytes(12)
        return push, [e("to_radio", 1024, 1000), e("to_radio", 1024, 2000), e("to_radio", 1027, 2500),
                      e("from_radio", 7250, 5600, push.hex()), e("to_radio", 1024, 9000)]

    def test_from_the_last_cause_before_the_push(self):
        push, ent = self.entries()
        self.assertEqual(t_p2.push_latency_us(ent, 50000, 1024, push), 3600)
        self.assertEqual(t_p2.push_latency_us(ent, 50000, 1027, push), 3100)

    def test_missing_push_or_cause(self):
        push, ent = self.entries()
        self.assertIsNone(t_p2.push_latency_us(ent, 50000, 1026, push))
        self.assertIsNone(t_p2.push_latency_us(ent, 50000, 1024, (78).to_bytes(4, "big") + bytes(12)))

    def test_whole(self):
        from testbench.core import REGISTRY
        self.assertTrue(REGISTRY["T-B8-01"].whole)


if __name__ == "__main__":
    unittest.main()
