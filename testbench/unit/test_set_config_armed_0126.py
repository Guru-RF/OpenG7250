"""T-A1-110 and T-A1-02's 0126 check: a SET_CONFIG while armed and keyed with no item that drops the arm gets 50 and
changes nothing; with a C-3 item the arm drops with MAINTENANCE and both items are written. Judged on a fake radio
that keeps 0126, and on broken ones: one that drops with MAINTENANCE for C-2 alone (fw's behaviour before 0126), one
that answers 50 but writes the store. No network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from contextlib import contextmanager
from unittest import mock

from testbench import core, t_radio_bodies as rb
from testbench.core import Ctx
from testbench.p2 import TX_ARM_STATE, TX_STATE


class Fake:
    def __init__(self, broken=None, flash=True):
        self.broken, self.flash = broken, flash
        self.armed = self.keyed = False  # armed and keyed by keyed_owner
        self.conf = {5: b"\x01", 7: (300_000).to_bytes(4, "big"), 8: {}}
        self.pushes, self.flog = [], []

    def tags(self, p):
        i, out = 0, {}
        while i + 2 <= len(p):
            out[p[i]] = p[i + 2:i + 2 + p[i + 1]]
            i += 2 + p[i + 1]
        return out

    def set_config(self, p):
        t = self.tags(p)
        drops = 7 in t or self.broken == "maintenance"
        if (self.armed or self.keyed) and not drops:
            if self.broken == "writes":
                self.flog.append({"op": "program"})
            return 50
        if self.armed:
            self.keyed = self.armed = False
            self.pushes += [(TX_STATE, 0), (TX_ARM_STATE, 11 << 16)]
        self.flog.append({"op": "program"})
        self.conf.update({k: v for k, v in t.items() if k in (5, 7)})
        return 0

    def key(self):
        self.armed = self.keyed = True

    def words(self):
        return (int(self.keyed), int(self.armed))


def run(fake, test="T-A1-110"):
    ep = {"radio": {"ip": "127.0.0.1"}, "fixtures": ["flash.log"] if fake.flash else []}
    ctx = Ctx(ep)
    ctx.fixture = lambda op, **a: {"entries": [], "count": 0}  # the runner's own flash.log calls around a test

    class U:
        @property
        def c(self):
            return self

        def req(self, cmd, payload=b""):
            if cmd == "SET_CONFIG":
                return {"status": fake.set_config(payload)}
            return {"status": 0, "payload": b""}

    @contextmanager
    def updating(ctx_, s, restart_at_end=True):
        yield U()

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

    owner = mock.Mock()
    owner.hp = {}

    def pushes(h):
        p, fake.pushes = fake.pushes, []
        return p

    def flog(ctx_, first=0):
        return list(fake.flog)
    with mock.patch.object(rb, "Host", H), mock.patch.object(rb, "keyed_owner", lambda c, h: fake.key() or owner), \
            mock.patch("testbench.t_b10_more.unarmed_owner", lambda c, h: owner), \
            mock.patch.object(rb, "words", lambda h: fake.words()), mock.patch.object(rb, "queued_pushes", pushes), \
            mock.patch("testbench.t_mgmt.secret_of", lambda c: b"s" * 32), \
            mock.patch("testbench.t_update.updating", updating), \
            mock.patch("testbench.t_store.get_config", lambda c: dict(fake.conf)), \
            mock.patch("testbench.t_flash.flog_start", lambda c: fake.flog.clear()), \
            mock.patch("testbench.t_flash.flog", flog), \
            mock.patch.dict(core.REGISTRY, {"T-X": core.REGISTRY[test]}):
        return core.run_one("T-X", ctx)


def failed(r):
    return [c["name"] for c in r["checks"] if not c["ok"]]


class A1_110(unittest.TestCase):
    def test_a_radio_of_0126(self):
        r = run(Fake())
        self.assertEqual(failed(r), [])
        self.assertEqual(r["status"], "skip", r)  # the C-7 half: level 2, after G6
        names = " ".join(c["name"] for c in r["checks"])
        for part in ("answered 50", "flash.log", "unchanged", "old values", "answered 0", "drop reason", "both written"):
            self.assertIn(part, names)

    def test_maintenance_for_c2_alone_fails(self):
        r = run(Fake(broken="maintenance"))
        self.assertEqual(r["status"], "fail")
        self.assertTrue(any("answered 50" in n for n in failed(r)), failed(r))

    def test_50_with_a_store_write_fails(self):
        r = run(Fake(broken="writes"))
        self.assertEqual(r["status"], "fail")
        self.assertTrue(any("flash.log" in n for n in failed(r)), failed(r))

    def test_without_flash_log_a_part(self):
        r = run(Fake(flash=False))
        self.assertEqual(failed(r), [])
        self.assertTrue(any("flash.log" in p for p in r.get("parts", []) + r.get("notes", [])) or r["status"] == "skip")



class A1_02(unittest.TestCase):
    """T-A1-02's line for 0126: a SET_CONFIG with only C-2 among the other requests while armed and keyed."""

    def test_a_radio_of_0126(self):
        r = run(Fake(flash=False), "T-A1-02")
        self.assertEqual(failed(r), [])
        self.assertTrue(any("only C-2 answered 50" in c["name"] for c in r["checks"]))

    def test_maintenance_for_c2_alone_fails(self):
        r = run(Fake(broken="maintenance", flash=False), "T-A1-02")
        self.assertIn("armed and keyed: a SET_CONFIG with only C-2 answered 50 (0126)", failed(r))


if __name__ == "__main__":
    unittest.main()
