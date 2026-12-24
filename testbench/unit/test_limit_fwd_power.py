"""0118 (accepted 5 Dec): LIMIT_FWD_POWER against the loosest band's persistent limit, the answer for DUC0's band.
The bench's reading of GET_CONFIG tag 8 (0.1 W per band) and T-A3-03's looser value. Fakes, no network.
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from unittest import mock

from testbench import t_a3_emu
from testbench.core import Ctx


class Bands(unittest.TestCase):
    def test_band_of(self):
        self.assertEqual(t_a3_emu.band_of(14.2e6), 4)
        self.assertEqual(t_a3_emu.band_of(7.1e6), 2)
        self.assertIsNone(t_a3_emu.band_of(15.0e6))

    def per(self, bands, hz=14.2e6):
        class M:
            def __init__(self, net):
                pass

            def __enter__(self):
                return self

            def __exit__(self, *a):
                return False
        ctx = Ctx({"radio": {"ip": "192.0.2.1"}})
        with mock.patch("testbench.mgmt.Mgmt", M), mock.patch("testbench.t_store.get_config", lambda c: {8: bands}):
            return t_a3_emu.fwd_persistent(ctx, hz)

    def test_the_loosest_band_and_duc0_s_band_in_mw(self):
        bands = {i: 1000 for i in range(9)} | {9: 0}
        bands[4] = 500  # 14 MHz at 50 W
        self.assertEqual(self.per(bands), (100_000, 50_000))
        self.assertEqual(self.per(bands, 7.1e6), (100_000, 100_000))
        self.assertEqual(self.per(bands, 15.0e6), (100_000, None), "outside every TX range")
        self.assertIsNone(self.per({}))


if __name__ == "__main__":
    unittest.main()
