"""T-A1-51's 'A's repeat after the 0 reply gets the stored 0 until the reset', judged where the reset does not follow
the reply at once (the emulator; the review of rows that end on a part, group 3). Fakes, no network.
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from unittest import mock

from testbench import core, t_reset_rf as R


class FakeMgmt:
    def __init__(self, replies):
        self.replies = list(replies)
        self.sent = []

    def __enter__(self):
        return self

    def __exit__(self, *a):
        return False

    def raw(self, data, timeout=0.5):
        self.sent.append(data)
        return self.replies.pop(0) if self.replies else []


def go(kind, replies):
    ctx = core.Ctx({"kind": kind, "radio": {"ip": "x"}, "fixtures": ["sensor.set"]})
    m = FakeMgmt(replies)
    waits = []
    with mock.patch.object(R, "Mgmt", lambda net, **k: m), mock.patch.object(R, "signed", lambda c, a, s, cmd: b"D"), \
            mock.patch("testbench.t_m3_faults.sensors", lambda c, **k: None), \
            mock.patch("testbench.p2.wait_reachable", lambda c, label, t: waits.append(label)):
        r = R.repeat_after_zero(ctx, b"s")
    return r, ctx, m, waits


class RepeatAfterZero(unittest.TestCase):
    def test_the_stored_0_with_the_same_id_judged(self):
        r, ctx, m, waits = go("emulator", [[{"status": 0, "id": 7}], [{"status": 0, "id": 7}]])
        self.assertTrue(r)
        self.assertEqual([c["ok"] for c in ctx.checks], [True, True])
        self.assertEqual(m.sent, [b"D", b"D"])  # the repeat byte for byte
        self.assertEqual(len(waits), 1)

    def test_another_status_on_the_repeat_fails(self):
        r, ctx, _, _ = go("emulator", [[{"status": 0, "id": 7}], [{"status": 1, "id": 7}]])
        self.assertTrue(r)
        self.assertFalse(ctx.checks[-1]["ok"])

    def test_no_answer_the_reset_first_noted_not_judged(self):
        r, ctx, _, _ = go("emulator", [[{"status": 0, "id": 7}], []])
        self.assertFalse(r)
        self.assertTrue(any("reset came first" in n for n in ctx.notes))

    def test_the_model_not_run(self):
        r, ctx, m, _ = go("refmodel", [])
        self.assertEqual((r, m.sent, ctx.checks), (False, [], []))


if __name__ == "__main__":
    unittest.main()
