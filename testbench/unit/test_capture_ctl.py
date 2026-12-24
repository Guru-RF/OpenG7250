"""Integration with g7250ctl capture (ctl 8cd8438): a synthetic scope capture of T-A3-27, turned by ctl's command into
the radio harness's readings file (unit/testdata/capture-t-a3-27), read back through readings.py and t_m3_rfpath's
radio-target Path, judged as T-A3-27 judges it. No network, no g7250ctl run here (ctl ran it; see the README).
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from pathlib import Path as FsPath

from testbench import core, readings, t_m3_rfpath as R

DATA = FsPath(__file__).resolve().parent / "testdata" / "capture-t-a3-27"


class CaptureFromCtl(unittest.TestCase):
    def setUp(self):
        readings.SOURCES = readings.Sources.load(str(DATA / "r.json"), False)
        self.ctx = core.Ctx({"radio": {"ip": "192.0.2.1"}})
        self.ctx.__dict__["_test_id"] = "T-A3-27"
        p = R.Path.__new__(R.Path)
        p.ctx, p.radio, p.captured = self.ctx, True, {}
        self.ctx.__dict__["_scope_n"] = 0
        self.p = p

    def tearDown(self):
        readings.SOURCES = None

    def test_t_a3_27_judged_from_ctls_file(self):
        p, ctx = self.p, self.ctx
        self.assertEqual(p.state(), R.S7, "unkeyed: the 7 MHz state")
        t0 = R.mark(ctx)  # the PTT edge
        sw, key = p.at("relay", R.S14, t0), p.at("key", 1, t0)
        self.assertIsNotNone(sw)
        self.assertIsNotNone(key)
        self.assertTrue(sw < key and key - sw >= R.t_settle_us(ctx) - R.TOL_US, f"{(key - sw) / 1000} ms")
        t1 = R.mark(ctx)  # the unkey
        back, gone = p.at("relay", R.S7, t1), p.at("send", 0, t1)
        self.assertTrue(back is not None and gone is not None and back >= gone)
        self.assertEqual(ctx.parts, [])
        self.assertEqual({r["source"] for r in ctx.__dict__["_readings"]}, {"file:r.json"})

    def test_changes_only_after_trigger_0(self):
        """A bus event in a later trigger is a change (ctl 8cd8438): the bench's "no relay moves" negatives read every
        relay event as a move."""
        import json
        f = json.loads((DATA / "r.json").read_text())["T-A3-27"]
        last = [e["value"] for e in f["scope T0"] if e["kind"] == "relay"][-1]
        for n in (1, 2):
            for e in f[f"scope T{n}"]:
                if e["kind"] == "relay":
                    self.assertNotEqual(e["value"], last, f"trigger {n}: a relay event without a change")
                    last = e["value"]

    def test_kinds_and_probes_are_the_benchs(self):
        import json
        f = json.loads((DATA / "r.json").read_text())["T-A3-27"]
        for n in (0, 1, 2):
            self.assertTrue(all(e["kind"] in R.RFLOG_KINDS for e in f[f"scope T{n}"]))
        probes = {ln["probe"] for k in f["scope map"].values() for ln in k["lines"]}
        self.assertTrue(probes <= {"PF4", "A7", "A0", "A1"}, probes)  # named as the bench names them (HIS 85)


if __name__ == "__main__":
    unittest.main()
