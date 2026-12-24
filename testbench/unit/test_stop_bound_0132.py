"""0132 (accepted 9 Dec, spec a40d53c): B5.4 "Bound on the stop": no packet of an outgoing stream (DDC0, wideband,
microphone, High Priority status, register pushes to the owner) later than 100 ms after the stop is received, also
from the watchdog's standby; discovery and management are no streams; the unkey and the arm drop follow A3.9a.
T-B6-14 and T-B5-08. No network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import struct
import unittest
from unittest import mock

from testbench import core, p2, t_b6_ddc as D

REG = lambda *pairs: b"\x00" * 4 + b"".join(struct.pack(">HI", a, v) for a, v in pairs)


class LateStreams(unittest.TestCase):
    def test_streams_and_not(self):
        got = [(p2.PORT_DDC0, b"x" * 8, 0), (p2.PORT_DDC, b"s", 0), (1027, b"w", 0), (1026, b"m", 0),
               (p2.PORT_DISC, b"d", 0), (p2.PORT_MGMT, b"g", 0)]
        self.assertEqual([p for p, _ in p2.late_streams(got)], [p2.PORT_DDC0, p2.PORT_DDC, 1027, 1026])

    def test_register_pushes_count_except_the_unkey_and_arm_drop(self):
        ex = (p2.TX_ARM_STATE, p2.TX_STATE)
        got = [(p2.PORT_REG, REG((p2.TX_ARM_STATE, 0x60000)), 0), (p2.PORT_REG, REG((p2.TX_STATE, 0)), 0),
               (p2.PORT_REG, REG((0x0100, 1)), 0), (p2.PORT_REG, REG((p2.TX_STATE, 0), (0x0100, 1)), 0)]
        self.assertEqual(len(p2.late_streams(got, exempt=ex)), 2)

    def test_the_bound(self):
        self.assertEqual(p2.STOP_BOUND_S, 0.1)


class FakeHost:
    """recv returns what the radio sends in the window: stream packets up to `stops_after` s past each stop."""

    def __init__(self, stops_after, standby_after=None):
        self.stops_after, self.standby_after, self.t, self.run, self.stop_t = stops_after, standby_after, 0.0, False, None
        self.last_cc, self.hp_kw, self.running = 0.0, {}, False

    def __enter__(self):
        return self

    def __exit__(self, *a):
        return False

    def start(self):
        self.run, self.stop_t, self.last_cc = True, None, self.t

    def send(self, port, data):
        if port == p2.PORT_HP:
            self.run, self.stop_t = False, self.t

    def keepalive(self, **kw):
        self.last_cc = self.t

    def streaming_until(self):
        if self.stop_t is not None:
            return self.stop_t + self.stops_after
        sb = self.last_cc + (self.standby_after if self.standby_after is not None else 1.05)
        return sb + self.stops_after

    def recv(self, s, port=None):
        out, t1 = [], self.t + s
        step = 0.01
        while self.t < t1 - 1e-9:
            self.t += step
            if self.t <= self.streaming_until():
                out.append((p2.PORT_DDC0, struct.pack(">I", int(self.t * 100)) + b"\x00" * 4, self.t))
                out.append((p2.PORT_DDC, b"\x00" * 60, self.t))
        return out

    def recv_alive(self, s, port=None):
        out, t1 = [], self.t + s
        while self.t < t1 - 1e-9:
            self.keepalive()
            out += self.recv(0.1)
        return out

    def discover(self):
        return True


def run(host):
    ctx = core.Ctx({"kind": "refmodel", "radio": {"ip": "x"}})

    class M:
        def __init__(self, *a):
            pass

        def __enter__(self):
            return self

        def __exit__(self, *a):
            return False
    from testbench import mgmt
    with mock.patch.object(D, "Host", lambda net: host), mock.patch.object(D, "need_ddc0", lambda ctx, h: None), \
            mock.patch.object(mgmt, "Mgmt", M), mock.patch.object(mgmt, "req_retransmit", lambda c, cmd: {"status": 0}):
        D.t_b6_14(ctx)
    return ctx


class T_B6_14(unittest.TestCase):
    def test_stopped_within_100_ms_passes(self):
        ctx = run(FakeHost(stops_after=0.08))
        self.assertEqual([c["ok"] for c in ctx.checks if not c["ok"]], [])
        self.assertTrue(any("watchdog" in c["name"] for c in ctx.checks))

    def test_a_packet_at_150_ms_fails(self):
        ctx = run(FakeHost(stops_after=0.15))
        bad = [c["name"] for c in ctx.checks if not c["ok"]]
        self.assertTrue(any("run cleared: no stream packet later than 100 ms" in n for n in bad))

    def test_late_after_the_standby_fails(self):
        ctx = run(FakeHost(stops_after=0.05, standby_after=1.05))
        self.assertEqual([c["ok"] for c in ctx.checks if not c["ok"]], [])
        ctx = run(FakeHost(stops_after=0.05, standby_after=1.5))  # the standby itself late: streams after 1.2 s
        self.assertTrue(any("watchdog" in c["name"] for c in ctx.checks if not c["ok"]))


if __name__ == "__main__":
    unittest.main()
