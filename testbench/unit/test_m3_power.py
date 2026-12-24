"""T-A3-32, -33, -36, -39, -40, -41 (A3.4c): the DUC packet the bench streams, the envelopes, and the judging
against pa.observe values from a fake. No network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from unittest import mock

from testbench import core, t_m3_power as P


def power_cf(env, n=19_200):
    s2 = [env(k) ** 2 for k in range(n)]
    return max(s2) / (sum(s2) / n)


class Signals(unittest.TestCase):
    def test_packet_is_b10_7(self):
        d = P.packet(7, P.constant, 0)
        self.assertEqual(len(d), 1444)
        self.assertEqual(d[:4], (7).to_bytes(4, "big"))
        self.assertEqual(d[4:10], P.FS.to_bytes(3, "big", signed=True) + bytes(3))

    def test_crest_factors_and_am(self):
        self.assertAlmostEqual(power_cf(P.crest(4)), 4.0)
        self.assertAlmostEqual(power_cf(P.crest(16)), 16.0)
        self.assertAlmostEqual(max(P.am(1.0)(k) for k in range(192)), 1.0, places=2)
        self.assertAlmostEqual(power_cf(P.am(1.0)), 8 / 3, places=1)  # (2A)^2 / (1.5 A^2)


def run(fn, observed):
    ctx = core.Ctx({"radio": {"ip": "192.0.2.1"}, "fixtures": ["pa.detector", "pa.observe"]})
    with mock.patch.object(P, "measure", lambda c, label, cls, env, det, limit_mw=None: dict(observed(label))), \
            mock.patch.dict(core.REGISTRY, {"T-X": fn}):
        return core.run_one("T-X", ctx)


class Judging(unittest.TestCase):
    def test_a3_39(self):
        good = lambda l: {"estimate_mw": 100_000, "mean_mw": 6_250}
        self.assertEqual(run(P.t_a3_39, good)["status"], "pass")
        class_bound = lambda l: {"estimate_mw": 400_000, "mean_mw": 25_000}  # held only to the class bound
        self.assertEqual(run(P.t_a3_39, class_bound)["status"], "fail")

    def test_a3_32_modulated_carrier_not_below_25_w(self):
        over_reduced = lambda l: {"carrier_mw": 16_000, "pep_mw": 64_000}
        r = run(P.t_a3_32, over_reduced)
        self.assertEqual(r["status"], "fail")
        self.assertTrue(any("not reduced below 25 W" in c["name"] and not c["ok"] for c in r["checks"]))

    def test_a3_36_is_whole(self):
        from testbench import t_proposed as T
        ok = lambda l: {"mean_mw": 2_500 if "CW" not in l else 10_000, "estimate_mw": 10_000}
        with mock.patch.object(T, "band_limit", lambda c, idx, w: 100):
            self.assertEqual(run(P.t_a3_36, ok)["status"], "skip")

    def test_a3_36_persistent_c3_case_puts_the_limit_back(self):
        from testbench import t_proposed as T
        calls = []
        ok = lambda l: {"mean_mw": 2_500 if "CW" not in l else 10_000, "estimate_mw": 10_000}
        with mock.patch.object(T, "band_limit", lambda c, idx, w: calls.append((idx, w)) or 100):
            r = run(P.t_a3_36, ok)
        self.assertEqual(calls, [(T.BAND_14, 10), (T.BAND_14, 100)])
        self.assertEqual(sum(1 for c in r["checks"] if c["name"].startswith("persistent C-3")), 3)
        self.assertTrue(all(c["ok"] for c in r["checks"]), r["checks"])
        self.assertEqual(r["status"], "skip")  # the TCI part keeps it whole-skipped

    def test_a3_36_persistent_c3_not_held_fails(self):
        from testbench import t_proposed as T
        bad = lambda l: {"mean_mw": 25_000 if "C-3" in l else (2_500 if "CW" not in l else 10_000), "estimate_mw": 10_000}
        with mock.patch.object(T, "band_limit", lambda c, idx, w: 100):
            self.assertEqual(run(P.t_a3_36, bad)["status"], "fail")

    def test_a3_36_without_a_secret_a_part(self):
        from testbench import t_proposed as T
        ok = lambda l: {"mean_mw": 2_500 if "CW" not in l else 10_000, "estimate_mw": 10_000}
        with mock.patch.object(T, "band_limit", lambda c, idx, w: None):
            r = run(P.t_a3_36, ok)
        self.assertTrue(any("no management secret" in p for p in r.get("parts", [])), r)

    def test_band_limit_in_tenths_of_a_watt(self):
        """Tag 8 carries 0.1 W (Table M-3): 10 W is written as 100, 1000 read back is 100 W (the bench wrote 10 for
        10 W before 12 Dec, so T-A3-64's 5 W was 0.5 W and T-A3-36's C-3 case read 231 mW)."""
        import contextlib
        import struct
        from testbench import mgmt, t_proposed as T, t_update
        sent = []

        class U:
            c = None

            def req(self, cmd, payload):
                sent.append(payload)
                return {"status": 0}
        conf = {"status": 0, "payload": bytes([8, 3, T.BAND_14]) + struct.pack(">H", 1000) + bytes([8, 3, 3, 0, 50])}
        ctx = core.Ctx({"radio": {"ip": "x"}})
        with mock.patch.object(t_update, "secret", lambda c: b"s"), \
                mock.patch.object(t_update, "updating", lambda *a, **k: contextlib.nullcontext(U())), \
                mock.patch.object(mgmt, "req_retransmit", lambda c, cmd: conf):
            old = T.band_limit(ctx, T.BAND_14, 10)
        self.assertEqual(old, 100.0)
        self.assertEqual(sent, [mgmt.config_tlv((8, bytes([T.BAND_14]) + struct.pack(">H", 100)))])
        self.assertTrue(ctx.checks[0]["ok"] and "100 x 0.1 W" in ctx.checks[0]["name"])

    def test_without_the_model_fixtures_a_skip(self):
        ctx = core.Ctx({"radio": {"ip": "192.0.2.1"}, "fixtures": []})
        with mock.patch.dict(core.REGISTRY, {"T-X": P.t_a3_40}):
            self.assertEqual(core.run_one("T-X", ctx)["status"], "skip")


if __name__ == "__main__":
    unittest.main()
