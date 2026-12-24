"""T-A1-68 / T-A1-09 (A1.8, 0044): 'still a trial' and 'confirmed after 10 s' counted from the trial's network up,
the first OPEN of 7251 in sock.log after the UPDATE_ACTIVATE reply, against the hw.observe stamp after each
IDENTIFY reply. A fake emulator: a trial that opens its management socket at `open_s` and confirms itself 10 s
later. No network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import struct
import unittest
from unittest import mock

from testbench import t_update as U
from testbench.core import Ctx

ACT_S = 100.0  # emulated s of the UPDATE_ACTIVATE reply


class Emu:
    def __init__(self, open_s, confirm_after_s=10.0, reach_s=None):
        self.t = ACT_S + 0.3
        self.open_s = open_s  # None: no OPEN of 7251 after the activate
        self.confirm_at = None if open_s is None else open_s + confirm_after_s
        self.reach_s = reach_s if reach_s is not None else (open_s if open_s is not None else ACT_S + 9)
        self.t = max(self.t, self.reach_s + 0.2)  # the bench reaches the radio after it opened
        self.advanced = []
        self.boot_t = ACT_S + 1.0  # the trial's start (the commanded reset)

    def fixture(self, name, /, **a):
        if name == "hw.observe":
            return dict(t_us=int(self.t * 1e6))
        if name == "time.advance":
            self.advanced.append(a["us"] / 1e6)
            self.t += a["us"] / 1e6
            return dict(t_us=int(self.t * 1e6))
        if name == "sock.log" and a.get("action") == "read":
            e = [dict(t_us=int((ACT_S - 20) * 1e6), boot=1, action="OPEN", port=7251)]  # the old image's: before
            if self.open_s is not None:
                e += [dict(t_us=int((ACT_S + 2) * 1e6), boot=1, action="OPEN", port=68),
                      dict(t_us=int(self.open_s * 1e6), boot=1, action="OPEN", port=7251),
                      dict(t_us=int((self.open_s + 4) * 1e6), boot=1, action="OPEN", port=7251)]  # a borrow's end
            return dict(count=len(e), dropped=0, entries=e[a.get("from", 0):])
        return {}

    def identify(self):
        self.t += 0.05
        confirmed = self.confirm_at is not None and self.t >= self.confirm_at
        up_ms = int((self.t - self.boot_t) * 1000)
        return {10: b"\x00" if confirmed else b"\x01", 23: b"\x02", 16: struct.pack(">I", up_ms)}


def run(emu, counted=True):
    fx = ["hw.observe", "sock.log", "time.advance"] if counted else ["time.advance"]
    ctx = Ctx(dict(radio=dict(ip="169.254.1.2"), fixtures=fx))
    ctx.fixture = emu.fixture
    ctx.__dict__["_activated_t_us"] = int(ACT_S * 1e6)
    u = mock.Mock()
    u.identify = emu.identify
    with mock.patch.object(U.time, "sleep", lambda s: None):
        U.trial_confirms(ctx, u, (1, 2, (1, 0, 0), (1, 0, 1)), U.net_up_offered(ctx))
    return ctx


def by_name(ctx, part):
    return [c for c in ctx.checks if part in c["name"]]


class NetUp(unittest.TestCase):
    def test_pure(self):
        sock = [dict(t_us=5, boot=1, action="OPEN", port=7251), dict(t_us=50, boot=1, action="OPEN", port=7251),
                dict(t_us=60, boot=1, action="OPEN", port=7251)]
        self.assertEqual(U.network_up_us(sock, 10), 50)
        self.assertIsNone(U.network_up_us(sock, 70))
        self.assertIsNone(U.network_up_us([], 0))
        self.assertIsNone(U.network_up_us(sock + [dict(t_us=1, boot=2, action="OPEN", port=1024)], 0))  # a newer boot

    def test_open_early_advances_then_judges(self):
        emu = Emu(open_s=ACT_S + 3.0)
        ctx = run(emu)
        trial = by_name(ctx, "still a trial")
        self.assertEqual(len(trial), 1)
        self.assertTrue(trial[0]["ok"], trial)
        self.assertIn("7251 OPEN at 103.000 s", trial[0]["detail"])
        self.assertIn("hw.observe after the IDENTIFY reply at", trial[0]["detail"])
        self.assertGreater(emu.advanced[0], 0)  # advanced to 8 s with the network up first
        self.assertTrue(by_name(ctx, "confirmed")[0]["ok"])
        self.assertFalse(ctx.no_pass)

    def test_open_late_at_13_9_s_uptime_is_judged(self):
        """The fw-4e567d2 run: first reached at 13.9 s of uptime, after the link-local probe; under the old rule
        not judged, now judged as 0.25 s with the network up."""
        emu = Emu(open_s=ACT_S + 1.0 + 13.65)
        ctx = run(emu)
        trial = by_name(ctx, "still a trial")
        self.assertEqual(len(trial), 1)
        self.assertTrue(trial[0]["ok"])
        self.assertTrue(by_name(ctx, "confirmed")[0]["ok"])
        old = run(Emu(open_s=ACT_S + 1.0 + 13.65), counted=False)  # the uptime rule: not judged, a note
        self.assertEqual(by_name(old, "still a trial"), [])
        self.assertTrue(any("not judged" in n for n in old.notes))

    def test_no_open_is_a_part(self):
        ctx = run(Emu(open_s=None))
        self.assertTrue(ctx.no_pass)
        self.assertTrue(ctx.parts)
        self.assertTrue(any("network up not found" in n for n in ctx.notes))
        self.assertEqual(ctx.checks, [])

    def test_confirmation_counted_from_the_open(self):
        emu = Emu(open_s=ACT_S + 14.65)
        ctx = run(emu)
        c = by_name(ctx, "confirmed")[0]
        self.assertTrue(c["ok"])
        self.assertIn("7251 OPEN at 114.650 s", c["detail"])
        self.assertGreaterEqual(emu.t - emu.open_s, U.CONFIRMED_AFTER_S)  # judged no sooner than OPEN + 11 s
        self.assertLess(emu.t - emu.open_s, U.CONFIRMED_AFTER_S + 0.5)
        # a trial that confirms only 12 s after its network up fails at OPEN + 11 s
        late = run(Emu(open_s=ACT_S + 14.65, confirm_after_s=12.0))
        self.assertFalse(by_name(late, "confirmed")[0]["ok"])


if __name__ == "__main__":
    unittest.main()
