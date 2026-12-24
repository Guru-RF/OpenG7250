"""T-B10-40 paced in radio time (fw-m3, 14 Dec, ek32 on 5a33f2a7-emu-keys: the 10 s TX time limit counts radio time,
and the row's 10.6 s of host time were 6.74 s of the emulator's). A fake radio clock that runs slower than the
packets: the row holds PTT until 10.6 s of it have passed. No network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from unittest import mock

from testbench import core, t_b10_more as B


class Clock:
    t = 0.0

    def __init__(self, ctx):
        pass

    def now(self):
        Clock.t += 0.12  # each read: 120 ms of radio time (four packets of 50 ms host)
        return Clock.t


class H:
    def __init__(self, *a, **k):
        self.sent = 0

    def __enter__(self):
        return self

    def __exit__(self, *a):
        return False

    def mute(self):
        pass

    def write(self, pairs, *a, **k):
        return pairs

    def keepalive(self, **k):
        self.sent += 1

    def recv(self, s):
        return []

    def stop(self):
        pass


class O:
    hp = {}

    def set(self, **k):
        pass

    def idle(self, s):
        pass


class RadioTime(unittest.TestCase):
    def test_held_for_10_6_s_of_radio_time(self):
        Clock.t = 0.0
        h = H()
        ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": ["rf.log"]})
        ctx.fixture = lambda *a, **k: {}
        reads = []
        with mock.patch.object(B, "Host", lambda net: h), mock.patch.object(B, "RadioClock", Clock), \
                mock.patch.object(B, "cw_ptt_owner", lambda c, hh, rf_delay_ms=0: O()), \
                mock.patch("testbench.t_atu.tx_state", lambda hh: reads.append(Clock.t) or 1), \
                mock.patch.object(B, "rf_events", lambda c, k: []), \
                mock.patch.object(B, "value", lambda ans, a: 10_000):
            B.t_b10_40.__wrapped__(ctx) if hasattr(B.t_b10_40, "__wrapped__") else B.t_b10_40(ctx)
        self.assertGreaterEqual(Clock.t, B.TX_TIME_RUN_S)
        self.assertGreaterEqual(h.sent, int(B.TX_TIME_RUN_S / 0.12) * 4 - 4, "a packet every 50 ms throughout")
        self.assertTrue(reads and 1.0 < reads[0] < 1.5, f"the 1 s read at {reads[:1]} s of radio time")


class B10_39RadioWaits(unittest.TestCase):
    """fw-m3, 14 Dec (ek32): T-B10-39's windows (the settle, the bits held, the new rise) are radio time."""

    def test_no_host_time_idle_left(self):
        import inspect
        src = inspect.getsource(B.t_b10_39)
        self.assertNotIn("o.idle(", src)
        self.assertGreaterEqual(src.count("wait_radio(o, "), 9)


if __name__ == "__main__":
    unittest.main()
