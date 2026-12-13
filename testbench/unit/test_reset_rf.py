"""T-A1-36, -41, -49, -51 (A1.9 commanded resets with RF still present): the bench's pieces without a radio: the wait
for a reply that comes at t_reset_wait, the threshold mode set and put back, and the unkey, disarm and fault reads.
No network. GPL-3.0-or-later, (c) 2026 ON8ST."""
import unittest
from unittest import mock

from testbench import core, t_reset_rf as R


class Clock:
    def __init__(self):
        self.t = 0.0

    def now(self):
        return self.t


class M:
    """listen answers after `after` s of the clock; each listen call is 0.1 s."""

    def __init__(self, clock, after, status=59):
        self.clock, self.after, self.status = clock, after, status

    def listen(self, data, timeout):
        self.clock.t += timeout
        return [{"status": self.status}] if self.clock.t >= self.after else []


class Awaited(unittest.TestCase):
    def test_the_reply_at_t_reset_wait(self):
        c = Clock()
        r, dt = R.awaited(M(c, 2.0), b"x", None, clock=c)
        self.assertEqual(R.status_of(r), 59)
        self.assertAlmostEqual(dt, 2.0, places=5)

    def test_none_by_the_limit(self):
        c = Clock()
        r, dt = R.awaited(M(c, 9.0), b"x", None, limit_s=1.0, clock=c)
        self.assertIsNone(r)
        self.assertGreaterEqual(dt, 1.0)

    def test_the_owner_kept_alive_meanwhile(self):
        c = Clock()
        h = mock.Mock(hp_kw={"ptt": True})
        R.awaited(M(c, 0.35), b"x", h, clock=c)
        self.assertEqual(h.keepalive.call_count, 3)


class Threshold(unittest.TestCase):
    def test_set_and_put_back(self):
        ctx = core.Ctx({"kind": "refmodel", "radio": {"ip": "x"}, "fixtures": ["build.prf3"],
                        "model": {"build_prf3": "mode1"}})
        calls = []
        with mock.patch.object(ctx, "fixture", lambda op, **a: calls.append((op, a.get("value"))) or {}), \
                mock.patch("testbench.t_m3_faults.leave", lambda c: calls.append(("leave", None))):
            prev = R.threshold_mode(ctx)
            R.put_back(ctx, prev)
        self.assertEqual(calls, [("build.prf3", "mode0:1000"), ("build.prf3", "mode1"), ("leave", None)])

    def test_without_build_prf3_noted(self):
        ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": []})
        self.assertIsNone(R.threshold_mode(ctx))
        self.assertTrue(any("threshold mode" in n for n in ctx.notes))


class Reads(unittest.TestCase):
    def test_unkeyed_disarmed_fault(self):
        vals = {0x0203: 0x0000, 0x0202: MAINT << 16 if (MAINT := R.MAINTENANCE) else 0, R.FAULT_CODE: 10}
        ctx = core.Ctx({"kind": "refmodel", "radio": {"ip": "x"}})
        with mock.patch.object(R, "read", lambda h, a: vals.get(a)):
            R.unkeyed_disarmed_fault(ctx, None, "RESTART")
        self.assertEqual([c["ok"] for c in ctx.checks], [True, True, True])

    def test_registered_whole(self):
        import testbench.__main__  # noqa: F401
        for tid in ("T-A1-36", "T-A1-37", "T-A1-41", "T-A1-49", "T-A1-51"):
            self.assertTrue(core.REGISTRY[tid].whole, tid)


class ArmDuringWait(unittest.TestCase):
    """spec 976e69e1: T-A1-49's owner arm during the wait for RF gone gets MAINTENANCE (reject reason 8)."""
    def test_arm_reject(self):
        self.assertEqual(R.arm_reject(8 << 8), (0, R.ARM_MAINTENANCE))
        self.assertEqual(R.arm_reject(1), (1, 0))
        self.assertIsNone(R.arm_reject(None))

    def test_arm_wanted_follows_the_fault(self):
        self.assertEqual(R.arm_wanted(R.RF_NOT_KEYED), R.ARM_IN_FAULT)
        self.assertEqual((R.arm_wanted(0), R.arm_wanted(None)), (R.ARM_MAINTENANCE, R.ARM_MAINTENANCE))

    def test_t_a1_49_arms_during_the_wait(self):
        import inspect
        src = inspect.getsource(R.t_a1_49)
        self.assertIn("arm_wanted(fc)", src)
        self.assertLess(src.index("arm_wanted(fc)"), src.index('"all three inside t_reset_wait"'))


class Abandon(unittest.TestCase):
    """T-A1-37: the abandonment logged without its restart."""
    def test_logged_not_made(self):
        self.assertTrue(R.abandon_judgement(["x", "update abandoned: restart not made, RF present (A1.9)"])[0])

    def test_a_restart_fails(self):
        self.assertFalse(R.abandon_judgement(["update abandoned: restart not made, RF present (A1.9)",
                                              "restart: update-abandoned", "start after software: log kept"])[0])

    def test_nothing_logged_fails(self):
        self.assertFalse(R.abandon_judgement(["other"])[0])

    def test_needs_the_clock(self):
        ctx = core.Ctx({"kind": "refmodel", "radio": {"ip": "x"}, "fixtures": ["sensor.set", "power.cycle"]})
        with self.assertRaises(core.Skip) as e:
            R.t_a1_37(ctx)
        self.assertIn("time.advance", str(e.exception))


class A1_41ThirdClaim(unittest.TestCase):
    """Spec 2ea763d3: what the reset restores is T-A1-39's (a note naming it); the atomicity stays T-A1-41's (a part
    here); the citation is T-A1-39, not T-A1-93."""

    def test_note_and_part(self):
        import inspect
        from testbench import t_reset_rf
        fn = next(f for f in vars(t_reset_rf).values() if getattr(f, "__name__", "") == "t_a1_41")
        src = inspect.getsource(fn)
        self.assertNotIn("T-A1-93", src)
        self.assertIn('ctx.notes.append("what FACTORY_RESET restores and keeps (Table A1-4): judged in T-A1-39', src)
        self.assertIn("Atomicity", src[src.index("ctx.part("):])


if __name__ == "__main__":
    unittest.main()
