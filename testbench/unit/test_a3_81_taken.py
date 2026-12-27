"""T-A3-81 (a) from the last datagram taken into port 1027 (gate j3, k1; emu on cd323efe-ek: the bench's last
keepalives delivered 41 to 107 ms late, in bursts): key.log hp's arrival up to the trial's RF off, refused ones not
counted, the send-to-delivery lag as information. No network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and
ON8ST."""
import unittest

from testbench import core, t_a3_81 as A


def log(hp, rf_off):
    return dict(hp=[dict(t_us=t, **x) for t, x in hp], rf=[dict(t_us=rf_off - 5_000_000, on=1), dict(t_us=rf_off, on=0)],
                key=[], has_rf=True)


class Taken(unittest.TestCase):
    def test_late_deliveries_after_the_stop_count(self):  # trial 4 at KT 100: the bursts after the bench's stop
        stop = 36_800_000
        lg = log([(36_790_000, {}), (36_868_719, {}), (36_868_719, {"refused": True}), (36_884_153, {}),
                  (36_895_006, {})], 36_996_806)
        r = A.keylog_last_taken(lg, stop)
        self.assertEqual(r["last_hp_us"], 36_895_006)
        self.assertEqual(r["refused"], 1)
        self.assertEqual(r["lag_us"], 95_006)
        self.assertAlmostEqual((36_996_806 - r["last_hp_us"]) / 1000, 101.8, places=1)

    def test_a_refused_datagram_is_not_the_last(self):
        lg = log([(1_000, {}), (2_000, {"taken": False})], 120_000)
        self.assertEqual(A.keylog_last_taken(lg, 500)["last_hp_us"], 1_000)

    def test_lag_information_line(self):
        c = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": []})
        tr = [dict(last_hp_us=1_000_000 * i, rf_off_us=1_000_000 * i + 101_000, has_rf=True, hp_lag_us=41_000 + i,
                   hp_refused=1 if i == 2 else 0, ts=A.REASON_TIMEOUT << 16, arm=1) for i in range(1, 4)]
        A.judge_timeout(c, [], [], 0, tr, 100, 0)
        info = [k for k in c.checks if "send-to-delivery lag" in k["name"]]
        self.assertTrue(info and info[0]["ok"])
        self.assertIn("1 datagrams refused", info[0]["detail"])
        self.assertTrue(next(k for k in c.checks if k["name"].startswith("(a) RF off 100 to 110 ms"))["ok"])
        c = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": []})
        for t in tr:
            t["hp_refused"] = 0
        A.judge_timeout(c, [], [], 0, tr, 100, 0)
        info = [k for k in c.checks if "send-to-delivery lag" in k["name"]]
        self.assertIn("key.log lists taken datagrams only", info[0]["detail"])


if __name__ == "__main__":
    unittest.main()
