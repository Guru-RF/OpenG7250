"""T-B11-10, -11, -14, -15, -16 (B11.6a) and T-B11-02 against a fake radio that follows B11.6a: each passes on it and
fails on a radio without numbered mode or without the release in a discarded packet. No network.
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import struct
import time
import unittest
from unittest import mock

from testbench import core, t_m3_atu as A, t_m3_b11 as B
from testbench.p2 import PORT_HP, TX_ARM, TX_ARM_STATE, TX_MODE_CLASS, TX_STATE


def newer(a, b):
    return a != 0 and a != b and (a - b) % 2**32 < 2**31


class Radio:
    """`broken`: "unnumbered" (numbers ignored), "release" (a 0 in a discarded packet does not unkey)."""

    def __init__(self, broken=None):
        self.broken = broken
        self.stats = dict(hp_stale=0, hp_resync=0, hp_release=0)
        self.log = []
        self.reset()

    def reset(self):
        self.armed_at, self.ptt, self.keyed, self.reason = None, False, False, 0
        self.t1 = None  # the latest packet with PTT 1
        self.numbered, self.streak, self.last, self.acc, self.row = False, 0, None, 0, 0

    def classify(self, n):
        if self.broken == "unnumbered" or not self.numbered:
            if self.broken != "unnumbered":
                self.streak = self.streak + 1 if (self.last is not None and newer(n, self.last)) else int(n != 0)
                self.last = n
                if self.streak >= 3:
                    self.numbered, self.acc, self.row = True, n, 0
            return "accept"
        if newer(n, self.acc):
            self.acc, self.row = n, 0
            return "accept"
        self.row += 1
        back = (self.acc - n) % 2**32
        if self.row >= 5 or (n != 0 and 2**16 < back < 2**31):
            self.numbered, self.streak, self.last, self.row = False, int(n != 0), n, 0
            return "resync"
        return "discard"

    def hp(self, data, now):
        if len(data) < 1444:
            return
        n, ptt = struct.unpack_from(">I", data)[0], bool(data[4] & 2)
        v = self.classify(n)
        if v == "discard":
            self.stats["hp_stale"] += 1
            if not ptt and self.keyed and self.broken != "release":
                self.keyed, self.reason = False, 1
                self.stats["hp_release"] += 1
            return
        if v == "resync":
            self.stats["hp_resync"] += 1
            self.log.append((len(self.log), 0, "resync"))
        ref = self.t1 if self.t1 is not None else self.armed_at
        was = self.ptt
        self.ptt = ptt
        if ptt:
            self.t1 = now
        if ptt and not was and v != "resync" and self.armed_at is not None and now - ref >= 0.010:
            self.keyed, self.reason = True, 0
        elif not ptt and self.keyed:
            self.keyed, self.reason = False, 1

    def write(self, pairs):
        out = []
        for a, v in pairs:
            if a == TX_ARM:
                self.armed_at = CLOCK.perf_counter()
                out.append((TX_ARM_STATE, 1))
            elif a == TX_ARM_STATE:
                out.append((a, int(self.armed_at is not None)))
            elif a == TX_MODE_CLASS:
                out.append((a, v))
            elif a == TX_STATE:
                out.append((a, int(self.keyed) | (1 << 8 if self.keyed else 0) | self.reason << 16))
        return out


class VClock:
    """A virtual clock for the fake and the code under test: every read advances it 0.1 ms, a sleep by its time. The
    10 ms rule of B11.6a is judged on it, so host load cannot stretch the planned 2-5 ms gaps (the flake of 30 Nov:
    3 of 20 runs failed with 4 suites in parallel, when the real clock was used)."""

    def __init__(self):
        self.t = 1000.0

    def perf_counter(self):
        self.t += 0.0001
        return self.t

    monotonic = perf_counter
    time = perf_counter

    def sleep(self, s):
        self.t += max(0.0, s)


CLOCK = VClock()


class FakeHost:
    def __init__(self, radio):
        self.r, self.running, self.hp_kw = radio, False, {}

    def __enter__(self):
        return self

    def __exit__(self, *a):
        return False

    def send(self, port, data, kind="unicast"):
        if port == PORT_HP:
            self.r.hp(data, CLOCK.perf_counter())

    def recv(self, timeout=0.5, from_port=None):
        return []

    def keepalive(self, **kw):
        from testbench.p2 import high_priority
        self.send(PORT_HP, high_priority(run=True, **kw))

    def write(self, pairs, timeout=0.3, radio=False):
        if self.running:
            self.keepalive(**self.hp_kw)
        return self.r.write(pairs)

    def stop(self, *a, **k):
        self.r.reset()


class FakeMgmt(FakeHost):
    pass


def run(fn, broken=None, read_log=None):
    radio = Radio(broken)
    ctx = core.Ctx({"radio": {"ip": "192.0.2.1"}, "fixtures": []})
    with mock.patch.object(B, "time", CLOCK), mock.patch.object(A, "time", CLOCK), \
            mock.patch.object(B, "Host", lambda net: FakeHost(radio)), \
            mock.patch.object(B, "Mgmt", lambda net: FakeMgmt(radio)), \
            mock.patch.object(B, "stats", lambda c: dict(radio.stats)), \
            mock.patch("testbench.mgmt.read_log", read_log or (lambda c, first=0, complete=False: list(radio.log))), \
            mock.patch.object(A, "need_record", lambda c, h: {0x20: 1 << 4}), \
            mock.patch.object(A, "need_token", lambda c, h, p=None: 5), \
            mock.patch.dict(core.REGISTRY, {"T-X": fn}):
        return core.run_one("T-X", ctx)


class B11_6a(unittest.TestCase):
    TESTS = ("t_b11_10", "t_b11_11", "t_b11_14", "t_b11_15", "t_b11_16")

    def test_a_radio_that_follows_b11_6a(self):
        for name in self.TESTS:
            r = run(getattr(B, name))
            self.assertEqual([c["name"] for c in r["checks"] if not c["ok"]], [], name)
            self.assertNotEqual(r["status"], "error", (name, r.get("reason")))

    def test_without_numbered_mode_the_numbered_tests_fail(self):
        for name in ("t_b11_10", "t_b11_14", "t_b11_15", "t_b11_16"):
            self.assertEqual(run(getattr(B, name), "unnumbered")["status"], "fail", name)

    def test_without_the_release_t_b11_16_fails(self):
        self.assertEqual(run(B.t_b11_16, "release")["status"], "fail")

    def test_t_b11_15_reads_only_new_log_entries_inside_the_session(self):
        # a long log read between phases outlasted the 1 s watchdog late in full model runs (8 Dec)
        calls = []

        def read_log(c, first=0, complete=False):
            calls.append(first)
            return [(i, 0, "x") for i in range(3 + len(calls))]  # one entry more at each read
        r = run(B.t_b11_15, read_log=read_log)
        self.assertEqual([c["name"] for c in r["checks"] if not c["ok"]], [])
        self.assertEqual(calls[0], 0, "the whole log once, before the session")
        self.assertTrue(calls[1:] and all(f > 0 for f in calls[1:]), calls)

    def test_truncated_packets_do_not_key(self):
        self.assertEqual(run(B.t_b11_02)["status"], "pass")


if __name__ == "__main__":
    unittest.main()
