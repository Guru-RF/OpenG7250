"""T-B8-02, -03, -09, -15: the token rule and the WRITE_STATUS filter. No network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from unittest import mock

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


class SwrLimits(unittest.TestCase):
    """T-B8-18: the SWR set by sensor.set and the steps around S1 and S2. No network."""
    def test_rev_for_gives_the_swr(self):
        from testbench.t_m3_caps import SWR_FWD_MW, rev_for
        for s in (1300, 1800, 2200, 2500, 2700):
            g = (rev_for(s) / SWR_FWD_MW) ** 0.5
            self.assertAlmostEqual((1 + g) / (1 - g), s / 1000, delta=0.01)

    def test_steps_around_s1_and_s2(self):
        from testbench.t_m3_caps import S1_X1000, swr_steps
        steps = swr_steps(3000)
        for limit, swr, want in steps:
            if want == "unkey":
                self.assertGreater(swr, limit)
            elif want == "cap":
                self.assertTrue(S1_X1000 < swr < limit < 3000)
            else:
                self.assertTrue(1000 < swr < limit < S1_X1000)
        self.assertEqual([w for _, _, w in steps], ["unkey", "cap", "unkey", "none"])
        self.assertTrue(S1_X1000 < steps[0][0] < 3000 and steps[2][0] < S1_X1000)

    def test_registered_whole(self):
        import testbench.__main__  # noqa: F401
        from testbench import core
        self.assertTrue(core.REGISTRY["T-B8-18"].whole)

    def go_tag9(self, statuses, after):
        import contextlib
        from testbench import core, mgmt, t_m3_caps as C, t_update
        sent, gets = [], iter([b"\x09\x02\x01\x2c", after])

        class U:
            c = None

            def req(self, cmd, payload):
                sent.append(payload)
                return {"status": statuses[len(sent) - 1]}
        ctx = core.Ctx({"radio": {"ip": "x"}})
        with mock.patch.object(t_update, "secret", lambda c: b"s"), \
                mock.patch.object(t_update, "updating", lambda *a, **k: contextlib.nullcontext(U())), \
                mock.patch.object(mgmt, "req_retransmit", lambda c, cmd: {"payload": next(gets)}):
            C.tag9_below_100(ctx)
        return ctx, sent

    def test_tag_9_below_100_gets_48_and_changes_nothing(self):
        ctx, sent = self.go_tag9([48, 48], b"\x09\x02\x01\x2c")
        self.assertEqual([c["ok"] for c in ctx.checks], [True, True, True])
        self.assertEqual([p[-2:] for p in sent], [b"\x00\x01", b"\x00\x63"])

    def test_an_accepted_tag_9_below_100_fails(self):
        ctx, _ = self.go_tag9([0, 48], b"\x09\x02\x00\x01")
        self.assertEqual([c["ok"] for c in ctx.checks], [False, True, False])


if __name__ == "__main__":
    unittest.main()
