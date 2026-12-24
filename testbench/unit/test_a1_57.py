"""T-A1-57: the controller put back with ctrl.set present at the end (emu 14b0f772 accepts it, 9 Dec): called
after absent and silent, also when a case fails, and an error of the put-back is no longer swallowed into a note.
No network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from unittest import mock

from testbench import core, p2, t_mgmt as M


class H:
    def __init__(self, *a):
        pass

    def __enter__(self):
        return self

    def __exit__(self, *a):
        return False

    def discover(self):
        return True

    def start(self):
        pass

    def stop(self):
        pass

    def recv_alive(self, s):
        return [(p2.PORT_DDC, b"", 0.0)] * 10


def run(put_back_error=None, fail_in="nothing"):
    ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": ["ctrl.set"]})
    calls = []

    def fixture(op, **a):
        calls.append((op, a.get("state")))
        if a.get("state") == "present" and put_back_error:
            raise core.Skip(put_back_error)
        if a.get("state") == fail_in:
            raise RuntimeError("case broke")
        return {}

    class C:
        def __enter__(self):
            return self

        def __exit__(self, *a):
            return False
    with mock.patch.object(ctx, "fixture", fixture), mock.patch.object(M, "m", lambda ctx: C()), \
            mock.patch.object(M, "identify", lambda ctx, c: {19: b"\x00"}), mock.patch.object(M, "radio_pause", lambda s: None), \
            mock.patch.object(p2, "Host", H), mock.patch.object(p2, "ddc0_offered", lambda ctx, h: False):
        try:
            M.t_a1_57(ctx)
            err = None
        except Exception as e:
            err = e
    return ctx, calls, err


class PutBack(unittest.TestCase):
    def test_present_after_absent_and_silent(self):
        ctx, calls, err = run()
        self.assertIsNone(err)
        self.assertEqual(calls, [("ctrl.set", "absent"), ("ctrl.set", "silent"), ("ctrl.set", "present")])
        self.assertFalse([n for n in ctx.notes if "put-back" in n])

    def test_put_back_also_when_a_case_breaks(self):
        _, calls, err = run(fail_in="silent")
        self.assertIsInstance(err, RuntimeError)
        self.assertEqual(calls[-1], ("ctrl.set", "present"))

    def test_a_put_back_error_is_not_swallowed(self):
        ctx, _, err = run(put_back_error="unknown state")
        self.assertIsInstance(err, core.Skip)
        self.assertFalse([n for n in ctx.notes if "put-back" in n])


if __name__ == "__main__":
    unittest.main()
