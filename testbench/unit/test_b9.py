"""T-B9-01, -02, -04, -06: the zero bytes of Table B9-1 against status_fill, net.log send times by sequence number,
registration. No network. GPL-3.0-or-later, (c) 2026 ON8ST."""
import unittest

from testbench import t_b9


def status(seq=0, **bytes_):
    b = bytearray(60)
    b[:4] = seq.to_bytes(4, "big")
    for k, v in bytes_.items():
        b[int(k[1:])] = v
    return bytes(b)


class ZeroBytes(unittest.TestCase):
    def test_a_clean_packet(self):
        # filled fields (forward power 14-15, reverse 22-23, supply 49-50, FIFO bits 30 [0], [2], depths 31-36)
        self.assertEqual(t_b9.zero_faults(status(b14=3, b15=4, b22=1, b30=0x05, b31=2, b49=7), 0x7E0), [])

    def test_reserved_and_unfilled_fields(self):
        self.assertTrue(t_b9.zero_faults(status(b9=1), 0))
        self.assertTrue(t_b9.zero_faults(status(b59=1), 0))
        self.assertTrue(t_b9.zero_faults(status(b4=0x08), 0))  # 4 [3]
        self.assertTrue(t_b9.zero_faults(status(b30=0x02), 0))  # 30 [1]: no microphone
        self.assertTrue(t_b9.zero_faults(status(b4=0x01), 0))  # PTT input not filled (status_fill bit 0 = 0)
        self.assertEqual(t_b9.zero_faults(status(b4=0x01), 0x01), [])  # filled
        self.assertTrue(t_b9.zero_faults(status(b6=1), 0))  # exciter power not filled
        self.assertEqual(t_b9.zero_faults(status(b6=1), 0x10), [])

    def test_adc_peak_bound(self):
        self.assertEqual(t_b9.zero_faults(status(b39=0x7F, b40=0xFF), 0), [])
        self.assertTrue(t_b9.zero_faults(status(b39=0x80, b40=0x00), 0))


class Gaps(unittest.TestCase):
    def test_51_ms_exactly_is_within_51(self):
        # count of fw 9b9011f: 'largest gap 51.00 ms' failed at most 51 ms; in whole us it is 51000
        ts = [12.950, 13.001, 13.051]
        self.assertEqual(t_b9.gaps_us(ts), [51_000, 50_000])
        self.assertTrue(max(t_b9.gaps_us(ts)) <= 50_000 + 1_000)


    def test_one_stamp_tick_over_51_ms(self):
        # count of 3f4508ed (fw 7852fbc4): 'largest gap 51.001 ms' from whole-us net.log stamps
        ts = [12.950000, 13.001001]
        self.assertEqual(t_b9.gaps_us(ts), [51_001])
        self.assertTrue(max(t_b9.gaps_us(ts)) <= t_b9.unkeyed_limit_us(True, False))
        self.assertEqual(t_b9.unkeyed_limit_us(True, False), 51_002)

    def test_two_stamp_ticks_over_51_ms(self):
        # count of fw 866f0f1d: 'largest gap 51.002 ms', one tick at each end of the gap
        ts = [20.000000, 20.051002]
        self.assertEqual(t_b9.gaps_us(ts), [51_002])
        self.assertTrue(max(t_b9.gaps_us(ts)) <= t_b9.unkeyed_limit_us(True, False))
        self.assertFalse(51_003 <= t_b9.unkeyed_limit_us(True, False))

    def test_host_clock_bound(self):
        self.assertEqual(t_b9.unkeyed_limit_us(False, True), 60_000)
        self.assertEqual(t_b9.unkeyed_limit_us(True, True), 60_000)


class SentUs(unittest.TestCase):
    def test_by_sequence_number_port_and_peer(self):
        e = lambda port, peer, seq, t: {"dir": "from_radio", "radio_port": port, "peer": f"10.0.0.2:{peer}",
                                       "t_us": t, "head": seq.to_bytes(4, "big").hex() + "00" * 12}
        ent = [e(1025, 5000, 1, 100), e(1025, 5000, 2, 150), e(7250, 5000, 2, 160), e(1025, 6000, 3, 170)]
        self.assertEqual(t_b9.sent_us(ent, 1025, 5000, [status(1), status(2), status(3)]), [100, 150, None])


class Registered(unittest.TestCase):
    def test_ids(self):
        from testbench.core import REGISTRY
        for tid in ("T-B9-01", "T-B9-02", "T-B9-04", "T-B9-06"):
            self.assertIn(tid, REGISTRY)
        self.assertTrue(REGISTRY["T-B9-01"].whole and REGISTRY["T-B9-04"].whole)


if __name__ == "__main__":
    unittest.main()
