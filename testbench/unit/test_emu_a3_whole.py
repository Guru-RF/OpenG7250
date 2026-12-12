"""T-A3-69 to -77 on the emulator (coordinator, 8 Dec): T-A3-74 and T-A3-77 pass with their keyed halves as parts;
T-A3-69 (no SEND only, lock evidence) and T-A3-71 (A3.6's safe state, not its A3.4 claim) stay whole and skip with a
part. No network. GPL-3.0-or-later, (c) 2026 ON8ST."""
import unittest
from unittest import mock

from testbench import core, t_emu_a3  # noqa: F401  (registers the tests)


def run_like(tid):
    """A stand-in with the registered test's `whole`: one passing check and one named part, as on a TX-locked image."""
    def stub(ctx):
        ctx.check("an unkeyed check", True, "")
        ctx.part("the keyed half: " + t_emu_a3.M4)
    stub.whole = getattr(core.REGISTRY[tid], "whole", False)
    ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}})
    with mock.patch.dict(core.REGISTRY, {"T-X": stub}):
        return core.run_one("T-X", ctx)


class Whole(unittest.TestCase):
    def test_register_halves_pass_with_parts(self):
        for tid in ("T-A3-74", "T-A3-77"):
            r = run_like(tid)
            self.assertEqual(r["status"], "pass", (tid, r))
            self.assertTrue(r.get("parts"), (tid, r))

    def test_no_send_only_and_the_safe_state_stay_whole(self):
        for tid in ("T-A3-69", "T-A3-71"):
            self.assertEqual(run_like(tid)["status"], "skip", tid)


class NoSendBias(unittest.TestCase):
    """no_send reads bias channels 2, 7, 8 at hw.observe pa_dac.ch index channel - 1 (format v1.3)."""

    def bias_check(self, ch):
        ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": ["hw.observe"]})
        obs = {"pins": {}, "tr_lines": dict(t_emu_a3.RX_TR), "pa_dac": {"ch": ch}}
        with mock.patch.object(ctx, "fixture", lambda op, **a: obs), mock.patch.object(t_emu_a3, "read", lambda h, r: 0), \
                mock.patch.object(t_emu_a3, "tx_path", lambda c, h: True):
            t_emu_a3.no_send(ctx, None, "x", False)
        return next(c for c in ctx.checks if "bias" in c["name"])["ok"]

    def test_channel_3_is_not_a_bias_channel(self):
        self.assertTrue(self.bias_check([0, 0, 500, 0, 0, 0, 0, 0]))

    def test_channels_2_7_8(self):
        for idx in (1, 6, 7):
            ch = [0] * 8
            ch[idx] = 9
            self.assertFalse(self.bias_check(ch), idx)


class T_A3_71_Keyed(unittest.TestCase):
    """openg7250, 12 Dec: T-A3-71 through the emu-keys path: drive 255 at L 100 W SSB gives DAC channel 1 code 682
    (drive 170, tb's 150 W P-PWR-1), a lower LIMIT_FWD_POWER a lower code."""

    def test_the_map(self):
        self.assertEqual([(t_emu_a3.capped_drive(l), t_emu_a3.drive_code(t_emu_a3.capped_drive(l)))
                          for l in (100_000, 50_000, 200_000)], [(170, 682), (85, 341), (255, 1023)])

    def test_drive_codes_from_the_trace(self):
        ev = [dict(t_us=5, kind="pa_dac", channel=1, value=600), dict(t_us=20, kind="pa_dac", channel=1, value=682),
              dict(t_us=21, kind="pa_dac", channel=2, value=3), dict(t_us=30, kind="pa_dac", channel=1, value=0)]
        self.assertEqual(t_emu_a3.drive_codes(ev, 10), [682])

    def go(self, keys=True, got=None, trace="t.jsonl"):
        ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": ["hw.observe", "hw.trace"]})
        ctx.trace_file = trace
        h = mock.MagicMock()
        h.__enter__.return_value = h
        with mock.patch.object(t_emu_a3, "Host", lambda net: h), mock.patch.object(t_emu_a3, "up", lambda *a, **k: []), \
                mock.patch.object(t_emu_a3, "no_send", lambda *a: ctx.check("no send", True, "")), \
                mock.patch.object(t_emu_a3, "tx_path", lambda c, h: keys), \
                mock.patch.object(t_emu_a3, "keyed_codes", lambda c, h: got):
            t_emu_a3.t_a3_e03(ctx)
        return ctx

    def test_codes_at_the_cap_and_lower_pass(self):
        ctx = self.go(got={100_000: (1, [682]), 50_000: (1, [341])})
        self.assertEqual([c["ok"] for c in ctx.checks], [True] * 6)
        self.assertEqual(ctx.parts, [])

    def test_a_code_above_the_cap_fails(self):
        ctx = self.go(got={100_000: (1, [700]), 50_000: (1, [341])})
        self.assertFalse(next(c for c in ctx.checks if "L 100 W" in c["name"] and "code" in c["name"])["ok"])

    def test_the_same_code_after_a_lower_limit_fails(self):
        ctx = self.go(got={100_000: (1, [341]), 50_000: (1, [341])})
        self.assertFalse(next(c for c in ctx.checks if "lower code" in c["name"])["ok"])

    def test_not_keyed_fails_and_judges_no_code(self):
        ctx = self.go(got={100_000: (0, []), 50_000: (0, [])})
        self.assertEqual([c["ok"] for c in ctx.checks if "keyed" in c["name"]], [False, False])
        self.assertFalse(any("lower code" in c["name"] for c in ctx.checks))

    def test_tx_locked_keeps_the_parts(self):
        ctx = self.go(keys=False)
        self.assertEqual(len(ctx.parts), 2)

    def test_no_trace_a_skip(self):
        with self.assertRaises(core.Skip):
            self.go(got={}, trace=None)


class T_A3_73_Coupler(unittest.TestCase):
    """openg7250, 12 Dec: the coupler reads while keyed: inside L no REDUCE; above L REDUCE, then UNKEY 200 to 210 ms
    after it while still over (spec 6c5f83f1)."""

    @staticmethod
    def trace(reduce_at=1_100_000, unkey_at=1_305_000):
        ev = [dict(t_us=1_000_000 + 10 * c, kind="pa_dac", channel=c, value=500) for c in (2, 7, 8)]
        ev.append(dict(t_us=1_000_100, kind="pa_dac", channel=1, value=682))
        if reduce_at:
            ev.append(dict(t_us=reduce_at, kind="pa_dac", channel=1, value=341))
        if unkey_at:
            ev += [dict(t_us=unkey_at, kind="pa_dac", channel=c, value=0) for c in (2, 7, 8)]
            ev.append(dict(t_us=unkey_at, kind="pa_dac", channel=1, value=0))
        return ev

    def test_reduce_and_unkey_times(self):
        self.assertEqual(t_emu_a3.reduce_and_unkey_us(self.trace(), 1_000_000), (1_100_000, 1_305_000))
        self.assertEqual(t_emu_a3.reduce_and_unkey_us(self.trace(reduce_at=None), 1_000_000), (None, None))
        self.assertEqual(t_emu_a3.reduce_and_unkey_us([], 0), (None, None))

    def go(self, keys=True, states=((1, 0), (0, 1)), trace=None):
        ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": ["hw.observe", "sensor.set", "hw.trace"]})
        ctx.trace_file = "t.jsonl"
        h = mock.MagicMock()
        h.__enter__.return_value = h
        calls, it = [], iter(states)
        fix = lambda op, **a: calls.append((op, a)) or {}

        def keyed(ctx, h, fwd, secs):
            k, r = next(it)
            return 1_000_000, k | r << 2
        with mock.patch.object(t_emu_a3, "Host", lambda net: h), mock.patch.object(t_emu_a3, "tx_path", lambda c, h: keys), \
                mock.patch.object(t_emu_a3, "keyed_with_fwd", keyed), mock.patch.object(ctx, "fixture", fix), \
                mock.patch("testbench.trace.load", lambda f: self.trace() if trace is None else trace):
            t_emu_a3.t_a3_e05(ctx)
        return ctx, calls

    def test_inside_then_above_l_passes(self):
        ctx, calls = self.go()
        self.assertEqual([c["ok"] for c in ctx.checks], [True] * 4, ctx.checks)
        self.assertEqual(calls[-1], ("sensor.set", {"name": "fwd_power_mw", "value": 0}))  # put back

    def test_an_unkey_too_late_fails(self):
        ctx, _ = self.go(trace=self.trace(unkey_at=1_330_000))
        self.assertFalse(next(c for c in ctx.checks if "UNKEY" in c["name"])["ok"])

    def test_a_reduce_inside_l_fails(self):
        ctx, _ = self.go(states=((1, 1), (0, 1)))
        self.assertFalse(ctx.checks[0]["ok"])

    def test_tx_locked_a_skip(self):
        with self.assertRaises(core.Skip) as e:
            self.go(keys=False)
        self.assertIn("emu-keys", str(e.exception))


if __name__ == "__main__":
    unittest.main()
