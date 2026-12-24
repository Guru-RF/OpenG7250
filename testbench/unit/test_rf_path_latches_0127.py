"""T-A1-111 (0127): the 5-byte RF_PATH_TEST judged on a fake measurement build that keeps 0127's rules, and on broken
ones: a 2-byte command that writes the latches, an arm accepted under the flag after the write, a log line without the
values. No network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from contextlib import contextmanager
from unittest import mock

from testbench import core, t_proposed as tp
from testbench.core import Ctx


class Fake:
    def __init__(self, broken=None, values=True):
        self.broken, self.values = broken, values
        self.state, self.flag, self.locked = None, False, False
        self.strobes, self.latched, self.log = [0, 0, 0], [0, 0, 0], []

    def req(self, cmd, payload=b""):
        if cmd == "RF_PATH_TEST":
            if len(payload) not in (2, 5):
                return {"status": 17}
            if self.flag or payload[1] > 1 or (len(payload) == 5 and payload[1] != 0):
                return {"status": 48}
            line = f"rf-path test: frame 0x{payload[0]:02x} tr {payload[1]} source 127.0.0.1:9"
            if len(payload) == 5 or self.broken == "two-writes":
                vals = payload[2:5] if len(payload) == 5 else b"\0\0\0"
                self.strobes = [n + 1 for n in self.strobes]
                self.latched = list(vals)
                self.locked = self.broken != "arms"
            self.state = (payload[0], payload[1])
            self.log.append(line)
            if len(payload) == 5 and self.broken != "no-values-logged":  # the next entry (6e087db)
                self.log.append("rf-path test latches " + " ".join(f"0x{v:02x}" for v in payload[2:5]))
            return {"status": 0, "payload": bytes(8)}
        if cmd == "SET_MEASUREMENT_FLAG":
            self.flag = payload[:4] != bytes(4)
            return {"status": 0, "payload": payload}
        if cmd == "RESTART":
            self.locked, self.flag, self.state = False, False, None
            return {"status": 0}
        return {"status": 0, "payload": b""}

    def observe(self):
        o = {"atu_latch_writes": dict(zip(tp.LATCHES, self.strobes)), "pa_dac": {"reset_PB14": 0},
             "pins": {k: {"mode": "output", "level": 1} for k in tp.LATCHES}}
        if self.values:
            o["atu_latch_values"] = dict(zip(tp.LATCHES, self.latched))
        return o


def run(fake):
    ctx = Ctx({"radio": {"ip": "127.0.0.1"}, "fixtures": ["hw.observe"], "model": {"measurement_build": True}})
    ctx.fixture = lambda op, **a: fake.observe()

    class U:
        c = None

        def req(self, cmd, payload=b""):
            return fake.req(cmd, payload)

    @contextmanager
    def updating(ctx_, s, restart_at_end=True):
        yield U()
        if restart_at_end:
            fake.req("RESTART")

    class H:
        def __init__(self, *a, **k):
            pass

        def __enter__(self):
            return self

        def __exit__(self, *a):
            return False

        def stop(self, *a, **k):
            fake.flag = False  # the flag ends with the session (0105)

    def bare_owner(ctx_, h, arm):
        ok = fake.flag and not fake.locked
        return None, (1 if ok else 12 << 8), bytes(0x40)

    def read_log(c, first=0, complete=False):
        return [(i, 0, t) for i, t in enumerate(fake.log)][first:]

    def restart_cmd(ctx_, s):
        fake.req("RESTART")
        return True
    with mock.patch.object(tp, "Host", H), mock.patch.object(tp, "bare_owner", bare_owner), \
            mock.patch("testbench.mgmt.read_log", read_log), \
            mock.patch("testbench.t_atu.atu_state", lambda h: 5), \
            mock.patch("testbench.t_stored.restart_cmd", restart_cmd), \
            mock.patch("testbench.p2.wait_reachable", lambda *a, **k: 0.0), \
            mock.patch("testbench.core.radio_wait", lambda c, s: None), \
            mock.patch("testbench.t_update.secret", lambda c: b"s" * 32), \
            mock.patch("testbench.t_update.updating", updating), \
            mock.patch.dict(core.REGISTRY, {"T-X": tp.t_a1_111}):
        return core.run_one("T-X", ctx)


def failed(r):
    return [c["name"] for c in r["checks"] if not c["ok"]]


class A1_111(unittest.TestCase):
    def test_a_measurement_build_of_0127(self):
        r = run(Fake())
        self.assertEqual(failed(r), [])
        self.assertEqual(r["status"], "pass", r)

    def test_without_latch_values_a_part(self):
        r = run(Fake(values=False))
        self.assertEqual(failed(r), [])
        self.assertEqual(r["status"], "skip")

    def test_a_two_byte_command_that_writes_fails(self):
        self.assertIn("a 2-byte command writes no latch (hw.observe atu_latch_writes)", failed(run(Fake("two-writes"))))

    def test_an_arm_after_the_write_fails(self):
        self.assertIn("an arm under the flag: rejected with NOT_CALIBRATED", failed(run(Fake("arms"))))

    def test_a_log_line_without_the_values_fails(self):
        self.assertTrue(any(n.startswith("the log names") for n in failed(run(Fake("no-values-logged")))))


if __name__ == "__main__":
    unittest.main()
