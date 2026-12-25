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


class OwnerAtOnce(unittest.TestCase):
    """Count of dedd9601: "B is owner at once" (150 ms) on the radio's clock: net.log where it runs, the host's receive
    times only where the host clock is the radio's (the model); elsewhere a part, never stricter than the spec."""
    B = 41000

    def log(self, general_us, status_us):
        return [{"dir": "to_radio", "radio_port": 1024, "peer": f"10.0.0.2:{self.B}", "t_us": general_us},
                {"dir": "from_radio", "radio_port": 1025, "peer": "10.0.0.2:40000", "t_us": general_us + 1000},
                {"dir": "from_radio", "radio_port": 1025, "peer": f"10.0.0.2:{self.B}", "t_us": status_us}]

    def run_it(self, kind, netlog, entries=None, host_after=0.5):
        ctx = core.Ctx({"kind": kind, "radio": {"ip": "x"},
                        "fixtures": ["net.log"] if netlog else []})
        ctx.__dict__["_netlog"] = netlog
        with mock.patch.object(t_a2, "netlog_read", lambda c: entries or []):
            t_a2.owner_at_once(ctx, [(1025, b"s", 10.0 + host_after)], 10.0, self.B)
        return ctx

    def test_net_log_radio_time(self):
        c = self.run_it("emulator", True, self.log(5_000_000, 5_120_000), host_after=0.9)
        self.assertEqual([k["ok"] for k in c.checks], [True], "120 ms of radio time, though 900 ms on the host")
        self.assertIn("120.0 ms", c.checks[0]["detail"])
        c = self.run_it("emulator", True, self.log(5_000_000, 5_160_000))
        self.assertEqual([k["ok"] for k in c.checks], [False])

    def test_another_hosts_status_not_taken(self):
        self.assertEqual(t_a2.takeover_us(self.log(5_000_000, 5_100_000), self.B), 100_000)

    def test_missing_in_net_log_fails(self):
        c = self.run_it("emulator", True, self.log(5_000_000, 5_100_000)[:2])
        self.assertEqual([k["ok"] for k in c.checks], [False])

    def test_emulator_without_net_log_a_part(self):
        c = self.run_it("emulator", False)
        self.assertEqual((c.checks, len(c.parts)), ([], 1))

    def test_model_host_clock(self):
        self.assertEqual([k["ok"] for k in self.run_it("refmodel", False, host_after=0.1).checks], [True])
        self.assertEqual([k["ok"] for k in self.run_it("refmodel", False, host_after=0.2).checks], [False])


if __name__ == "__main__":
    unittest.main()
