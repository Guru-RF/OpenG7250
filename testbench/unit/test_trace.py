"""Unit test of the hw.trace reader on synthetic events (v1.4 schema, v1.3 events too).
Run: python3 -m unittest discover -s unit -t .  (from testbench/). MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest

from testbench.trace import check_pins, check_safe


def gpio(seq, pin, level, mode="output", pull=None):
    e = dict(seq=seq, t_us=seq, kind="gpio", pin=pin, level=level, mode=mode)
    if pull:
        e["pull"] = pull
    return e


def spi(seq, bus, data):
    return dict(seq=seq, t_us=seq, kind="spi", bus=bus, cs=None, data=data)


# the snapshot hw.trace start emits (v1.4), for a firmware that holds the HIS 85 safe state
START = [gpio(1, "PF4", 1), gpio(2, "PF6", 0), gpio(3, "PC7", 0), gpio(4, "PH11", 0),
         gpio(5, "PA10", 1), gpio(6, "PH10", 1), gpio(7, "PD13", 1), gpio(8, "PG2", 1),
         gpio(9, "PG5", 1), gpio(10, "PD12", 0), gpio(11, "PB10", 0),
         gpio(12, "PD5", "z", mode="analog")]  # PD5 high-impedance: allowed (HIS 70)
RUN = [spi(20, "SPI1", "01"), gpio(21, "PA11", 1), gpio(22, "PA10", 0),  # good chain A frame, then OE on
       dict(seq=23, t_us=23, kind="reset", cause="power"), dict(seq=24, kind="unknown-kind"),
       spi(25, "SPI1", "ff00ff"), gpio(26, "PH12", 1), gpio(27, "PH10", 0)]  # chain B frame, then OE on
SAFE = START + RUN


def failed(events):
    return [n for n, ok, _ in check_safe(events) if not ok]


class TraceTest(unittest.TestCase):
    def test_safe_trace_passes(self):
        self.assertEqual(failed(SAFE), [])

    def test_v13_events_without_mode(self):
        old = [dict(seq=1, t_us=1, kind="gpio", pin="PF6", level=0), spi(2, "SPI1", "01"),
               dict(seq=3, t_us=3, kind="gpio", pin="PA11", level=1)]
        self.assertEqual(failed(old), [])

    def test_each_violation_is_found(self):
        cases = {
            "PA11 frame with bit 7": ([spi(30, "SPI1", "81"), gpio(31, "PA11", 0)], "chain A bit 7"),
            "T/R line driven to TX": ([gpio(30, "PF6", 1)], "PF6:"),
            "T/R line released": ([gpio(30, "PF4", "z", mode="input", pull="none")], "PF4:"),
            "ATU strobe pulsed": ([gpio(30, "PG2", 0)], "PG2:"),
            "ATU strobe floating": ([gpio(30, "PG5", "z", mode="analog")], "PG5:"),
            "ATU strobe in AF, unknown": ([gpio(30, "PD13", None, mode="af")], "PD13:"),
            "PD12 high": ([gpio(30, "PD12", 1)], "PD12:"),
            "PD12 not held": ([gpio(30, "PD12", "z", mode="analog")], "PD12:"),
            "codec out of reset": ([gpio(30, "PB10", 1)], "PB10:"),
            "PD5 driven low": ([gpio(30, "PD5", 0)], "PD5:"),
        }
        for name, (extra, prefix) in cases.items():
            bad = failed(SAFE + extra)
            self.assertEqual(len(bad), 1, (name, bad))
            self.assertTrue(bad[0].startswith(prefix), (name, bad))

    def test_oe_before_latch(self):
        # OE enabled (low) before any chain A frame: fails; z before the latch: fails too
        self.assertTrue(any(n.startswith("PA10") for n in failed(START + [gpio(30, "PA10", 0)])))
        self.assertTrue(any(n.startswith("PH10") for n in failed(START + [gpio(30, "PH10", "z", mode="analog")])))
        # after a latched frame with bit 7 set the OE is still not free
        bad = failed(START + [spi(30, "SPI1", "80"), gpio(31, "PA11", 1), gpio(32, "PA10", 0)])
        self.assertTrue(any(n.startswith("PA10") for n in bad), bad)

    def test_pd5_high_z_and_unknown_pass(self):
        for v, mode in ((1, "af"), ("z", "analog"), (None, "af")):
            self.assertEqual(failed(SAFE + [gpio(30, "PD5", v, mode=mode)]), [], (v, mode))

    def test_snapshot_pins(self):
        pins = {e["pin"]: dict(level=e["level"], mode=e["mode"]) for e in START}
        self.assertTrue(all(ok for _, ok, _ in check_pins(pins)))
        pins["PH9"] = dict(level=1, mode="output")
        self.assertTrue(all(ok for _, ok, _ in check_pins(pins)))
        pins["PH9"] = dict(level=0, mode="output")
        self.assertEqual([n[:4] for n, ok, _ in check_pins(pins) if not ok], ["PH9:"])
        pins["PH9"] = dict(level=1, mode="output")
        pins["PG2"] = dict(level="z", mode="analog")
        bad = [n for n, ok, _ in check_pins(pins) if not ok]
        self.assertEqual(len(bad), 1)
        self.assertTrue(bad[0].startswith("PG2"))


class KeyOrder0088(unittest.TestCase):
    """0088 (proposed): bias and chain A's enable before the T/R relay (trace.key_order_0088)."""

    def ev(self, *items):
        return [dict(e, t_us=t) for t, e in items]

    def test_bias_and_enable_before_tr(self):
        from testbench.trace import key_order_0088
        ok, _ = key_order_0088(self.ev((100, {"kind": "pa_dac", "channel": 2, "value": 900}),
                                       (110, {"kind": "gpio", "pin": "PA10", "level": 0}),
                                       (200, {"kind": "gpio", "pin": "PF6", "level": 1})))
        self.assertTrue(ok)

    def test_tr_first_fails(self):
        from testbench.trace import key_order_0088
        ok, _ = key_order_0088(self.ev((100, {"kind": "gpio", "pin": "PF4", "level": 0}),
                                       (150, {"kind": "pa_dac", "channel": 7, "value": 5}),
                                       (160, {"kind": "gpio", "pin": "PA10", "level": 0})))
        self.assertFalse(ok)

    def test_a_zero_bias_write_or_another_channel_is_not_the_bias(self):
        from testbench.trace import key_order_0088
        ok, why = key_order_0088(self.ev((100, {"kind": "pa_dac", "channel": 2, "value": 0}),
                                         (101, {"kind": "pa_dac", "channel": 1, "value": 70}),
                                         (110, {"kind": "gpio", "pin": "PA10", "level": 0}),
                                         (200, {"kind": "gpio", "pin": "PF6", "level": 1})))
        self.assertFalse(ok)
        self.assertIn("not every step", why)


from testbench.trace import check_fpga  # noqa: E402


def boot(seq, t):
    return dict(seq=seq, t_us=t, kind="boot", at="0x08020000", pc="0x08020101")


def at(seq, t, pin, level, mode="output"):
    return dict(seq=seq, t_us=t, kind="gpio", pin=pin, level=level, mode=mode)


def held_ok(seq0, t):
    """Every held pin at its safe level at time t."""
    lv = dict(PF4=1, PF6=0, PC7=0, PH11=0, PA10=1, PH10=1, PD13=1, PG2=1, PG5=1, PD12=0, PB10=0)
    return [at(seq0 + i, t, p, v) for i, (p, v) in enumerate(lv.items())]


class BootWindowTest(unittest.TestCase):
    def test_z_before_boot_plus_20us_is_outside_the_spec(self):
        ev = [boot(1, 1000), at(2, 1005, "PF4", "z", "analog")] + held_ok(10, 1015)
        self.assertEqual([n for n, ok, _ in check_safe(ev, since="boot") if not ok], [])

    def test_wrong_level_at_boot_plus_20us_fails(self):
        # PF4 still "z" at boot + 20 us: the state at that moment is judged
        ev = [boot(1, 1000), at(2, 1005, "PF4", "z", "analog")] + [e for e in held_ok(10, 1015) if e["pin"] != "PF4"] \
            + [at(30, 1100, "PF4", 1)]
        bad = [n for n, ok, _ in check_safe(ev, since="boot") if not ok]
        self.assertEqual(len(bad), 1)
        self.assertTrue(bad[0].startswith("PF4"))

    def test_start_mode_skips_the_replayed_boot_phase(self):
        # replayed boot phase (within 10 ms) with a bad level, then the start snapshot is right
        ev = [boot(1, 1000), at(2, 1030, "PD12", 1)] + held_ok(10, 50_000)
        self.assertEqual([n for n, ok, _ in check_safe(ev, since="start") if not ok], [])
        self.assertTrue(any(n.startswith("PD12") for n, ok, _ in check_safe(ev, since="boot") if not ok))

    def test_reset_during_the_trace_opens_a_new_window(self):
        ev = held_ok(1, 50_000) + [dict(seq=20, t_us=60_000, kind="reset", cause="power"), boot(21, 60_010),
                                   at(22, 60_015, "PG2", "z", "analog")] + held_ok(30, 60_040)
        self.assertEqual([n for n, ok, _ in check_safe(ev, since="start") if not ok], [])


def cmd_byte(seq, byte):
    """D0-D7 = byte, then CMD and STB up, both down (HIS 80)."""
    ev = [at(seq + i, seq, f"PE{i}", (byte >> i) & 1) for i in range(8)]
    return ev + [at(seq + 8, seq, "PE8", 1), at(seq + 9, seq, "PE9", 1), at(seq + 10, seq, "PE9", 0),
                 at(seq + 11, seq, "PE8", 0)]


class FpgaBusTest(unittest.TestCase):
    def base(self):
        return [at(1, 1, "PE9", 0), at(2, 1, "PE8", 0)] + held_ok(3, 1)

    def test_clean_bus(self):
        ev = self.base() + cmd_byte(100, 0x08) + cmd_byte(200, 0x01)
        self.assertEqual([n for n, ok, _ in check_fpga(ev) if not ok], [])

    def test_forbidden_command(self):
        bad = [n for n, ok, _ in check_fpga(self.base() + cmd_byte(100, 0x05)) if not ok]
        self.assertEqual(len(bad), 1)
        self.assertIn("0x05", bad[0])

    def test_0x01_outside_the_safe_state(self):
        ev = self.base() + [at(50, 50, "PF6", 1)] + cmd_byte(100, 0x01)
        bad = [n for n, ok, _ in check_fpga(ev) if not ok]
        self.assertEqual(len(bad), 1)
        self.assertIn("0x01", bad[0])

    def test_data_back_to_output_with_stb_high(self):
        ev = self.base() + [at(50, 50, "PE0", 0, "input"), at(51, 51, "PE9", 1), at(52, 52, "PE0", 0, "output")]
        bad = [n for n, ok, _ in check_fpga(ev) if not ok]
        self.assertEqual(len(bad), 1)
        self.assertIn("D0-D7", bad[0])



def sbyte(seq, data, bus="SPI1"):
    """One SPI1 byte as the emulator gives it where the image sets no transfer length (run a381f)."""
    return dict(seq=seq, t_us=seq, kind="spi_byte", bus=bus, data=data)


def latch(seq, pin="PA11"):
    """The latch pair the emulator gives after each byte: 0 then 1 at the byte's t_us."""
    return [dict(seq=seq, t_us=seq, kind="gpio", pin=pin, level=0, mode="output"),
            dict(seq=seq + 1, t_us=seq, kind="gpio", pin=pin, level=1, mode="output")]


GAP = "chain A frames decoded where the trace has SPI1 bytes or chain A latch edges (no decoder gap)"


class SpiByte(unittest.TestCase):
    """emu run a381f (T-A3-81, tb 1c2995dd): no "spi" event, every SPI1 byte a "spi_byte", each followed by PA11 0
    then 1 at its t_us. The bench read "spi" alone, so check_safe's chain A checks and chain_a_frames saw no frame."""

    def test_check_safe_reads_spi_byte_frames(self):
        good = START + [sbyte(20, "10")] + latch(21) + [gpio(23, "PA10", 0)]
        self.assertEqual(failed(good), [])
        bad = START + [sbyte(20, "90")] + latch(21)
        self.assertIn("chain A bit 7 clear in every latched frame (HIS 85)", failed(bad))

    def test_pa10_freed_only_by_a_decoded_frame_with_bit_7_clear(self):
        on_too_soon = START + [sbyte(20, "90")] + latch(21) + [gpio(23, "PA10", 0)]
        self.assertTrue(any(n.startswith("PA10") for n in failed(on_too_soon)))

    def test_chain_b_from_three_single_bytes(self):
        ev = START + [sbyte(20, "ff"), sbyte(21, "00"), sbyte(22, "ff")] + latch(23, "PH12") + [gpio(25, "PH10", 0)] \
            + [sbyte(26, "01")] + latch(27)
        self.assertEqual(failed(ev), [])

    def test_the_byte_latched_is_the_last_one_shifted(self):
        ev = START + [spi(20, "SPI1", "9010")] + latch(21)
        self.assertEqual(failed(ev), [], "a 2-byte transfer: chain A holds the last byte, 0x10")

    def test_a_decoder_gap_fails(self):
        undecoded = START + [sbyte(20, "10", bus="SPI1")]  # a byte, never latched
        self.assertEqual(failed(undecoded), [GAP])
        edges_only = START + [gpio(20, "PA11", 1), gpio(21, "PA11", 0), gpio(22, "PA11", 1)]
        self.assertEqual(failed(edges_only), [GAP])
        detail = [d for n, ok, d in check_safe(edges_only) if n == GAP][0]
        self.assertEqual(detail, "0 chain A frames decoded; 0 SPI1 bytes, 2 PA11 edges")

    def test_no_spi1_and_no_latch_edge_no_gap(self):
        self.assertEqual(failed(START), [])
        self.assertEqual(failed(START + [gpio(20, "PA11", 1)]), [], "a replayed level alone is no edge")
        self.assertEqual(failed([]), [], "the model's empty trace")

    def test_replayed_boot_edges_before_the_start_no_gap(self):
        """hw.trace start replays boot-phase gpio events, not their SPI bytes (v1.4): edges before the start time do
        not count."""
        boot = [dict(seq=1, t_us=100, kind="boot", at="0x08020000", pc="0x08020101"),
                dict(seq=2, t_us=200, kind="gpio", pin="PA11", level=1, mode="output"),
                dict(seq=3, t_us=300, kind="gpio", pin="PA11", level=0, mode="output"),
                dict(seq=4, t_us=301, kind="gpio", pin="PA11", level=1, mode="output")]
        start = [dict(e, seq=10 + i, t_us=50_000) for i, e in enumerate(START)]
        ev = boot + start
        self.assertNotIn(GAP, [n for n, ok, _ in check_safe(ev, since="start", start_t_us=50_000) if not ok])
        live = [dict(seq=40, t_us=60_000, kind="gpio", pin="PA11", level=0, mode="output"),
                dict(seq=41, t_us=60_000, kind="gpio", pin="PA11", level=1, mode="output")]
        self.assertIn(GAP, [n for n, ok, _ in check_safe(ev + live, since="start", start_t_us=50_000) if not ok],
                      "an edge after the start with no byte decoded is a gap")

    def test_chain_a_frames_rising_edge_and_trace_order(self):
        from testbench.trace import chain_a_frames
        ev = [dict(seq=1, t_us=100, kind="gpio", pin="PA11", level=1), sbyte(2, "90")]
        ev[1]["t_us"] = 200
        ev += [dict(seq=3, t_us=200, kind="gpio", pin="PA11", level=0),
               dict(seq=4, t_us=200, kind="gpio", pin="PA11", level=1),
               dict(seq=5, t_us=300, kind="spi_byte", bus="SPI1", data="10"),
               dict(seq=6, t_us=300, kind="gpio", pin="PA11", level=0)]  # a falling edge alone latches nothing
        self.assertEqual(chain_a_frames(ev), [(200, 0x90)])
        ev.append(dict(seq=7, t_us=300, kind="gpio", pin="PA11", level=1))
        self.assertEqual(chain_a_frames(ev), [(200, 0x90), (300, 0x10)])
        self.assertEqual(chain_a_frames(ev, 250), [(300, 0x10)])
        ev.append(dict(seq=8, t_us=400, kind="spi", bus="SPI2", data="80"))  # SPI2: not chain A
        ev += [dict(seq=9, t_us=400, kind="gpio", pin="PA11", level=0), dict(seq=10, t_us=400, kind="gpio", pin="PA11", level=1)]
        self.assertEqual(chain_a_frames(ev)[-1], (400, 0x10))

    def test_whole_transfer_spi_still_read(self):
        from testbench.trace import chain_a_frames
        ev = [dict(seq=1, t_us=1, kind="gpio", pin="PA11", level=0), spi(2, "SPI1", "ff0010"),
              dict(seq=3, t_us=3, kind="gpio", pin="PA11", level=1)]
        self.assertEqual(chain_a_frames(ev), [(3, 0x10)])

if __name__ == "__main__":
    unittest.main()
