"""T-A3-01 (Table A3-1): the judgement of one row (disarmed with the row's reason, unkeyed, a new token) against
fake readings, and the test's parts where the endpoint lacks a way to cause a row. No network.
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from unittest import mock

from testbench import core, t_m3_drops as D
from testbench.p2 import TX_ARM_STATE, TX_ARM_TOKEN, TX_STATE


class Reader:
    def __init__(self, arm_state, tx_state, token):
        self.v = {TX_ARM_STATE: arm_state, TX_STATE: tx_state, TX_ARM_TOKEN: token}

    def write(self, pairs, timeout=0.3, radio=False):
        return [(a, self.v[a]) for a, _ in pairs if a in self.v]


def judge(arm_state, tx_state, token, row="WATCHDOG", tok0=7):
    ctx = core.Ctx({"radio": {"ip": "192.0.2.1"}})
    D.judged(ctx, row, Reader(arm_state, tx_state, token), tok0)
    return [c["name"] for c in ctx.checks if not c["ok"]]


class Judged(unittest.TestCase):
    def test_a_row_done_right(self):
        self.assertEqual(judge(3 << 16, 0, 8), [])

    def test_still_armed_another_reason_still_keyed_or_the_old_token_fail(self):
        self.assertEqual(len(judge(3 << 16 | 1, 0, 8)), 1)
        self.assertEqual(len(judge(4 << 16, 0, 8)), 1)
        self.assertEqual(len(judge(3 << 16, 1 | 1 << 8, 8)), 1)
        self.assertEqual(len(judge(3 << 16, 0, 7)), 1)

    def test_pushed_pairs_take_precedence(self):
        ctx = core.Ctx({"radio": {"ip": "192.0.2.1"}})
        D.judged(ctx, "RESET", Reader(0, 0, 1), 7, [(TX_ARM_STATE, 5 << 16), (TX_ARM_TOKEN, 9)])
        self.assertTrue(all(c["ok"] for c in ctx.checks), ctx.checks)


class Pushed(unittest.TestCase):
    """A3.2: the push at the event, with the row's reason (spec's check of the bodies, 30 Nov)."""

    def owner(self, pairs):
        from testbench.p2 import PORT_REG, regs

        class H:
            def recv(self, timeout=0.5, from_port=None):
                return [(PORT_REG, regs(pairs), 0.0)] if pairs else []
        return H()

    def test_the_right_reason_passes_another_or_none_fails(self):
        for pairs, ok in (([(TX_ARM_STATE, 3 << 16)], True), ([(TX_ARM_STATE, 4 << 16)], False), ([], False),
                          ([(TX_ARM_STATE, 3 << 16 | 1)], False)):
            ctx = core.Ctx({"radio": {"ip": "192.0.2.1"}})
            D.pushed(ctx, "WATCHDOG", self.owner(pairs))
            self.assertEqual(ctx.checks[0]["ok"], ok, pairs)

    def test_pairs_answered_to_the_write_count(self):
        ctx = core.Ctx({"radio": {"ip": "192.0.2.1"}})
        D.pushed(ctx, "HOST_DISARM", self.owner([]), got=[(TX_ARM_STATE, 1 << 16)])
        self.assertTrue(ctx.checks[0]["ok"])


class WatchdogPushReadDuringTheWait(unittest.TestCase):
    """T-A3-01's WATCHDOG row failed about one run in three: while the owner was silent the bench only slept, a second
    of DDC0 streaming filled the UDP receive buffer, and the push at the watchdog's end was dropped. The event now reads
    the socket while it waits and returns the register pairs; session_ends hands them to pushed()."""

    def test_the_pairs_the_event_read_count(self):
        from testbench.p2 import PORT_REG

        class H:
            def __init__(self, *a, **k):
                pass

            def __enter__(self):
                return self

            def __exit__(self, *a):
                pass

            def drain(self, t):
                pass

            def recv(self, timeout=0.5, from_port=None):
                return []  # nothing left after the event: the push was read during the wait

            def stop(self):
                pass
        o = mock.Mock(tok=7)
        ctx = core.Ctx({"radio": {"ip": "192.0.2.1"}})
        with mock.patch.object(D, "Host", H), mock.patch.object(D, "keyed_owner", lambda c, h: o), \
                mock.patch.object(D, "new_session", lambda r: []), mock.patch.object(D, "judged", lambda *a: None):
            D.session_ends(ctx, "WATCHDOG", lambda c, ow: [(TX_ARM_STATE, 3 << 16)])
        self.assertEqual([c["ok"] for c in ctx.checks], [True])
        ctx2 = core.Ctx({"radio": {"ip": "192.0.2.1"}})
        with mock.patch.object(D, "Host", H), mock.patch.object(D, "keyed_owner", lambda c, h: o), \
                mock.patch.object(D, "new_session", lambda r: []), mock.patch.object(D, "judged", lambda *a: None):
            D.session_ends(ctx2, "WATCHDOG", lambda c, ow: None)  # an event that read nothing: as before
        self.assertEqual([c["ok"] for c in ctx2.checks], [False])


class Parts(unittest.TestCase):
    def test_without_the_fixtures_and_the_secret_the_rows_are_parts_and_no_pass(self):
        calls = []
        ctx = core.Ctx({"radio": {"ip": "192.0.2.1"}, "fixtures": []})

        def secret(c):
            raise core.Skip("no secret")
        with mock.patch.object(D, "in_session", lambda c, row, ev: calls.append(row) or (ev(c, None) if row ==
                                                                                       "MAINTENANCE" else None)), \
                mock.patch.object(D, "session_ends", lambda c, row, ev, after=None: calls.append(row)), \
                mock.patch.object(D, "Host", mock.MagicMock()), mock.patch.object(D, "keyed_owner", lambda c, h: None), \
                mock.patch("testbench.t_update.secret", secret), \
                mock.patch.dict(core.REGISTRY, {"T-X": D.t_a3_01}):
            ctx.check("something", True)
            r = core.run_one("T-X", ctx)
        self.assertEqual(r["status"], "skip")
        for p in ("row 5 RESET", "row 8 LINK_DOWN", "row 11 MAINTENANCE", "row 6 FAULT", "row 13 FAULT", "row 9"):
            self.assertTrue(any(x.startswith(p) for x in ctx.parts), p)
        self.assertEqual(calls, ["HOST_DISARM", "RUN_CLEARED", "WATCHDOG", "MAINTENANCE", "REDISCOVERY"])


class Row13(unittest.TestCase):
    """Row 13, FAULT from a TX path found not blocked (A3.7, A3.6b): on an endpoint with gpio.force and power.cycle,
    an armed, unkeyed owner, a pin of Table A3-6b held at the other level for 30 ms; the drop reason 6 FAULT judged;
    the force released and a power cycle after (class 2). The A3 re-audit, 12 Dec."""

    def test_forced_while_armed_unkeyed_then_released_and_power_cycled(self):
        calls, rows = [], []
        ctx = core.Ctx({"radio": {"ip": "192.0.2.1"}, "fixtures": ["gpio.force", "power.cycle"]})

        def armed(c, row, ev):
            rows.append(row)
            ev(c, None)
        with mock.patch.object(D, "in_session", lambda c, row, ev: None), \
                mock.patch.object(D, "session_ends", lambda c, row, ev, after=None: None), \
                mock.patch.object(D, "armed_session", armed), mock.patch.object(D, "radio_wait", lambda *a, **k: None), \
                mock.patch.object(D, "wait_reachable", lambda *a, **k: None), \
                mock.patch.object(D, "Host", mock.MagicMock()), mock.patch.object(D, "keyed_owner", lambda c, h: None), \
                mock.patch("testbench.t_update.secret", lambda c: (_ for _ in ()).throw(core.Skip("no secret"))), \
                mock.patch.object(ctx, "fixture", lambda op, **a: calls.append((op, a)) or {}):
            D.t_a3_01(ctx)
        self.assertEqual(rows, ["FAULT (TX path not blocked)"])
        self.assertEqual(D.DROP[rows[0]], 6)
        forced = [a for op, a in calls if op == "gpio.force"]
        self.assertEqual(forced, [dict(pin="PB14", level=1, target="idr"), dict(pin="PB14", level=None, target="idr")])
        self.assertEqual(calls[-1][0], "power.cycle")
        self.assertFalse(any(p.startswith("row 13") for p in ctx.parts))

    def test_armed_session_does_not_key(self):
        o = mock.Mock(tok=7)
        h = mock.MagicMock()
        h.__enter__.return_value = h
        ctx = core.Ctx({"radio": {"ip": "192.0.2.1"}})
        with mock.patch.object(D, "Host", lambda net: h), mock.patch.object(D, "Owner", lambda c, hh: o), \
                mock.patch.object(D, "pushed", lambda *a: None), mock.patch.object(D, "judged", lambda *a: None):
            D.armed_session(ctx, "FAULT (TX path not blocked)", lambda c, ow: None)
        o.setup.assert_called_once()
        self.assertFalse(any(c.kwargs.get("ptt") for c in o.set.call_args_list))


if __name__ == "__main__":
    unittest.main()
