"""T-B11-09 (B11.10; spec 7c8cb34's relabel): the ICMP half judged where the target offers icmp.unreach: counted,
logged, the session kept; without the fixture a part. Fakes, no network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from contextlib import contextmanager
from unittest import mock

from testbench import core, t_b5_more as b5
from testbench.core import Ctx


def run(offered=True, counts=True, logs=True, ends=False):
    state = {"icmp": 0, "log": [(0, 0, "start")], "busy": True, "takeovers": 0}
    fixtures = ["icmp.unreach"] if offered else []
    ctx = Ctx({"radio": {"ip": "127.0.0.1"}, "hosts": [{"ip": "127.0.0.1"}], "fixtures": fixtures})

    def fixture(op, /, **a):
        assert op == "icmp.unreach"
        if counts:
            state["icmp"] += 1
        if logs:
            state["log"].append((len(state["log"]), 0, f"ICMP port unreachable for the owner 127.0.0.1:{a['port']}"))
        if ends:
            state["busy"] = False
        return {}
    ctx.fixture = fixture

    class H:
        port = 17001

        def __init__(self, *a, **k):
            pass

        def __enter__(self):
            return self

        def __exit__(self, *a):
            return False

        def start(self, *a, **k):
            pass

        def stop(self, *a, **k):
            pass

        def recv(self, *a, **k):
            return []

        def discover(self, *a, **k):
            return [bytes([0, 0, 0, 0, 3 if state["busy"] else 2]) + bytes(55)]

    class M:
        def __init__(self, net):
            pass

        def __enter__(self):
            return self

        def __exit__(self, *a):
            return False

    def stats_now(c):
        return {"icmp_unreach": state["icmp"], "takeovers": state["takeovers"]}

    def status_count(h, s):
        state["takeovers"] += 1
        return 5
    with mock.patch.object(b5, "Host", H), mock.patch.object(b5, "radio_wait", lambda c, s: 0), \
            mock.patch.object(b5, "stats_now", stats_now), mock.patch.object(b5, "status_count", status_count), \
            mock.patch("testbench.mgmt.Mgmt", M), \
            mock.patch("testbench.mgmt.read_log", lambda c, first=0: [e for e in state["log"] if e[0] >= first]), \
            mock.patch.dict(core.REGISTRY, {"T-X": b5.t_b11_09}):
        return core.run_one("T-X", ctx)


class B11_09(unittest.TestCase):
    def test_counted_logged_kept_passes(self):
        r = run()
        self.assertEqual(r["status"], "pass", r)

    def test_not_counted_not_logged_or_ended_fails(self):
        for kw in ({"counts": False}, {"logs": False}, {"ends": True}):
            self.assertEqual(run(**kw)["status"], "fail", kw)

    def test_without_the_fixture_a_part(self):
        r = run(offered=False)
        self.assertEqual(r["status"], "skip")
        self.assertIn("icmp.unreach", r["reason"])


if __name__ == "__main__":
    unittest.main()
