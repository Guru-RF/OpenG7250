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


def cycle(t0, sent=True, late_us=None, drop_us=None, unkey=True):
    """One retune on the model's rf.log: RF off and SEND released (the unkey), the PTT edge 3 ms later, SEND 50 ms
    after the edge (or late_us; or none, the T/R relay back at RX drop_us after the edge)."""
    out = [dict(kind="rf", t_us=t0, value=0), dict(kind="send", t_us=t0 + 30_000, value=0)] if unkey else []
    e = t0 + 3_000
    out.append(dict(kind="ptt_edge", t_us=e, value=1))
    if drop_us is not None:
        out.append(dict(kind="tr", t_us=e + drop_us, value=0))
    elif sent:
        out.append(dict(kind="send", t_us=e + (late_us or 50_000), value=1))
    return out


def run(cycles, n=None, hold=0.07):
    ev = [e for cy in cycles for e in cy]
    c = ctx()
    E.keys_reached(c, ev, E.send_asserts(ev), (n if n is not None else len(cycles) - 1), hold, 50_000)
    return c


class KeysReached(unittest.TestCase):
    def test_every_key_in_its_window_passes(self):
        c = run([cycle(90_000 * i) for i in range(11)])
        k = c.checks[-1]
        self.assertTrue(k["ok"], k)
        self.assertIn("11 of 11 keys in their window", k["detail"])
        self.assertIn("rf.log ptt_edge", k["name"])

    def test_a_late_key_fails_though_counted_before(self):  # gate 359 F1: the count alone passed it
        cy = [cycle(90_000 * i) for i in range(11)]
        cy[6] = cycle(90_000 * 6, late_us=80_000)
        k = run(cy).checks[-1]
        self.assertFalse(k["ok"])
        self.assertIn("key 6 at 543000 us late 80.0 ms after", k["detail"])

    def test_an_extra_edge_does_not_make_up_a_missing_key(self):
        cy = [cycle(90_000 * i) for i in range(11)]
        cy[4] = cycle(90_000 * 4, sent=False)
        cy.append([dict(kind="send", t_us=90_000 * 4 + 80_000, value=0),
                   dict(kind="send", t_us=90_000 * 4 + 85_000, value=1)])
        k = run(cy, n=10).checks[-1]
        self.assertFalse(k["ok"])
        self.assertIn("key 4 at 363000 us", k["detail"])

    def test_a_drop_at_the_bound_is_a_part_before_it_a_fail(self):
        cy = [cycle(90_000 * i) for i in range(11)]
        cy[6] = cycle(90_000 * 6, drop_us=50_952)
        c = run(cy)
        self.assertTrue(c.checks[-1]["ok"], c.checks[-1])
        self.assertTrue(any("bounded wait" in p and "key 6" in p for p in c.parts), c.parts)
        cy[6] = cycle(90_000 * 6, drop_us=30_000)
        k = run(cy).checks[-1]
        self.assertFalse(k["ok"])
        self.assertIn("key 6 at 543000 us dropped 30.0 ms after", k["detail"])

    def test_a_coalesced_pair_is_the_benchs_part(self):
        cy = [cycle(90_000 * i) for i in range(11)]
        cy[5] = cycle(90_000 * 5, sent=False, unkey=False)
        c = run(cy)
        self.assertTrue(any("seen as one" in p and "key 5" in p for p in c.parts), c.parts)

    def test_fewer_keys_than_retunes_fail(self):
        k = run([cycle(90_000 * i) for i in range(9)], n=10).checks[-1]
        self.assertFalse(k["ok"])
        self.assertIn("(11 expected)", k["detail"])

    def test_the_models_dump_window(self):
        ev = dropped_window()
        self.assertEqual(E.key_windows(ev, E.send_asserts(ev), 70_000)[1], [(0, 67916127, "dropped", 50952)])

    def test_emulator_starts_at_the_key_latch(self):
        ev = [dict(kind="key", t_us=t, value=1) for t in (1000, 100_000)]
        self.assertEqual(E.key_starts(ev), ([1000, 100_000], "rf.log key 1"))
        self.assertEqual(E.key_windows(ev, [1000, 100_000], 70_000)[1], [], "SEND at the latch's own t_us is inside")


def dropped_window():
    """The model's run of 26 Dec at 6179fd27 (67.9 s): a PTT edge, SEND released, a relay move, then the T/R relay back
    at RX 51 ms after the edge with no SEND (the bounded wait), the next retune keyed."""
    rows = [("key", 67878888, 1), ("send", 67878888, 1), ("key", 67913196, 0), ("rf", 67913196, 0),
            ("ptt_edge", 67916127, 1), ("send", 67945659, 0), ("relay", 67945669, 2), ("tr", 67967079, 0),
            ("relay", 67967079, 5), ("ptt_edge", 68005844, 1), ("relay", 68005844, 9), ("tr", 68026297, 1),
            ("key", 68026297, 1), ("send", 68047282, 1)]
    return [dict(kind=k, t_us=t, value=v) for k, t, v in rows]

if __name__ == "__main__":
    unittest.main()
