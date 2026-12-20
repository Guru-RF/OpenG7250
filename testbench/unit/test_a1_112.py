"""T-A1-112 (spec e9c8deb2, 0146): P-RX-2's byte 0 bit 2. The entries the bench writes, the frames' byte 0 from the
model's log lines and from hw.trace (trace.frames_01), on synthetic data. No network. GPL-3.0-or-later, (c) 2026
ON8ST."""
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


class Frames(unittest.TestCase):
    def test_trace_byte0_after_command_0x01(self):
        ev = [dict(t_us=0, kind="gpio", pin=T.FPGA_STB, level=0)]
        ev += strobe(10, 0x01, True) + strobe(20, 0x05, False) + strobe(30, 0x77, False)
        ev += strobe(40, 0x03, True) + strobe(50, 0x04, False)  # another command: not a frame
        ev += strobe(60, 0x01, True) + strobe(70, 0x01, False)
        self.assertEqual(T.frames_01(ev), [(11, 0x05), (61, 0x01)])

    def test_model_log_lines(self):
        c = core.Ctx({"kind": "refmodel", "radio": {"ip": "x"}})
        lines = ["fpga: 0x01 frame written: rate index 1 byte 0 0x01", "other",
                 "fpga: 0x01 frame with byte 0 bit 2 set not written (rate index 2, byte 0 0x05; 0146)",
                 "fpga: 0x01 frame written: rate index 2 byte 0 0xfb"]
        with mock.patch("testbench.t_stale.run_texts", lambda c_: lines):
            self.assertEqual(P.frames_byte0(c), [0x01, 0xFB])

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
