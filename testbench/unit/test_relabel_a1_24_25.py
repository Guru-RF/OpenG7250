"""Spec 7c8cb34's relabels (the coordinator, 6 Dec): T-A1-25's 57 and T-A1-24's trial half run on a locked radio; the
armed halves are parts there. Fakes, no network. GPL-3.0-or-later, (c) 2026 ON8ST."""
import unittest
from contextlib import contextmanager
from unittest import mock

from testbench import core, t_radio_bodies as rb
from testbench.core import Ctx


class H:
    def __init__(self, *a, **k):
        pass

    def __enter__(self):
        return self

    def __exit__(self, *a):
        return False

    def keepalive(self, **k):
        pass

    def stop(self, *a, **k):
        pass


def run(fn, status=57, tx_bit4=0):
    ctx = Ctx({"radio": {"ip": "192.0.2.1"}})

    class U:
        def req(self, cmd, payload=b""):
            return {"status": status}

    @contextmanager
    def updating(ctx_, s, restart_at_end=True):
        yield U()
    with mock.patch.object(rb, "Host", H), mock.patch.object(rb, "plain_owner", lambda h, mc=1: []), \
            mock.patch.object(rb, "words", lambda h: (0, 0)), \
            mock.patch("testbench.t_mgmt.secret_of", lambda c: b"s" * 32), \
            mock.patch("testbench.t_emu_a3.tx_path", lambda c, h: tx_bit4 == 1), \
            mock.patch("testbench.t_update.updating", updating), \
            mock.patch.dict(core.REGISTRY, {"T-X": fn}):
        return core.run_one("T-X", ctx)


class A1_25(unittest.TestCase):
    def test_locked_the_57_judged_and_the_armed_cases_a_part(self):
        r = run(rb.t_a1_25)
        self.assertEqual(r["status"], "skip", r)
        self.assertTrue(all(c["ok"] for c in r["checks"]), r["checks"])
        self.assertIn("need an arm", r["reason"])

    def test_another_status_fails(self):
        self.assertEqual(run(rb.t_a1_25, status=0)["status"], "fail")


if __name__ == "__main__":
    unittest.main()
