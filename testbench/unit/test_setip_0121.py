"""T-B3-36 (0121): Set IP's store writes at most once per 60 s, judged on a fake model's state.dump. A model that
writes every Set IP, or that starts with the address in use after a RESTART inside the 60 s, fails. No network.
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from contextlib import contextmanager
from unittest import mock

from testbench import core, t_setip
from testbench.core import Ctx

GAP = 60_000_000


class Model:
    def __init__(self, every_write=False, keep_on_restart=False):
        self.t, self.addr, self.stored, self.pending, self.writes = 0, "127.0.0.1", "127.0.0.1", None, []
        self.every_write, self.keep_on_restart, self.log = every_write, keep_on_restart, []

    def set_ip(self, ip, src):
        self.addr = ip
        self.log.append(f"Set IP {ip} from {src}:50000")
        self.pending = ip
        self.try_write()

    def try_write(self):
        if self.pending is None:
            return
        if self.pending == self.stored:
            self.pending = None
        elif self.every_write or not self.writes or self.t - self.writes[-1] >= GAP:
            self.stored, self.pending = self.pending, None
            self.writes.append(self.t)

    def advance(self, s):
        for _ in range(int(s)):
            self.t += 1_000_000
            self.try_write()

    def restart(self):
        if self.pending is not None and not self.keep_on_restart:
            self.addr = self.stored
        self.pending = None


def run(model):
    ctx = Ctx({"radio": {"ip": "127.0.0.1"}, "hosts": [{"ip": "127.0.0.1"}], "fixtures": ["state.dump", "time.advance"]})

    def fixture(op, /, **a):
        assert op == "state.dump", op
        return {"addr": model.addr, "stored_addr": model.stored, "setip_writes_us": list(model.writes)}
    ctx.fixture = fixture

    class H:
        def __init__(self, net, *a, **k):
            pass

        def __enter__(self):
            return self

        def __exit__(self, *a):
            return False

        due, drops, sent = 0, 0, []

        def send(self, port, data, kind="unicast"):
            model.t += 40_000
            model.set_ip(".".join(str(x) for x in data[11:15]), "127.0.0.1")
            H.sent = [x for x in H.sent if model.t - x < 1_000_000]  # B3.2: 10 replies per second per source
            if len(H.sent) >= 10:
                H.drops += 1
                return
            H.sent.append(model.t)
            H.due += 1

        def recv(self, timeout, port=None):
            n, H.due = H.due, 0
            return [(1024, b"\x00" * 60, 0.0)] * n

    @contextmanager
    def updating(ctx_, s, restart_at_end=True):
        yield None
        model.restart()
    with mock.patch.object(t_setip, "Host", H), mock.patch.object(t_setip, "mac_of", lambda c: b"\x02\x00\x00\x00rP"), \
            mock.patch.object(t_setip, "log_mark", lambda c, s: len(model.log)), \
            mock.patch.object(t_setip, "log_since", lambda c, s, n: model.log[n:]), \
            mock.patch.object(t_setip, "wait_reachable", lambda *a, **k: 0.0), \
            mock.patch.object(t_setip, "disc_drops", lambda c, s: H.drops), \
            mock.patch("testbench.t_mgmt.secret_of", lambda c: b"s" * 32), \
            mock.patch("testbench.t_update.advance", lambda c, s: model.advance(s)), \
            mock.patch("testbench.t_update.updating", updating), \
            mock.patch.dict(core.REGISTRY, {"T-X": t_setip.t_b3_36}):
        return core.run_one("T-X", ctx)


class B3_36(unittest.TestCase):
    def test_a_model_of_0121_passes(self):
        r = run(Model())
        self.assertEqual(r["status"], "pass", r)

    def test_a_write_per_set_ip_fails(self):
        self.assertEqual(run(Model(every_write=True))["status"], "fail")

    def test_the_address_in_use_after_a_restart_inside_the_60_s_fails(self):
        r = run(Model(keep_on_restart=True))
        self.assertEqual(r["status"], "fail")
        self.assertIn("RESTART inside the 60 s", r["reason"])


if __name__ == "__main__":
    unittest.main()
