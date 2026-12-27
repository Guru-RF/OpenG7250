"""Gate (h5): between RF off and RF gone no change of chain A's T/R bit 7 and no PA10 rise, judged on write-logged
events (chain A bytes always; PA10 only while rf.log runs). The finding: T-A3-81's last trial at f3857a77, chain A
0x90 to 0x10 10.6 ms after drive 0, 24 ms before the reset. No network. MIT, Copyright (c) 2026 Joeri Van Dooren
(Guru-RF) and ON8ST."""
import unittest

from testbench import core, item4 as I, trace as T


class S:
    def __init__(self):
        self.ev, self.q = [], 0

    def add(self, t, **e):
        self.q += 1
        self.ev.append(dict(seq=self.q, t_us=t, **e))
        return self

    def drive(self, t, v):
        return self.add(t, kind="pa_dac", channel=1, value=v)

    def frame(self, t, b, latch="PA11"):
        self.add(t, kind="spi_byte", bus="SPI1", data=f"{b:02x}")
        return self.add(t, kind="gpio", pin=latch, level=0).add(t, kind="gpio", pin=latch, level=1)

    def pin(self, t, p, v):
        return self.add(t, kind="gpio", pin=p, level=v)


def keyed(s=None):
    s = s or S()
    return s.frame(0, 0x90).pin(0, "PA10", 0).drive(1000, 2000)


class Holds(unittest.TestCase):
    def test_a_clean_unkey(self):
        s = keyed().drive(50_000, 0).pin(80_300, "PB14", 0).frame(80_330, 0x10).pin(80_310, "PA10", 1)
        self.assertEqual(T.rf_gone_holds(s.ev), ([], 1, 0))

    def test_the_finding(self):  # chain A 0x90 to 0x10 10.6 ms after drive 0, 24 ms before the reset
        s = keyed().drive(50_000, 0).frame(60_600, 0x10).pin(84_600, "PB14", 0)
        bad, n, _ = T.rf_gone_holds(s.ev)
        self.assertEqual(n, 1)
        self.assertTrue(bad and "bit 7 1 to 0" in bad[0] and "10.6 ms after RF off" in bad[0], bad)

    def test_pa10_rise_only_where_hooked(self):
        s = keyed().drive(50_000, 0).pin(60_000, "PA10", 1).pin(80_000, "PB14", 0)
        self.assertEqual(len(T.rf_gone_holds(s.ev)[0]), 1)
        self.assertEqual(T.rf_gone_holds(s.ev, hooked=lambda t: False), ([], 1, 1))

    def test_no_reset_logged_t_rf_off(self):
        s = keyed().drive(50_000, 0).frame(85_000, 0x10)  # 35 ms after RF off: past t_rf_off 30 ms
        self.assertEqual(T.rf_gone_holds(s.ev, t_rf_off_us=30_000)[0], [])
        s = keyed().drive(50_000, 0).frame(70_000, 0x10)
        self.assertEqual(len(T.rf_gone_holds(s.ev, t_rf_off_us=30_000)[0]), 1)

    def test_chain_b_and_unkeys_without_rf(self):
        s = keyed().drive(50_000, 0).frame(60_000, 0x10, latch="PH12").pin(80_000, "PB14", 0)
        self.assertEqual(T.rf_gone_holds(s.ev)[0], [], "a chain B byte")
        s = S().frame(0, 0x90).drive(1000, 0).frame(5000, 0x10)
        self.assertEqual(T.rf_gone_holds(s.ev), ([], 0, 0), "no RF on, no RF off to judge")

    def lines_tx(self, s, t):
        for p in ("PF6", "PC7", "PH11"):
            s.pin(t, p, 1)
        return s

    def test_gate_399_a_sampled_pb14_50_us_late_does_not_fail(self):  # n3: exact reset ...483, PB14 sampled ...500
        s = self.lines_tx(keyed(), 500).drive(50_000, 0).add(80_483, kind="pa_dac_reset")
        s.frame(80_495, 0x10).pin(80_500, "PB14", 0)  # chain A after the exact reset, before the sampled PB14
        self.assertEqual(T.rf_gone_holds(s.ev)[0], [], "the exact DAC reset ends the window")
        s = self.lines_tx(keyed(), 500).drive(50_000, 0).frame(80_495, 0x10).pin(80_500, "PB14", 0)
        self.assertEqual(T.rf_gone_holds(s.ev)[0], [], "without the reset event: the sampled PB14 less 50 us")
        s = self.lines_tx(keyed(), 500).drive(50_000, 0)
        for p in ("PF6", "PC7", "PH11"):
            s.pin(80_483, p, 0)  # SEND's release, store-exact while hooked
        s.frame(80_495, 0x10).pin(80_560, "PB14", 0)
        self.assertEqual(T.rf_gone_holds(s.ev, hooked=lambda t: True)[0], [], "SEND's release ends it first")

    def test_gate_400_an_early_send_release_does_not_close_the_window(self):
        s = self.lines_tx(keyed(), 500).drive(50_000, 0)
        for p in ("PF6", "PC7", "PH11"):
            s.pin(55_000, p, 0)  # a fault releasing SEND 5 ms after RF off, before t_rf_off
        s.frame(60_600, 0x10).add(84_600, kind="pa_dac_reset")
        self.assertEqual(len(T.rf_gone_holds(s.ev, hooked=lambda t: True)[0]), 1, "the chain A change still judged")
        s = self.lines_tx(keyed(), 500).drive(50_000, 0)
        for p in ("PF6", "PC7", "PH11"):
            s.pin(55_000, p, 0)
        s.frame(60_600, 0x10)  # no reset event, no PB14: t_rf_off (30 ms) ends it, not the early release
        self.assertEqual(len(T.rf_gone_holds(s.ev, hooked=lambda t: True)[0]), 1)

    def test_gate_401_a_threshold_build_takes_an_early_release(self):
        s = self.lines_tx(keyed(), 500).drive(50_000, 0)
        for p in ("PF6", "PC7", "PH11"):
            s.pin(62_000, p, 0)  # RF gone by reading 12 ms after RF off, SEND released, then chain A back
        s.frame(62_030, 0x10)
        hk = lambda t: True  # noqa: E731
        self.assertEqual(T.rf_gone_holds(s.ev, hooked=hk, release_floor_us=0)[0], [], "threshold build: in order")
        self.assertEqual(len(T.rf_gone_holds(s.ev, hooked=hk)[0]), 1, "guard-time build: before t_rf_off, flagged")

    def test_gate_k1_the_resets_us_by_seq(self):  # cd323efe-ek: PA10 at the reset's us, after it by seq
        s = keyed().drive(50_000, 0).add(80_300, kind="pa_dac_reset").pin(80_300, "PA10", 1)
        self.assertEqual(T.rf_gone_holds(s.ev)[0], [], "after the reset's write: past RF gone")
        s = keyed().drive(50_000, 0).pin(80_300, "PA10", 1).add(80_300, kind="pa_dac_reset")
        self.assertEqual(len(T.rf_gone_holds(s.ev)[0]), 1, "before the reset's write in the same us: inside")

    def test_the_finding_still_fails_with_the_reset_event(self):
        s = keyed().drive(50_000, 0).frame(60_600, 0x10).add(84_600, kind="pa_dac_reset").pin(84_650, "PB14", 0)
        self.assertEqual(len(T.rf_gone_holds(s.ev)[0]), 1)


class Row(unittest.TestCase):
    def test_check_and_part(self):
        c = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": []})
        ev = keyed().drive(50_000, 0).pin(60_000, "PA10", 1).frame(60_600, 0x10).pin(84_600, "PB14", 0).ev
        self.assertEqual(I.rf_gone_window(c, "row", events=ev), 1)
        self.assertFalse(c.checks[-1]["ok"])
        self.assertTrue(any("not judged" in p and "PA10" in p for p in c.parts), "PA10 not hooked: a part")


if __name__ == "__main__":
    unittest.main()
