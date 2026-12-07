"""T-B2-L01 (B2.3-m, socket buffers, from emu's sock.log with writes, 6918e639): the judging of one boot's entries and
the test against a fake log. No network. GPL-3.0-or-later, (c) 2026 ON8ST."""
import copy
import unittest
from unittest import mock

from testbench import core, mgmt, p2, t_b2_sockets as B, t_mgmt

# socket -> local port of Table B2-1 (sockets 0 to 7)
SOCKETS = dict(enumerate([1024, 1025, 1026, 1027, 1029, 1035, 7250, 7251]))


def boot_entries(boot=2, t0=1000):
    """One clean bring-up: per socket mr, port, rxbuf and txbuf written, then OPEN; no later write."""
    out, t = [], t0
    for s, port in SOCKETS.items():
        rx, tx = B.BUFFERS[port]
        for reg, val in (("mr", 2), ("port", port), ("rxbuf", rx), ("txbuf", tx)):
            out.append({"t_us": t, "socket": s, "action": "WRITE", "reg": reg, "value": val, "boot": boot})
            t += 10
        out.append({"t_us": t, "socket": s, "action": "OPEN", "port": port, "mode": "UDP", "mr": 2, "rxbuf": rx, "txbuf": tx,
                    "boot": boot})
        t += 10
    return out


def verdicts(res):
    return {n: ok for n, ok, _ in res}


class Buffers(unittest.TestCase):
    def test_a_clean_bring_up_passes_every_condition(self):
        res = B.judge_buffers(boot_entries())
        self.assertEqual([n for n, ok, d in res if not ok], [])
        self.assertEqual(len(res), 5)

    def test_a_missing_transmit_size_before_the_open(self):
        e = [x for x in boot_entries() if not (x["socket"] == 3 and x.get("reg") == "txbuf")]
        bad = [n for n, ok, d in B.judge_buffers(e) if not ok]
        self.assertTrue(any("before its first OPEN" in n for n in bad), bad)

    def test_a_size_that_is_not_the_tables(self):
        e = boot_entries()
        for x in e:
            if x["socket"] == 1 and x.get("reg") == "rxbuf":
                x["value"] = 4
        v = verdicts(B.judge_buffers(e))
        self.assertFalse(v["the sizes per local port are those of Table B2-2"])
        self.assertFalse(v["every size is 0, 1, 2, 4, 8 or 16 KB and each direction sums to 16 KB"])

    def test_a_size_that_is_not_a_power_of_two(self):
        e = boot_entries()
        for x in e:
            if x["socket"] == 0 and x.get("reg") == "rxbuf":
                x["value"] = 3
        self.assertFalse(verdicts(B.judge_buffers(e))["every size is 0, 1, 2, 4, 8 or 16 KB and each direction sums to 16 KB"])

    def test_a_size_written_again_later_even_with_the_same_value(self):
        e = boot_entries() + [{"t_us": 90_000, "socket": 5, "action": "WRITE", "reg": "txbuf", "value": 8, "boot": 2}]
        self.assertFalse(verdicts(B.judge_buffers(e))["no size is written again later in the run"])

    def test_only_the_last_boot_is_judged(self):
        old = boot_entries(boot=1)
        old = [x for x in old if x.get("reg") != "txbuf"]  # a bad first boot
        self.assertEqual([n for n, ok, d in B.judge_buffers(old + boot_entries(boot=2)) if not ok], [])

    def test_an_open_that_reports_other_sizes(self):
        e = boot_entries()
        for x in e:
            if x.get("action") == "OPEN" and x["socket"] == 2:
                x["rxbuf"] = 2
        self.assertFalse(verdicts(B.judge_buffers(e))["each OPEN reports the sizes written"])

    def test_no_log_is_no_pass(self):
        self.assertFalse(all(ok for _, ok, _ in B.judge_buffers([])))


class Tests(unittest.TestCase):
    def run_test(self, fn, entries, fixtures=("sock.log", "power.cycle", "hw.observe")):
        ctx = core.Ctx({"radio": {"ip": "127.0.0.1"}, "fixtures": list(fixtures)})
        calls = []

        def fx(op, **a):
            calls.append((op, a))
            return {"t_us": 30_000} if op == "hw.observe" else {}

        ctx.fixture = fx
        host = mock.MagicMock()
        host.__enter__.return_value = host
        with mock.patch.object(p2, "Host", return_value=host), mock.patch.object(p2, "wait_reachable", lambda *a, **k: 0.1), \
                mock.patch.object(mgmt, "Mgmt", mock.MagicMock()), mock.patch.object(mgmt, "stats", lambda c: {"x": 1}), \
                mock.patch.object(t_mgmt, "sock_log_read", lambda c, judge=True: copy.deepcopy(entries)), \
                mock.patch.object(core.Ctx, "net", mock.Mock()):
            fn(ctx)
        return ctx, calls

    def test_l01_starts_the_log_with_writes_before_the_power_cycle_and_stops_it(self):
        ctx, calls = self.run_test(B.t_b2_l01, boot_entries())
        ops = [(o, a.get("action")) for o, a in calls]
        self.assertEqual(ops[:2], [("sock.log", "start"), ("power.cycle", None)])
        self.assertEqual(calls[0][1].get("writes"), True)
        self.assertEqual(ops[-1], ("sock.log", "stop"))
        self.assertEqual([c["name"] for c in ctx.checks if not c["ok"]], [])
        self.assertEqual(len(ctx.parts), 1)

    def test_l01_fails_on_a_size_written_twice(self):
        e = boot_entries() + [{"t_us": 90_000, "socket": 5, "action": "WRITE", "reg": "txbuf", "value": 8, "boot": 2}]
        ctx, _ = self.run_test(B.t_b2_l01, e)
        self.assertEqual([c["name"] for c in ctx.checks if not c["ok"]], ["no size is written again later in the run"])

    def test_l01_without_writes_in_the_log_is_no_pass(self):
        ctx, _ = self.run_test(B.t_b2_l01, [x for x in boot_entries() if x["action"] != "WRITE"])
        self.assertIn("sock.log holds WRITE entries of the last boot", [c["name"] for c in ctx.checks if not c["ok"]])

    def test_without_sock_log_or_power_cycle_a_skip(self):
        for missing in ("sock.log", "power.cycle"):
            ctx = core.Ctx({"radio": {"ip": "127.0.0.1"}, "fixtures": [f for f in ("sock.log", "power.cycle") if f != missing]})
            with self.assertRaises(core.Skip):
                B.need_log(ctx)


if __name__ == "__main__":
    unittest.main()
