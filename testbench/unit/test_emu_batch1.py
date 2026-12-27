"""The first batch of rows opened to the emulator (openg7250, 27 Dec): B10 arm logic and B11 PTT rules also on the
emulator (emu-keys), the emulator's limits named in each result, the radio side unchanged; T-A3-82 an emulator row.
No network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import json
import unittest
from pathlib import Path

from testbench import core, t_b10_more as T

CAT = json.loads((Path(__file__).resolve().parent.parent / "catalogue" / "catalogue.json").read_text())
ROWS = {t["id"]: t for t in CAT["tests"]}
B10 = ("T-B10-02", "T-B10-05", "T-B10-07", "T-B10-12", "T-B10-17", "T-B10-20", "T-B10-25", "T-B10-27")


class Catalogue(unittest.TestCase):
    def test_b10_batch_also_emulator_radio_kept(self):
        for t in B10:
            self.assertEqual((ROWS[t]["target"], sorted(ROWS[t]["also"])), ("needs-radio", ["emulator", "host"]), t)

    def test_t_a3_82_an_emulator_row(self):
        r = ROWS["T-A3-82"]
        self.assertEqual((r["target"], r["also"]), ("emulator", []))
        self.assertIn("cpu.stall", r["needs"])
        self.assertGreaterEqual(r.get("timeout_s", 30), 3600)


class Limits(unittest.TestCase):
    def ctx(self, kind):
        return core.Ctx({"kind": kind, "radio": {"ip": "x"}, "fixtures": []})

    def test_named_on_the_emulator(self):
        c = self.ctx("emulator")
        T.emu_limit(c, "the unkey's time from rf.log")
        k = c.checks[-1]
        self.assertTrue(k["ok"] and "information (not judged)" in k["name"])
        self.assertIn("emu-keys", k["detail"])
        self.assertIn("no RF measured", k["detail"])
        self.assertIn("the unkey's time from rf.log", k["detail"])

    def test_nothing_on_the_model(self):
        c = self.ctx("model")
        T.emu_limit(c)
        self.assertEqual(c.checks, [])


B11 = ("T-B11-02", "T-B11-10", "T-B11-11", "T-B11-14", "T-B11-15", "T-B11-16")


class B11Inject(unittest.TestCase):
    """B11 PTT rules on the emulator: each phase placed by net.inject (exact offsets on the radio's clock)."""

    def test_catalogue(self):
        for t in B11:
            self.assertEqual((ROWS[t]["target"], sorted(ROWS[t]["also"])), ("needs-radio", ["emulator", "host"]), t)

    def owner(self, kind, fixtures):
        from unittest import mock
        calls, sent = [], []
        c = core.Ctx({"kind": kind, "radio": {"ip": "x"}, "fixtures": list(fixtures)})
        c.fixture = lambda name, **kw: (calls.append((name, kw)) or {"t_us": list(kw.get("at_us", []))})
        o = mock.MagicMock()
        o.ctx, o.hp = c, {}
        o.h.port = 50000
        o.h.send = lambda port, data: sent.append((port, data))
        return c, o, calls, sent

    def test_the_emulator_injects_the_plan(self):
        from unittest import mock
        from testbench import t_m3_b11 as B
        c, o, calls, sent = self.owner("emulator", ["net.inject", "hw.observe"])
        with mock.patch.object(B, "is_model", lambda e: False), mock.patch.object(B, "radio_wait", lambda ctx, s: None):
            B.play(o, [(0, 1, 0), (2, 0, 0), (4, 1, 0)])
        inj = [kw for n, kw in calls if n == "net.inject"]
        self.assertEqual(len(inj), 1)
        self.assertEqual(inj[0]["at_us"], [50_000, 52_000, 54_000])
        self.assertEqual(inj[0]["to_port"], B.PORT_HP)
        self.assertEqual(sent, [], "no host send on the emulator")
        self.assertTrue(o.hp["ptt"])

    def test_the_model_keeps_the_host_wait(self):
        from unittest import mock
        from testbench import t_m3_b11 as B
        c, o, calls, sent = self.owner("emulator", ["net.inject"])
        with mock.patch.object(B, "is_model", lambda e: True), mock.patch.object(B, "scale", lambda: 1.0):
            B.play(o, [(0, 1, 0), (1, 0, 0)])
        self.assertEqual([n for n, _ in calls], [])
        self.assertEqual(len(sent), 2)

    def test_the_emulator_without_net_inject_skips(self):
        from unittest import mock
        from testbench import t_m3_b11 as B
        c = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": []})
        with mock.patch.object(B, "is_model", lambda e: False):
            with self.assertRaises(core.Skip) as e:
                B.session(c, lambda p: None)
        self.assertIn("net.inject", str(e.exception))


class GroupB1(unittest.TestCase):
    """Group B's first commit (openg7250, 27 Dec): T-A3-31, T-B8-13, T-B8-14, T-A3-19, T-A3-44 also on the emulator;
    the PA temperature filtered by the image there (P-SEN-4), each step held in radio time."""

    def test_catalogue(self):
        for t in ("T-A3-19", "T-A3-31", "T-A3-44", "T-B8-13", "T-B8-14"):
            self.assertIn("emulator", ROWS[t]["also"], t)
            self.assertIn("power.cycle", ROWS[t]["needs"], t)
        self.assertEqual(ROWS["T-A3-31"]["target"], "needs-radio")
        self.assertEqual(ROWS["T-B8-13"]["target"], "host")
        self.assertGreaterEqual(ROWS["T-B8-13"]["timeout_s"], 300)

    def fake(self, kind, model=False):
        from unittest import mock
        from testbench import t_m3_faults as F
        c = core.Ctx({"kind": kind, "radio": {"ip": "x"}, "fixtures": ["sensor.set"]})
        sets, idles = [], []
        c.fixture = lambda fx, **kw: sets.append((fx, kw)) or {}
        o = mock.MagicMock()
        o.idle = lambda s: idles.append(s)
        return F, c, o, sets, idles, mock.patch.object(core, "is_model", lambda e: model)

    def test_the_model_at_once(self):
        F, c, o, sets, idles, p = self.fake("refmodel", model=True)
        with p:
            self.assertIsNone(F.temp_settle(c, o, 70_000, until=lambda: False))
        self.assertEqual(idles, [0.05])

    def test_the_emulator_until_or_five_time_constants(self):
        F, c, o, sets, idles, p = self.fake("emulator")
        hits = iter([False, False, True])
        with p:
            w = F.temp_settle(c, o, 75_000, until=lambda: next(hits))
        self.assertAlmostEqual(w, 0.6)
        F, c, o, sets, idles, p = self.fake("emulator")
        with p:
            w = F.temp_settle(c, o, 75_000, until=lambda: False)
        self.assertGreaterEqual(w, F.SETTLE_TAUS * F.filter_tau_s(c))
        self.assertEqual(F.filter_tau_s(c), 5.0)

    def test_hot_on_the_emulator_below_the_plausible_edge(self):
        from testbench import encodings as E, t_m3_faults as F
        self.assertLess(E.pa_temp_raw(F.HOT_EMU_MC), 4000, "inside P-SEN-2's range")
        self.assertGreater(F.HOT_EMU_MC, 80_000, "above T4")


class LastHpArrival(unittest.TestCase):
    """T-B10-07: the last High Priority packet's arrival from net.log, not the bench's mark after its send."""

    def test_from_net_log(self):
        from unittest import mock
        c = core.Ctx({"kind": "refmodel", "radio": {"ip": "x"}, "fixtures": ["net.log"]})
        h = mock.MagicMock()
        h.port = 50000
        es = [{"dir": "to_radio", "radio_port": 1027, "peer": "10.0.0.1:50000", "t_us": t} for t in (100, 200, 900)]
        es.append({"dir": "to_radio", "radio_port": 1027, "peer": "10.0.0.1:50001", "t_us": 300})
        with mock.patch("testbench.t_a2.netlog_read", lambda ctx: es):
            self.assertEqual(T.last_hp_arrival(c, h, 500), 200)
            self.assertIsNone(T.last_hp_arrival(c, h, None))

    def test_no_net_log(self):
        from unittest import mock
        c = core.Ctx({"kind": "refmodel", "radio": {"ip": "x"}, "fixtures": []})
        self.assertIsNone(T.last_hp_arrival(c, mock.MagicMock(), 500))


if __name__ == "__main__":
    unittest.main()
