"""T-B10-54 (0141, spec 55f4b1e6): the schedule's spacings and the judgement of the four claims. No network.
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest

from testbench import core, t_duc_burst as T
from testbench.p2 import PORT_DUCIQ


class Schedule(unittest.TestCase):
    def test_the_pair_and_the_40(self):
        offs, m = T.schedule()
        i = offs.index(m["pair"])
        self.assertEqual(offs[i + 1] - offs[i], T.WIRE_US, "two back to back at wire speed")
        self.assertGreaterEqual(offs[i + 2] - offs[i + 1], 2_500 - T.WIRE_US, "no third within 2.5 ms of the pair")
        j = offs.index(m["burst"])
        self.assertEqual({offs[k + 1] - offs[k] for k in range(j, j + 39)}, {1_000}, "40 packets 1 ms apart")
        self.assertEqual(offs[j + 39], m["burst_end"])
        self.assertEqual(offs, sorted(offs))
        self.assertGreater(m["end"] - m["burst_end"], 100_000, "a tail at 1250 us, PTT released inside it")


def ctx():
    return core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": []})


def status(bit2=False):
    d = bytearray(60)
    d[30] = 0x04 if bit2 else 0
    return bytes(d)


class Judge(unittest.TestCase):
    PLACED = list(range(100))
    NET = [{"dir": "to_radio", "radio_port": PORT_DUCIQ, "t_us": t} for t in range(100)]
    RF = [{"kind": "key", "value": 1, "t_us": 5}, {"kind": "key", "value": 0, "t_us": 500}]

    def go(self, net=None, st=None, rf=RF, gaps=(3, 3)):
        c = ctx()
        T.judge(c, self.NET if net is None else net, self.PLACED, (10, 200),
                st if st is not None else [(50, status()), (150, status()), (300, status(True))], rf, gaps)
        return [x["name"][:30] for x in c.checks if not x["ok"]], c

    def test_all_well(self):
        self.assertEqual(self.go()[0], [])

    def test_a_drop_fails(self):
        net = self.NET[:-1] + [{"dir": "dropped", "radio_port": PORT_DUCIQ, "t_us": 99}]
        self.assertTrue(any(b.startswith("none of the") for b in self.go(net=net)[0]))

    def test_gap_rise_fails(self):
        self.assertTrue(any(b.startswith("gap_1029") for b in self.go(gaps=(3, 4))[0]))

    def test_underflow_in_the_window_fails(self):
        self.assertTrue(any("byte 30" in b for b in self.go(st=[(50, status()), (120, status(True))])[0]))

    def test_unkeyed_inside_fails(self):
        rf = [{"kind": "key", "value": 1, "t_us": 5}, {"kind": "key", "value": 0, "t_us": 100}]
        self.assertTrue(any(b.startswith("keyed through") for b in self.go(rf=rf)[0]))

    def test_no_rf_log_is_a_part(self):
        bad, c = self.go(rf=None)
        self.assertEqual(bad, [])
        self.assertTrue(c.parts)


if __name__ == "__main__":
    unittest.main()
