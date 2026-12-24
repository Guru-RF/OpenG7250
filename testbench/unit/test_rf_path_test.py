"""T-A1-109 (0125): RF_PATH_TEST judged on a fake measurement build that keeps 0125's rules, and on a release build
(16). A fake whose test state outlives its 2 s, or that keeps it over a session start, fails. No network.
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from contextlib import contextmanager
from unittest import mock

from testbench import core, t_proposed as tp
from testbench.core import Ctx


class Fake:
    def __init__(self, measurement=True, keeps_on_session=False, outlives=False):
        self.state, self.session, self.flag = None, False, False
        self.measurement, self.keeps, self.outlives = measurement, keeps_on_session, outlives

    def req(self, cmd, payload=b""):
        if cmd == "RF_PATH_TEST":
            if not self.measurement:
                return {"status": 16}
            if len(payload) != 2:
                return {"status": 17}
            if self.session:
                return {"status": 57}
            if self.flag or payload[1] > 1:
                return {"status": 48}
            self.state = None if payload == b"\x00\x00" else (payload[0], payload[1])
            return {"status": 0, "payload": bytes(8)}
        if cmd == "SET_MEASUREMENT_FLAG":
            self.flag = payload[:4] != bytes(4)
            return {"status": 0, "payload": payload}
        return {"status": 0, "payload": b""}

    def observe(self):
        tr = self.state[1] if self.state else 0
        lines = {k: (1 - v if tr else v) for k, v in tp.RX_LEVELS.items()}
        return {"tr_lines": lines, "spi1_a": {"oe_PA10": 0 if self.state else 1, "last_frame": self.state[0] if self.state else 0},
                "pa_dac": {"reset_PB14": 0, "bias_nonzero_ever": False}}


def run(fake):
    ep = {"radio": {"ip": "127.0.0.1"}, "fixtures": ["hw.observe"]}
    if fake.measurement:
        ep["model"] = {"measurement_build": True}
    ctx = Ctx(ep)
    ctx.fixture = lambda op, **a: fake.observe()

    @contextmanager
    def updating(ctx_, s, restart_at_end=True):
        yield fake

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
            fake.session = False

    def session(h):
        fake.session = True
        if not fake.keeps:
            fake.state = None
        return []

    def radio_wait(c, s):
        if not fake.outlives:
            fake.state = None
    with mock.patch.object(tp, "Host", H), mock.patch.object(tp, "session", session), \
            mock.patch.object(tp, "read", lambda h, a: 0), \
            mock.patch("testbench.core.radio_wait", radio_wait), \
            mock.patch("testbench.t_update.secret", lambda c: b"s" * 32), \
            mock.patch("testbench.t_update.updating", updating), \
            mock.patch.dict(core.REGISTRY, {"T-X": tp.t_a1_109}):
        return core.run_one("T-X", ctx)


class A1_109(unittest.TestCase):
    def test_a_measurement_build_of_0125(self):
        r = run(Fake())
        self.assertEqual(r["status"], "skip", r)  # parts: 50 while armed, the forced PB14
        self.assertTrue(all(c["ok"] for c in r["checks"]), [c for c in r["checks"] if not c["ok"]])

    def test_a_release_build_16(self):
        r = run(Fake(measurement=False))
        self.assertTrue(all(c["ok"] for c in r["checks"]) and r["checks"], r)

    def test_a_state_that_outlives_2_s_or_a_session_start_fails(self):
        self.assertEqual(run(Fake(outlives=True))["status"], "fail")
        self.assertEqual(run(Fake(keeps_on_session=True))["status"], "fail")


if __name__ == "__main__":
    unittest.main()
