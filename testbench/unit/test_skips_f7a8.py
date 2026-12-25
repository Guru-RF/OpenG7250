"""Three skip reasons of the f7a89436 count (21 Dec) that tb closes (openg7250, 22 Dec): T-A1-10's link-local fall-back
by a previous configuration that conflicts too (A1.6 C-4), T-A1-92's full live sector one SET_CONFIG short (left=1), and
T-B10-13's SEND read from hw.trace where rf.log has no send event. No network.
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import contextlib
import json
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from testbench import core, t_b10_more, t_dhcpmode, t_linklocal as L, t_stale


def ctx(fixtures=("arp.peer", "ip.conflict", "rf.log", "hw.trace"), kind="emulator"):
    return core.Ctx({"kind": kind, "radio": {"ip": "x"}, "fixtures": list(fixtures)})


class ConflictsToo(unittest.TestCase):
    def go(self, ips, fixtures=("arp.peer", "ip.conflict"), statics=True):
        c = ctx(fixtures)
        calls, logged = [], []
        c.fixture = lambda op, **a: calls.append((op, a)) or {}
        it = iter(ips)
        with mock.patch.object(t_dhcpmode, "go_static", lambda c_, s, ip, label: statics), \
                mock.patch.object(L, "current_ip", lambda c_: next(it)), \
                mock.patch.object(L, "wait_reachable", lambda *a, **k: 0.0), mock.patch.object(L.time, "sleep", lambda s: None), \
                mock.patch.object(L, "last_seq", lambda c_, s: 7), \
                mock.patch.object(L, "conflict_logged", lambda c_, label, s, n0: logged.append(n0)):
            L.conflicts_too_case(c, b"s")
        return c, calls, logged

    def test_back_on_a_then_a_conflicts_too_gives_link_local(self):
        c, calls, logged = self.go([L.STATIC_TOO_A, "169.254.33.12"])
        self.assertEqual([k["ok"] for k in c.checks], [True], c.checks)
        self.assertEqual(c.checks[0]["detail"], "running on 169.254.33.12")
        self.assertEqual(logged, [7], "the log read from before the conflicts")
        ops = [(op, a.get("action")) for op, a in calls]
        self.assertEqual(ops, [("arp.peer", "set"), ("ip.conflict", "auto"), ("ip.conflict", "raise"),
                               ("arp.peer", "announce"), ("ip.conflict", "auto"), ("arp.peer", "clear")])
        self.assertEqual(calls[0][1], {"action": "set", "ip": L.STATIC_TOO_A, "answer_probe": True, "defend": True})
        self.assertEqual(calls[-2][1], {"action": "auto", "on": False}, "the auto conflict switched off after")

    def test_straight_to_link_local_needs_no_announce(self):
        c, calls, _ = self.go(["169.254.33.12"])
        self.assertTrue(c.checks[0]["ok"])
        self.assertNotIn(("arp.peer", "announce"), [(op, a.get("action")) for op, a in calls])

    def test_staying_static_fails(self):
        for ips in ([L.STATIC_TOO_A, L.STATIC_TOO_A], [L.STATIC_TOO_B]):
            c, _, _ = self.go(ips)
            self.assertFalse(c.checks[0]["ok"], ips)

    def test_without_the_fixtures_a_part(self):
        c, calls, _ = self.go([], fixtures=("ip.conflict",))
        self.assertEqual(calls, [])
        self.assertTrue(any("arp.peer" in p for p in c.parts))

    def test_the_old_part_is_gone(self):
        import inspect
        self.assertNotIn("cannot remove the previous configuration", inspect.getsource(L))
        self.assertIn("conflicts_too_case(ctx, s)", inspect.getsource(L.static_conflict_case))


class FullSector(unittest.TestCase):
    def test_the_fill_leaves_one_write(self):
        got = []

        @contextlib.contextmanager
        def mg(c, s):
            yield mock.Mock()
        st = mock.Mock(cur=b"s")
        c = ctx()
        with mock.patch.object(t_stale, "mg", mg), mock.patch.object(t_stale, "store_range", lambda u: (0, 1)), \
                mock.patch.object(t_stale, "near_compaction",
                                  lambda c_, u, lo, hi, v, left=0: got.append(left) or None):
            self.assertIsNone(t_stale.full_at_start(c, st))
        self.assertEqual(got, [1])
        self.assertEqual(t_stale.FULL_LEFT, 1)


def latch(t, byte):
    return [{"kind": "spi_byte", "bus": "SPI1", "t_us": t, "data": f"{byte:02x}"},
            {"kind": "gpio", "t_us": t + 1, "pin": "PA11", "level": 0},
            {"kind": "gpio", "t_us": t + 2, "pin": "PA11", "level": 1}]


class SendFromTrace(unittest.TestCase):
    def trace(self, frames):
        d = tempfile.mkdtemp()
        p = Path(d) / "t.jsonl"
        ev = sum((latch(t, b) for t, b in frames), [])
        p.write_text("\n".join(json.dumps(dict(e, seq=i)) for i, e in enumerate(ev)))
        return str(p)

    def lines(self, changes):
        """hw.trace with PC7, PF6, PH11 at TX (1) or back at RX (0) at each (t, state), and chain A frames between."""
        from testbench import trace as T
        d = tempfile.mkdtemp()
        p = Path(d) / "t.jsonl"
        ev = []
        for t, v in changes:
            ev += [{"kind": "gpio", "t_us": t, "pin": q, "level": T.TR_RX[q] if v == 0 else 1 - T.TR_RX[q]}
                   for q in T.SEND_LINES]
            # chain A's T/R bit 7 against SEND (a T/R relay or PA-enable line, HIS 85): not read as SEND
            ev += latch(t + 5, 0x90 if v == 0 else 0x10)
        p.write_text("\n".join(json.dumps(dict(e, seq=i)) for i, e in enumerate(ev)))
        return str(p)

    def test_send_is_the_three_lines(self):
        """Spec 8686ac46 (until P-SYS-8): SEND from PC7, PF6, PH11, not chain A's bit 7."""
        c = ctx()
        c.trace_file = self.lines([(200, 1), (400, 0), (600, 1)])
        self.assertEqual(t_b10_more.send_changes(c, 0), [(200, 1), (400, 0), (600, 1)])
        self.assertEqual(t_b10_more.send_changes(c, 250), [(400, 0), (600, 1)])

    def test_rf_log_send_where_offered(self):
        c = ctx(kind="refmodel")
        with mock.patch.object(t_b10_more, "rf_events", lambda c_, kind, after=0: [(5, 1)] if kind == "send" else []):
            self.assertEqual(t_b10_more.send_changes(c, 0), [(5, 1)])

    def test_rf_on_from_rf_or_key(self):
        seen = []

        def ev(c_, kind, after=0):
            seen.append(kind)
            return [(10, 0), (20, 1)]
        with mock.patch.object(t_b10_more, "rf_events", ev):
            self.assertEqual(t_b10_more.rf_on_times(ctx(), 0), [20])
        self.assertEqual(seen, ["rf"], "the emulator's rf.log offers rf")

    def test_b10_13_judges_from_the_trace(self):
        """Not armed: no SEND; each of disarm, session end, standby: SEND at the key before RF, then released."""
        c = ctx()
        c.trace_file = "x"
        sends = iter([[(1, 0)]] + [[(10, 0), (20, 1)], [(30, 0)]] * 3)
        with mock.patch.object(t_b10_more, "send_changes", lambda c_, t0: next(sends)), \
                mock.patch.object(t_b10_more, "rf_on_times", lambda c_, t0: [25]), \
                mock.patch.object(t_b10_more, "Host", mock.MagicMock()), \
                mock.patch.object(t_b10_more, "unarmed_owner"), mock.patch.object(t_b10_more, "armed_owner"), \
                mock.patch.object(t_b10_more, "arm"), mock.patch.object(t_b10_more, "radio_wait"), \
                mock.patch("testbench.t_tx_locked.watchdog_out"), mock.patch("testbench.t_m3_rfpath.mark", lambda c_: 0), \
                mock.patch.object(c, "fixture", lambda *a, **k: {}):
            t_b10_more.t_b10_13.__wrapped__(c)
        self.assertEqual(len(c.checks), 7)
        self.assertTrue(all(k["ok"] for k in c.checks), c.checks)
        self.assertTrue(any("SEND read from hw.trace" in n for n in c.notes))
        self.assertEqual(len(c.parts), 2, "the fault entry and the bias parts stay")

    def test_without_trace_or_send_the_parts(self):
        c = ctx(("rf.log",))
        with mock.patch.object(t_b10_more, "Host", mock.MagicMock()), \
                mock.patch.object(t_b10_more, "unarmed_owner") as un:
            t_b10_more.t_b10_13.__wrapped__(c)
        un.assert_not_called()
        self.assertEqual(len(c.parts), 3)
        self.assertIn("no hw.trace to read SEND from", c.parts[0])


if __name__ == "__main__":
    unittest.main()
