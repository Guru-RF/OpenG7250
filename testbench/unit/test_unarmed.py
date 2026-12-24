"""T-A3-47 (t_unarmed) against a fake radio with the rules of A3.2 "Drop events while not armed":
it passes on a correct one and fails on each broken one. No network.

MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST.
"""
import unittest
from contextlib import contextmanager
from unittest import mock

from testbench import t_flash, t_mgmt, t_unarmed, t_update
from testbench.core import Ctx
from testbench.p2 import PORT_REG, TX_ARM, TX_ARM_STATE, TX_ARM_TOKEN

RESET, TAKEOVER = 5, 4


class Radio:
    def __init__(self, broken=""):
        self.broken, self.t, self.token, self.drop, self.gen = broken, 0.0, 0x1001, RESET, 0
        self.owner, self.last_cc, self.pending = None, 0.0, {}

    def state(self) -> int:
        return (self.gen << 24) | (self.drop << 16)

    def new_token(self):
        self.token += 1

    def push_token(self, h):
        self.pending.setdefault(h, []).append([(TX_ARM_TOKEN, self.token)])

    def watchdog(self):
        if self.owner is not None and self.t - self.last_cc > 1.0:
            self.end()

    def end(self):
        self.owner = None
        if self.broken != "end-no-token":
            self.new_token()  # a new token at every session end (A3.6)

    def cc(self, h):
        """C&C with run set from host h: a session start, a takeover, or a keepalive."""
        self.watchdog()
        if self.owner is not None and self.owner != h:  # a takeover while not armed
            if self.broken != "takeover-no-reason":
                self.drop = TAKEOVER
            self.new_token()
            self.owner = None
        if self.owner is None:
            self.owner = h
            self.push_token(h)
        self.last_cc = self.t

    def write(self, h, pairs):
        self.watchdog()
        out = []
        for a, v in pairs:
            if a == TX_ARM and v == 0:  # not armed: nothing changes
                if self.broken == "arm0-token":
                    self.new_token()
                if self.broken == "arm0-reason":
                    self.drop = 1
                out.append((TX_ARM_STATE, self.state()))
            elif a == TX_ARM_STATE:
                out.append((a, self.state()))
            elif a == TX_ARM_TOKEN:
                out.append((a, self.token))
        return out


class FakeHost:
    radio = None

    def __init__(self, net):
        self.r = FakeHost.radio

    def __enter__(self):
        return self

    def __exit__(self, *a):
        pass

    def start(self, **k):
        self.r.cc(self)

    def keepalive(self, **k):
        self.r.cc(self)

    def stop(self, settle=0.05):
        if self.r.owner is self:
            self.r.end()

    def recv(self, timeout=0.5, from_port=None, until=None):
        self.r.t += timeout
        self.r.watchdog()
        return [(PORT_REG, regs, self.r.t) for regs in self.r.pending.pop(self, [])]

    def recv_alive(self, timeout, from_port=None, every=0.1):
        got, n = [], max(1, int(round(timeout / every)))
        for _ in range(n):
            self.keepalive()
            got += self.recv(every)
        return got

    def write(self, pairs, timeout=0.3):
        if self.r.owner is self:
            self.keepalive()
        return self.r.write(self, pairs)


def run(broken="", fixtures=(), kind="model", erases=True, calls=None):
    r = Radio(broken)
    r.stretch = 0.0
    r.flog = []
    FakeHost.radio = r
    ctx = Ctx(dict(kind=kind, radio=dict(ip="127.0.0.1"), fixtures=list(fixtures),
                   fixture_options={"flash.fault": ["clear"]}))

    def fixture(op, /, **a):  # positional-only, as core's: flash.fault has an op argument of its own
        if calls is not None:
            calls.append((op, a))
        if op == "flash.delay" and broken != "stretch-ignored":
            r.stretch = a["us"] / 1e6
        if op == "flash.fault" and not a.get("clear"):
            r.fault = a
        if op == "flash.log":
            first = a.get("from", 0)
            return {"count": len(r.flog), "entries": r.flog[first:]}
        return {}
    ctx.fixture = fixture

    class Clock:
        emu = False

        def now(self):
            return r.t

    class U:
        def __init__(self):
            self.c = type("C", (), {"clock": Clock()})()

    @contextmanager
    def updating(ctx_, s, restart_at_end=True):
        yield U()

    def set_tx_time(u, ms, window=None):
        fault = getattr(r, "fault", None)
        if erases:  # the compaction erases sector 6; a late erase stalls the MCU past the watchdog
            late = fault and fault.get("after") == 0
            r.flog.append(dict(op="erase", address="0x080C0000", **({"late": True, "duration_us": fault["end_after_us"]}
                                                                     if late else {})))
            if late:
                r.stretch = fault["end_after_us"] / 1e6
                r.fault = None
        if r.stretch:  # the flash work outlasts the watchdog: the session ends by it
            r.t += r.stretch
            r.stretch = 0.0
            r.watchdog()
        if broken == "c3-token":
            r.new_token()
        if broken == "c3-reason":
            r.drop = 11
        return dict(status=0)
    with mock.patch.multiple(t_unarmed, Host=FakeHost, parse_regs=lambda d: d), \
            mock.patch.multiple(t_flash, set_tx_time=set_tx_time, tx_time=lambda u: 300_000), \
            mock.patch.object(t_mgmt, "secret_of", lambda c: b"s" * 32), \
            mock.patch.object(t_update, "updating", updating):
        t_unarmed.t_a3_47(ctx)
    return [c["name"] for c in ctx.checks if not c["ok"]], ctx


class Unarmed(unittest.TestCase):
    def test_correct_radio(self):
        bad, ctx = run()
        self.assertEqual(bad, [])
        self.assertGreaterEqual(len(ctx.checks), 14)

    def test_broken_radios(self):
        for broken, seen in (("arm0-token", "TX_ARM = 0 while not armed: no new token"),
                             ("arm0-reason", "TX_ARM = 0 while not armed: its answer"),
                             ("end-no-token", "a new token at the session end"),
                             ("takeover-no-reason", "drop reason 4 TAKEOVER"),
                             ("c3-token", "a C-3 change while not armed: no new token"),
                             ("c3-reason", "a C-3 change while not armed: no field")):
            bad, _ = run(broken)
            self.assertTrue(any(seen in b for b in bad), (broken, bad[:4]))


class StretchedC3(unittest.TestCase):
    """The A3 re-audit's -47: the C-3 change's flash work stretched past the watchdog (flash.delay): where the session
    ends by it, a new token, TX_ARM_STATE kept; where not, a part; without flash.delay a part."""

    def test_the_watchdog_end_over_the_flash_work_is_judged(self):
        bad, ctx = run(fixtures=["flash.delay"])
        self.assertEqual(bad, [])
        names = [c["name"] for c in ctx.checks]
        self.assertTrue(any("stretched to 1.5 s: the session ended only by its watchdog" in n for n in names), names)
        self.assertTrue(any("stretched to 1.5 s: that end issued a new token" in n for n in names), names)

    def test_no_watchdog_end_is_a_part_not_a_failure(self):
        # the reference model keeps serving C&C during flash.delay: 0072 allows the end, it does not require it
        bad, ctx = run("stretch-ignored", fixtures=["flash.delay"])
        self.assertEqual(bad, [])
        self.assertTrue(any("did not end by its watchdog" in p for p in ctx.parts), ctx.parts)

    def test_without_flash_delay_a_part(self):
        _, ctx = run()
        self.assertTrue(any("outlasts the watchdog" in p for p in ctx.parts))

    def test_emulator_a_late_erase_ends_the_session_by_its_watchdog(self):
        calls = []
        bad, ctx = run(fixtures=["flash.fault", "flash.log", "flash.delay"], kind="emulator", calls=calls)
        self.assertEqual((bad, ctx.parts), ([], []))
        self.assertIn(("flash.fault", dict(op="erase", after=0, end_after_us=1_500_000)), calls)
        self.assertNotIn("flash.delay", [c[0] for c in calls], "the emulator uses its late erase")
        names = [c["name"] for c in ctx.checks]
        self.assertTrue(any("stretched to 1.5 s: that end issued a new token" in n for n in names), names)
        self.assertTrue(any("ran 1500000 us" in n for n in ctx.notes), ctx.notes)
        self.assertIn(("flash.fault", dict(clear=True)), calls)

    def test_emulator_a_c3_change_that_erases_nothing_is_a_part(self):
        bad, ctx = run(fixtures=["flash.fault", "flash.log"], kind="emulator", erases=False)
        self.assertEqual(bad, [])
        self.assertTrue(any("erased nothing in the store" in p for p in ctx.parts), ctx.parts)

    def test_store_erases_reads_address_strings_ints_and_sectors(self):
        es = [dict(op="erase", address="0x080C0000"), dict(op="erase", address=0x080E0000), dict(op="erase", sector=7),
              dict(op="erase", address="0x08020000"), dict(op="program", address="0x080C0000")]
        self.assertEqual(len(t_unarmed.store_erases(es)), 3)


if __name__ == "__main__":
    unittest.main()
