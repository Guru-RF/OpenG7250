"""openg7250, 15 Dec (ek32 on 5a33f2a7-emu-keys): T-B10-50 timed from net.log's arrival, T-B10-52's set written
before the case's session, T-B6-17 judging only its row's claims (spec: the relays are a bench addition), the DDC0
halves of T-B5-13, -17 and -24 parts on a build without DDC0, T-B5-16's timeout. No network.
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import inspect
import json
import unittest
from pathlib import Path

from testbench import t_b5_more, t_emu_b10, t_proposed, t_radio_bodies
from testbench.p2 import PORT_HP


class ReleaseAfterLastHp(unittest.TestCase):
    REP = {"key": [{"t_us": 1_000_000, "on": True}, {"t_us": 1_634_200, "on": False}],
           "hp": [{"t_us": 1_000_000}, {"t_us": 1_100_000}]}  # key.log's hp: 534.2 ms before the release

    def test_net_log_arrival(self):
        net = [{"dir": "to_radio", "radio_port": PORT_HP, "t_us": 1_000_000},
               {"dir": "to_radio", "radio_port": PORT_HP, "t_us": 1_129_000},
               {"dir": "to_radio", "radio_port": 1024, "t_us": 1_300_000}]
        d, src = t_emu_b10.release_after_last_hp(self.REP, net)
        self.assertAlmostEqual(d, 505.2)
        self.assertIn("net.log", src)

    def test_key_log_without_net_log(self):
        d, src = t_emu_b10.release_after_last_hp(self.REP, [])
        self.assertAlmostEqual(d, 534.2)
        self.assertEqual(src, "key.log")

    def test_no_release(self):
        self.assertIsNone(t_emu_b10.release_after_last_hp({"key": [{"t_us": 1, "on": True}], "hp": []}, [])[0])


class Sources(unittest.TestCase):
    def test_t_b10_52_writes_the_set_before_the_cases(self):
        src = inspect.getsource(t_emu_b10.t_b10_e04)
        self.assertLess(src.index("tx_path(ctx, h)"), src.index("for label, duc, reason"))
        self.assertEqual(src.count("tx_path("), 1)

    def test_t_b6_17_judges_no_relay(self):
        src = inspect.getsource(t_radio_bodies.t_b6_17)
        self.assertNotIn('"relay"', src)
        self.assertNotIn("rf.log", src.split('"""')[2])

    def test_ddc0_halves_are_parts_without_ddc0(self):
        for fn in (t_b5_more.t_b5_13, t_b5_more.t_b5_17, t_proposed.t_b5_24, t_b5_more.restarted_bare):
            src = inspect.getsource(fn)
            self.assertIn("EMU_DDC0", src, fn.__name__)

    def test_t_b5_13_reads_the_session_end(self):
        """openg7250, 15 Dec (ek36): no push came on the slow link; B5.8 has the radio answer a run with LINK_STATUS
        there and send nothing else, so the disarm with LINK_DOWN and the unkey are read in the restarted session."""
        src = inspect.getsource(t_b5_more.t_b5_13)
        self.assertNotIn("a TX_STATE push", src)
        self.assertLess(src.index("link(ctx, 10)"), src.index("a run is answered with LINK_STATUS refusal reason 1"))
        self.assertLess(src.index("link(ctx, 100)"), src.index("disarmed with LINK_DOWN"))

    def test_t_b5_16_timeout(self):
        c = json.loads((Path(__file__).resolve().parents[1] / "catalogue" / "catalogue.json").read_text())
        rows = {t["id"]: t for t in (c["tests"] if isinstance(c, dict) else c) if isinstance(t, dict)}
        self.assertGreaterEqual(rows["T-B5-16"].get("timeout_s", 30), 3 * 40 + 60)


class RadioRates(unittest.TestCase):
    """openg7250, 15 Dec (ek32, emu-ddc0): T-B6-15 and -16 measured 36.6 to 39.6 ksps in host time; in radio time
    DDC0 ran 807 packets/s, 192 ksps."""

    def test_rate_from_net_log_in_the_window(self):
        from unittest import mock
        from testbench import core, t_b6_ddc as D
        ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": ["hw.observe", "net.log"]})
        ctx.fixture = lambda op, **a: {}
        rr = D.RadioRates(ctx)
        self.assertTrue(rr.on)
        step = 1e6 / 807  # 807 packets/s
        rr.entries = [{"dir": "from_radio", "radio_port": D.PORT_DDC0, "t_us": 1_000_000 + k * step} for k in range(900)]
        slow_host = [(k, 0.0 + k * 0.006) for k in range(100)]  # what the host saw: about 40 ksps
        self.assertLess(D.rate_of(slow_host), 45)
        k = rr.rate(slow_host, (1_000_000, 1_500_000))
        self.assertAlmostEqual(k, 192, delta=1)
        self.assertEqual(rr.basis(), "radio time, net.log")

    def test_host_time_without_net_log(self):
        from testbench import core, t_b6_ddc as D
        ctx = core.Ctx({"kind": "refmodel", "radio": {"ip": "x"}, "fixtures": []})
        rr = D.RadioRates(ctx)
        pk = [(k, k * 238 / 192_000) for k in range(50)]
        self.assertAlmostEqual(rr.rate(pk, None), 192, delta=0.5)
        self.assertEqual(rr.basis(), "host time")


class FullScale(unittest.TestCase):
    def test_t_b6_12_sets_the_level_first_and_clears(self):
        from unittest import mock
        from testbench import core
        calls = []
        ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": ["fpga.rx"],
                        "fixture_options": {"fpga.rx": ["clear"]}})
        ctx.fixture = lambda op, **a: calls.append((op, a)) or {}
        import math
        big = [(int(7e6 * math.cos(2 * math.pi * k / 48)), int(7e6 * math.sin(2 * math.pi * k / 48))) for k in range(96)]
        H = mock.MagicMock()
        H.return_value.__enter__.return_value = H.return_value
        with mock.patch.object(t_radio_bodies, "Host", H), \
                mock.patch.object(t_radio_bodies, "offered_rates", lambda c, h: [48]), \
                mock.patch.object(t_radio_bodies, "ddc_session", lambda *a: calls.append(("session", {}))), \
                mock.patch.object(t_radio_bodies, "alive", lambda *a: []), \
                mock.patch.object(t_radio_bodies, "ddc_iq", lambda d: big), \
                mock.patch.object(t_radio_bodies, "tone_or_part", lambda *a: True):
            t_radio_bodies.t_b6_12(ctx)
        self.assertEqual(calls[0], ("fpga.rx", {"tone_hz": 1000, "level": 0.9}))
        self.assertEqual(calls[1][0], "session")
        self.assertEqual(calls[-1], ("fpga.rx", {"clear": True}))
        self.assertTrue(all(c["ok"] for c in ctx.checks), ctx.checks)


if __name__ == "__main__":
    unittest.main()
