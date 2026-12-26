"""T-A3-76: the keys that reached SEND counted and judged (gate 341 N1): a key whose SEND has not come within the hold
(the bound + 20 ms) before the next unkey is a fail, not a retune with nothing to judge. No network. MIT, Copyright (c)
2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest

from testbench import core, t_emu_a3 as E


def ctx():
    return core.Ctx({"kind": "model", "radio": {"ip": "x"}, "fixtures": []})


class Asserts(unittest.TestCase):
    def test_model_send_edges(self):
        ev = [dict(kind="send", t_us=t, value=v) for t, v in ((10, 1), (20, 1), (30, 0), (40, 1), (50, 0))]
        ev.append(dict(kind="rf", t_us=15, value=1))
        self.assertEqual(E.send_asserts(ev), [10, 40], "a repeated 1 is no new assertion")

    def test_lines_used_where_given(self):
        ev = [dict(kind="send", t_us=5, value=1)]
        self.assertEqual(E.send_asserts(ev, [(100, 1), (170, 0), (240, 1)]), [100, 240])


class KeysReached(unittest.TestCase):
    def test_every_key_reached_passes(self):
        c = ctx()
        E.keys_reached(c, [72_000 * i for i in range(11)], 10, 0.07)
        k = c.checks[-1]
        self.assertTrue(k["ok"], k)
        self.assertIn("11 of 11 keys reached SEND", k["detail"])
        self.assertIn("70 ms", k["name"])

    def test_a_key_past_the_hold_fails_and_is_placed(self):
        c = ctx()
        asserts = [72_000 * i for i in range(11) if i != 6]
        E.keys_reached(c, asserts, 10, 0.07)
        k = c.checks[-1]
        self.assertFalse(k["ok"])
        self.assertIn("10 of 11 keys reached SEND", k["detail"])
        self.assertIn("144.0 ms from 360000 us", k["detail"])

    def test_none_seen_fails(self):
        c = ctx()
        E.keys_reached(c, [], 10, 0.07)
        self.assertFalse(c.checks[-1]["ok"])


if __name__ == "__main__":
    unittest.main()
