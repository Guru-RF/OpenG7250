"""T-A2-07: the gaps between the three TX_ARM_STATE copies from net.log's send times, not from host receive times
(a window that reads A and B in turn showed a 30 ms gap on the model, 1 run in 5, that the sends did not have).
Fakes, no network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import struct
import unittest
from unittest import mock

from testbench import core, t_a2
from testbench.p2 import PORT_REG, TX_ARM_STATE

STATE = 4 << 16  # disarmed, drop reason 4 TAKEOVER


def copy(seq):
    return struct.pack(">I", seq) + struct.pack(">HI", TX_ARM_STATE, STATE)


class Copies(unittest.TestCase):
    def ctx(self, netlog_sends):
        ctx = core.Ctx({"kind": "model", "model": {}, "radio": {"ip": "x"}, "fixtures": ["net.log"]})
        ctx.__dict__["_netlog"] = netlog_sends is not None
        return ctx

    def run_check(self, host_times, sends):
        ctx = self.ctx(sends)
        got = [(PORT_REG, copy(10 + i), t) for i, t in enumerate(host_times)]
        with mock.patch.object(t_a2, "netlog_copies", lambda c, port: sends):
            t_a2.check_copies(ctx, "old owner A", got, 9, 50000)
        return {c["name"].split(": ", 1)[1]: c["ok"] for c in ctx.checks}

    def test_net_log_send_times_judge_the_gaps_when_offered(self):
        res = self.run_check([1.0000, 1.0104, 1.0405], [0, 10_000, 20_000])  # host saw 10.4 and 30.1 ms
        gap = [v for k, v in res.items() if k.startswith("about 10 ms apart")]
        self.assertEqual(gap, [True])
        self.assertTrue(any("net.log send times" in k for k in res))

    def test_without_net_log_the_host_times_are_judged(self):
        res = self.run_check([1.0000, 1.0104, 1.0405], None)
        gap = [k for k in res if k.startswith("about 10 ms apart")]
        self.assertEqual(len(gap), 1)
        self.assertNotIn("net.log", gap[0])
        self.assertIn("host", gap[0])


class StartsNetLog(unittest.TestCase):
    def test_t_a2_07_starts_net_log_before_the_takeover(self):
        order = []

        class Stop(Exception):
            pass

        def host(net):
            order.append("host")
            raise Stop

        ctx = core.Ctx({"kind": "model", "radio": {"ip": "x"}, "fixtures": ["net.log"]})
        with mock.patch.object(t_a2, "netlog_start", lambda c: order.append("netlog") or True), \
                mock.patch.object(t_a2, "Host", host):
            with self.assertRaises(Stop):
                t_a2.t_a2_07(ctx)
        self.assertEqual(order, ["netlog", "host"])


if __name__ == "__main__":
    unittest.main()
