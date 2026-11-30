"""The simulated calibration set (t_mgmt.simulated_set): P-RX-2 in the encoding of Table P-1 (0060), every
parameter of the freeze rule present. No network. GPL-3.0-or-later, (c) 2026 ON8ST."""
import struct
import unittest

from testbench.mgmt import FREEZE_SET
from testbench.t_mgmt import simulated_prx2, simulated_set


def entries(p: bytes) -> dict:
    sl = p[4]
    i, out = 5 + sl, {}
    while i < len(p):
        il = p[i]
        k = p[i + 1:i + 1 + il].decode()
        i += 1 + il
        vl = struct.unpack_from(">H", p, i)[0]
        out[k] = p[i + 2:i + 2 + vl]
        i += 2 + vl
    return out


class SimulatedSet(unittest.TestCase):
    def test_p_rx_2_decodes_per_table_p_1(self):
        v = simulated_prx2()
        self.assertEqual((len(v) - 10) % 12, 0)  # flags, offset, 2 x u32, then 12 bytes per rate
        self.assertIn(v[1], (1, 5))  # tuning-word offset
        self.assertEqual([v[10 + 12 * i] for i in range((len(v) - 10) // 12)], [0, 1, 2])

    def test_the_set_holds_every_freeze_parameter_and_that_p_rx_2(self):
        e = entries(simulated_set())
        self.assertEqual(sorted(e), sorted(FREEZE_SET))
        self.assertEqual(e["P-RX-2"], simulated_prx2())


if __name__ == "__main__":
    unittest.main()
