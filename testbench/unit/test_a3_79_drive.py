"""T-A3-79's drive change after spec 258129ae: keyed at drive level 255, then a High Priority packet with drive level
128 while keyed (below the capped drive in force, else a lower level), not a lower LIMIT_FWD_POWER; the drive change's
case is not applicable only where the key case keyed (TX_STATE bit 0) with no drive DAC write (gate 326 N1: a key that
never came is no evidence). Fakes; no network.
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import contextlib
import unittest
from unittest import mock

from testbench import t_m3_faults as F
from testbench.core import Ctx


class Helpers(unittest.TestCase):
    def test_lower_drive(self):
        self.assertEqual(F.lower_drive(170), 128)  # tb's simulated P-PWR-1 at 100 W
        self.assertEqual(F.lower_drive(255), 128)
        self.assertEqual(F.lower_drive(128), 64)  # 128 is not below: a level below that
        self.assertEqual(F.lower_drive(85), 42)
        self.assertEqual(F.lower_drive(1), 0)
        self.assertIsNone(F.lower_drive(0))
        self.assertIsNone(F.lower_drive(None))

    def test_drive_in_force(self):
        self.assertEqual(F.drive_in_force(100_000), 170)  # 255 -> 150 W, linear (encodings.py)
        self.assertEqual(F.drive_in_force(200_000), 255)  # the host's drive level is the lower
        self.assertEqual(F.drive_in_force(50_000, host_drive=60), 60)
        self.assertIsNone(F.drive_in_force(None))


class FakeHost:
    def __init__(self, *a, **k):
        self.hp_kw, self.stopped = {}, 0

    def __enter__(self):
        return self

    def __exit__(self, *a):
        return False

    def recv_alive(self, *a, **k):
        return []

    def stop(self, *a, **k):
        self.stopped += 1


class FakeOwner:
    made = []

    def __init__(self, ctx, h):
        self.h, self.hp, self.sets, self.writes = h, {}, [], []
        FakeOwner.made.append(self)

    def setup(self, mode_class, **k):
        self.setup_hp = dict(self.hp)

    def set(self, **kw):
        self.hp = dict(self.hp, **kw)
        self.sets.append(dict(kw, ptt_now=self.hp.get("ptt")))

    def idle(self, s):
        pass

    def write(self, pairs, *a):
        self.writes.append(pairs)
        return []


def run(when, fired=False, key_case=F.DAC_FIRED, limit=100_000, keyed=1):
    FakeOwner.made = []
    calls = []
    ctx = Ctx({"radio": {"ip": "127.0.0.1"}, "fixtures": ["pa_dac.fail", "hw.observe"]})

    def fixture(op, **a):
        calls.append((op, a))
        if op == "pa_dac.fail" and a.get("read"):
            return {"state": "fired" if fired else "armed"}
        return {}
    ctx.fixture = fixture

    @contextlib.contextmanager
    def mgmt(*a, **k):
        yield None
    with mock.patch.object(F, "Host", FakeHost), mock.patch.object(F, "Owner", FakeOwner), \
            mock.patch.object(F, "read", lambda h, a: keyed), \
            mock.patch("testbench.mgmt.Mgmt", mgmt), mock.patch("testbench.t_mgmt.last_seq", lambda c: 0), \
            mock.patch("testbench.t_atu.read_limit", lambda h, a: limit):
        got = F.dac_fail_case(ctx, b"s", when, "case", key_case=key_case)
    return got, ctx, calls, FakeOwner.made[0]


class DriveChange(unittest.TestCase):
    def test_keyed_at_255_then_128_while_keyed_no_limit_write(self):
        got, ctx, calls, o = run("next")
        self.assertEqual(got, F.DAC_KEYED_NO_WRITE)
        self.assertEqual(o.setup_hp.get("drive"), 255)
        self.assertEqual(o.sets[0], {"ptt": True, "ptt_now": True})
        self.assertEqual(o.sets[1], {"drive": 128, "ptt_now": True})  # while keyed
        self.assertEqual(o.writes, [])  # no LIMIT_FWD_POWER write
        arm = [a for op, a in calls if op == "pa_dac.fail" and a.get("when")]
        self.assertEqual(arm, [{"when": "next", "channel": 1}])
        self.assertTrue(any("not judged, the drive write did not fail" in p for p in ctx.parts))

    def test_not_applicable_where_the_key_case_keyed_with_no_drive_write(self):
        _, ctx, _, _ = run("next", key_case=F.DAC_KEYED_NO_WRITE)
        self.assertEqual(ctx.parts, [])
        self.assertTrue(any("not applicable" in n and "0086" in n for n in ctx.notes))

    def test_a_key_that_never_came_is_no_evidence_a_part(self):  # gate 326 N1
        _, ctx, _, _ = run("next", key_case=F.DAC_NOT_JUDGED)
        self.assertTrue(any("not judged" in p for p in ctx.parts))
        self.assertFalse(any("not applicable" in n for n in ctx.notes))

    def test_a_level_below_the_drive_in_force_where_128_is_not(self):
        _, _, _, o = run("next", limit=75_000)  # 75 W -> drive 128 in force: 64
        self.assertEqual(o.sets[1]["drive"], 64)

    def test_no_level_below_a_part(self):
        _, ctx, calls, o = run("next", limit=0)
        self.assertEqual(o.sets, [])
        self.assertTrue(any("no drive level below" in p for p in ctx.parts))
        self.assertFalse([a for op, a in calls if op == "pa_dac.fail" and a.get("when")])

    def test_the_key_case_keys_at_255(self):
        got, ctx, _, o = run("key")
        self.assertEqual(got, F.DAC_KEYED_NO_WRITE)  # keyed, the fixture not fired
        self.assertEqual(o.setup_hp.get("drive"), 255)
        self.assertEqual(o.sets[0]["ptt"], True)
        self.assertTrue(ctx.parts)  # not fired: a part at the key itself

    def test_the_key_case_not_keyed_not_judged(self):
        got, ctx, _, _ = run("key", keyed=0)
        self.assertEqual(got, F.DAC_NOT_JUDGED)
        self.assertTrue(any("not keyed" in p for p in ctx.parts))


if __name__ == "__main__":
    unittest.main()
