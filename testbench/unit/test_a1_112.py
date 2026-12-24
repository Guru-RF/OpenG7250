"""T-A1-112 (spec e9c8deb2, 0146): P-RX-2's byte 0 bit 2. The entries the bench writes, the frames' byte 0 from the
model's log lines and from hw.trace (trace.frames_01), on synthetic data. No network. MIT, Copyright (c) 2026
Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from unittest import mock

from testbench import core, t_proposed as P
from testbench import trace as T


def strobe(t, byte, cmd):
    """A byte on D0-D7, then STB rising and falling, CMD high for a command byte."""
    ev = [dict(t_us=t, kind="gpio", pin=T.FPGA_CMD, level=1 if cmd else 0)]
    ev += [dict(t_us=t, kind="gpio", pin=d, level=byte >> i & 1) for i, d in enumerate(T.FPGA_D)]
    ev += [dict(t_us=t + 1, kind="gpio", pin=T.FPGA_STB, level=1), dict(t_us=t + 2, kind="gpio", pin=T.FPGA_STB, level=0)]
    return ev


class Entries(unittest.TestCase):
    def test_one_rate_entry_changed(self):
        base = P.encoded_entries()["P-RX-2"]
        v = P.prx2_entries(0b101)["P-RX-2"]
        self.assertEqual(len(v), len(base))
        self.assertEqual(v[10 + 12 + 1], 0b101)
        self.assertEqual(v[10 + 12], 1, "rate index 1's entry")
        self.assertEqual([i for i in range(len(v)) if v[i] != base[i]], [23])


class RateCases(unittest.TestCase):
    """Spec d62e87bf: each offered rate exactly one entry, matched by byte 18 bits 7:6."""

    def rates(self, v):
        return [v[10 + 12 * i + 11] >> 6 for i in range((len(v) - 10) // 12)]

    def test_duplicate_and_missing_for_the_lowest_offered_rate(self):
        c = P.prx2_rate_cases(0x07)  # 48, 96, 192 offered: o is rate index 1 (192)
        self.assertEqual(self.rates(c["a duplicate rate"]), [1, 1, 2, 3])
        self.assertEqual(self.rates(c["a missing rate"]), [0, 2, 3])
        c = P.prx2_rate_cases(0x08)  # 384 only: o is 0
        self.assertEqual(self.rates(c["a duplicate rate"]), [0, 0, 2, 3])
        self.assertEqual(self.rates(c["a missing rate"]), [1, 2, 3])

    def test_other_bytes_kept(self):
        from testbench.t_mgmt import simulated_prx2
        v, d = simulated_prx2(), P.prx2_rate_cases(0x07)["a duplicate rate"]
        self.assertEqual([i for i in range(len(v)) if v[i] != d[i]], [10 + 11])


class Frames(unittest.TestCase):
    def test_trace_byte0_after_command_0x01(self):
        ev = [dict(t_us=0, kind="gpio", pin=T.FPGA_STB, level=0)]
        ev += strobe(10, 0x01, True) + strobe(20, 0x05, False) + strobe(30, 0x77, False)
        ev += strobe(40, 0x03, True) + strobe(50, 0x04, False)  # another command: not a frame
        ev += strobe(60, 0x01, True) + strobe(70, 0x01, False)
        self.assertEqual(T.frames_01(ev), [(11, 0x05), (61, 0x01)])

    def test_model_log_lines_after_the_mark(self):
        """The lines after the mark taken before the session, not those since the start entry: in a long run the
        start entry has left the model's log ring (the full run of ec0b531c read no frame)."""
        c = core.Ctx({"kind": "refmodel", "radio": {"ip": "x"}})
        log = [(7, 0, "fpga: 0x01 frame written: rate index 1 byte 0 0x00"),  # before the mark
               (8, 0, "fpga: 0x01 frame written: rate index 1 byte 0 0x01"), (9, 0, "other"),
               (10, 0, "fpga: 0x01 frame with byte 0 bit 2 set not written (rate index 2, byte 0 0x05; 0146)"),
               (11, 0, "fpga: 0x01 frame written: rate index 2 byte 0 0xfb")]
        with mock.patch("testbench.t_log.entries", lambda c_: log):
            self.assertEqual(P.log_mark(c), 11)
            self.assertEqual(P.frames_byte0(c, 7), [0x01, 0xFB])
            self.assertEqual(P.frames_byte0(c), [0x00, 0x01, 0xFB])

    def test_emulator_without_trace_is_none(self):
        c = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}})
        c.trace_file = None
        self.assertIsNone(P.frames_byte0(c))


class Needs(unittest.TestCase):
    def test_without_cal_plant_a_skip(self):
        c = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": ["power.cycle", "hw.trace"]})
        with self.assertRaises(core.Skip):
            P.t_a1_112.__wrapped__(c) if hasattr(P.t_a1_112, "__wrapped__") else P.t_a1_112(c)


if __name__ == "__main__":
    unittest.main()
