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


def with_release(cy, t0, rel_dt=-1_000):
    """A cycle's rf.log with the model's ptt_release (gate 363 N1) rel_dt from its RF off."""
    return cy + [dict(kind="ptt_release", t_us=t0 + rel_dt, value=1)]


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
        cy[6] = cycle(90_000 * 6, drop_us=40_000)  # 13 ms after the previous release: a refusal, before the bound
        k = run(cy).checks[-1]
        self.assertFalse(k["ok"])
        self.assertIn("key 6 at 543000 us dropped 40.0 ms after", k["detail"])

    def test_a_refusal_before_tr_moved_is_a_drop(self):  # model 27 Dec (--relays settle): 'key 788 never'
        cy = [cycle(90_000 * i) for i in range(11)]
        cy[6] = cycle(90_000 * 6, sent=False) + [dict(kind="key_refused", t_us=90_000 * 6 + 3_000 + 51_500, value=1)]
        c = run(cy)
        self.assertTrue(c.checks[-1]["ok"], c.checks[-1])
        self.assertTrue(any("bounded wait" in p and "key 6" in p for p in c.parts), c.parts)

    def test_the_unkeys_own_tr_return_is_no_refusal(self):  # emu 07d02618-ek: 'dropped about 31 ms'
        cy = [cycle(90_000 * i) for i in range(11)]
        cy[6] = cycle(90_000 * 6, sent=False) + [dict(kind="tr", t_us=90_000 * 6 + 31_000, value=0)]
        k = run(cy).checks[-1]
        self.assertFalse(k["ok"])
        self.assertIn("key 6 at 543000 us never", k["detail"], "1 ms after the release at +30 ms: the unkey's return")

    def test_late_before_dropped(self):
        cy = [cycle(90_000 * i) for i in range(11)]
        cy[6] = cycle(90_000 * 6, late_us=80_000) + [dict(kind="tr", t_us=90_000 * 6 + 3_000 + 45_000, value=0)]
        self.assertIn("key 6 at 543000 us late 80.0 ms after", run(cy).checks[-1]["detail"])

    def test_a_release_under_1_ms_before_the_edge_is_the_benchs_pair(self):  # emu key 9: one buffer entry
        t0 = 90_000 * 5
        cy = [with_release(cycle(90_000 * i), 90_000 * i) for i in range(11)]
        cy[5] = with_release(cycle(t0, sent=False, unkey=False), t0, rel_dt=2_500)  # 0.5 ms before the edge at +3
        c = run(cy)
        self.assertTrue(c.checks[-1]["ok"], c.checks[-1])
        self.assertTrue(any("seen as one" in p and "key 5" in p for p in c.parts), c.parts)

    def test_coverage_over_the_keyed_retunes(self):
        c = ctx()
        E.coverage_check(c, 1000, 839, list(range(1001)), [(7, 700, "late", 80_000)] * 71)
        k = c.checks[-1]
        self.assertTrue(k["ok"], k)
        self.assertIn("839 band changes in rf.log over 929 keyed retunes; 71 keys missed", k["detail"])
        c = ctx()
        E.coverage_check(c, 1000, 800, list(range(1001)), [])
        self.assertFalse(c.checks[-1]["ok"])

    def test_a_coalesced_pair_is_the_benchs_part(self):
        cy = [cycle(90_000 * i) for i in range(11)]
        cy[5] = cycle(90_000 * 5, sent=False, unkey=False)
        c = run(cy)
        self.assertTrue(any("seen as one" in p and "key 5" in p for p in c.parts), c.parts)

    def released(self, k, cyk):
        cy = [with_release(cycle(90_000 * i), 90_000 * i) for i in range(11)]
        cy[k] = cyk
        return run(cy)

    def test_gate_363_no_release_seen_is_the_benchs_pair(self):
        c = self.released(5, cycle(90_000 * 5, sent=False, unkey=False))
        self.assertTrue(c.checks[-1]["ok"], c.checks[-1])
        self.assertTrue(any("seen as one" in p and "key 5" in p for p in c.parts), c.parts)

    def test_gate_363_a_release_with_no_unkey_in_10_ms_fails(self):
        t0 = 90_000 * 5
        c = self.released(5, with_release(cycle(t0, sent=False, unkey=False), t0))
        k = c.checks[-1]
        self.assertFalse(k["ok"])
        self.assertIn("key 5 at 453000 us unreleased 4.0 ms before", k["detail"])
        self.assertFalse(c.parts)

    def test_gate_363_a_slow_unkey_after_the_edge_is_no_pair(self):
        t0 = 90_000 * 5  # released at t0 - 1 ms, the edge at t0 + 3 ms, RF off at t0 + 8 ms (9 ms after the release)
        cy = with_release(cycle(t0, unkey=False), t0) + [dict(kind="rf", t_us=t0 + 8_000, value=0),
                                                         dict(kind="send", t_us=t0 + 38_000, value=0)]
        c = self.released(5, cy)
        self.assertTrue(c.checks[-1]["ok"], c.checks[-1])
        cy = with_release(cycle(t0, sent=False, unkey=False), t0) + [dict(kind="rf", t_us=t0 + 8_000, value=0)]
        k = self.released(5, cy).checks[-1]
        self.assertFalse(k["ok"], "no SEND then: never, not the bench's pair")
        self.assertIn("key 5 at 458000 us never", k["detail"], "0153 (a): judged from the RF off after the edge")

    def test_fewer_keys_than_retunes_fail(self):
        k = run([cycle(90_000 * i) for i in range(9)], n=10).checks[-1]
        self.assertFalse(k["ok"])
        self.assertIn("(11 expected)", k["detail"])

    def test_the_models_dump_window(self):
        ev = dropped_window()
        self.assertEqual(E.key_windows(ev, E.send_asserts(ev), 70_000)[1], [(0, 67916127, "dropped", 50952)])

    def test_emulator_starts_at_the_key_latch(self):
        ev = [dict(kind="key", t_us=t, value=1) for t in (1000, 100_000)]
        self.assertEqual(E.key_starts(ev), ([1000, 100_000], "rf.log key 1, the window from 100 us before it"))
        self.assertEqual(E.key_windows(ev, [1000, 100_000], 70_000)[1], [], "SEND at the latch's own t_us is inside")

    def test_emu_send_before_its_latch_is_its_own(self):  # emu f3857a77: key 7, SEND 21 us before the latch
        ev = [dict(kind="key", t_us=t, value=1) for t in (20_750_000, 20_840_646, 20_930_000)]
        asserts = [20_749_990, 20_840_625, 20_929_999]
        self.assertEqual(E.key_windows(ev, asserts, 70_000)[1], [], "no 'late' from the next key's SEND")

    def test_hp_entries_give_the_edges_and_releases(self):
        hp = [dict(t_us=t, b4=b) for t, b in ((0, 3), (40_000, 3), (70_000, 1), (72_000, 3), (100_000, 3),
                                             (105_000, 1), (107_000, 3))]
        got = [(e["kind"], e["t_us"], e["value"]) for e in E.hp_ptt_events(hp)]
        self.assertEqual(got, [("ptt_edge", 0, 1), ("ptt_release", 70_000, 1), ("ptt_edge", 72_000, 1),
                               ("ptt_release", 105_000, 1), ("ptt_edge", 107_000, 0)],
                         "the last edge 7 ms after the keepalive at 100 ms: ignored (B11.6a)")
        self.assertEqual(E.key_starts(E.hp_ptt_events(hp))[1], "key.log hp PTT edges")

    def test_an_ignored_edge_is_the_benchs_part_not_a_missing_key(self):
        cy = [cycle(90_000 * i) for i in range(11)]
        cy[5] = [dict(kind="ptt_edge", t_us=90_000 * 5 + 3_000, value=0)]  # ignored: no key there
        c = run(cy)
        k = c.checks[-1]
        self.assertTrue(k["ok"], k)
        self.assertIn("1 edges ignored by B11.6a", k["detail"])
        self.assertTrue(any("ignored by B11.6a" in p for p in c.parts), c.parts)


def dropped_window():
    """The model's run of 26 Dec at 6179fd27 (67.9 s): a PTT edge, SEND released, a relay move, then the T/R relay back
    at RX 51 ms after the edge with no SEND (the bounded wait), the next retune keyed."""
    rows = [("key", 67878888, 1), ("send", 67878888, 1), ("key", 67913196, 0), ("rf", 67913196, 0),
            ("ptt_edge", 67916127, 1), ("send", 67945659, 0), ("relay", 67945669, 2), ("tr", 67967079, 0),
            ("relay", 67967079, 5), ("ptt_edge", 68005844, 1), ("relay", 68005844, 9), ("tr", 68026297, 1),
            ("key", 68026297, 1), ("send", 68047282, 1)]
    return [dict(kind=k, t_us=t, value=v) for k, t, v in rows]

class T0153(unittest.TestCase):
    """0153 (a): the window from the later of the edge and the unkey (RF off); the lag-plus-step duty."""

    def test_window_from_the_rf_off_when_it_follows_the_edge(self):
        # a press arriving with the release: RF off 4 ms after the edge, SEND 49 ms after RF off (53 after the edge)
        ev = [dict(kind="ptt_edge", t_us=t, value=1) for t in (0, 100_000)]
        ev += [dict(kind="rf", t_us=104_000, value=0)]
        starts, missing = E.key_windows(ev, [10_000, 153_000], 51_000)
        self.assertEqual(missing, [], "53 ms after the edge but 49 after the unkey: inside")
        starts, missing = E.key_windows(ev, [10_000, 153_000], 51_000, rf_offs=[])  # the edge as the start
        self.assertEqual(len(missing), 1, "from the edge alone it would be missed")

    def test_lag_plus_step(self):
        c = ctx()
        ev = [dict(kind="relay_word", t_us=30_800, value=5), dict(kind="relay_word", t_us=131_500, value=6)]
        E.lag_step_check(c, ev, [0, 100_000], 30_000, 0, "n")
        k = c.checks[-1]
        self.assertFalse(k["ok"], "1.5 ms past t_rf_off at the second unkey")
        self.assertIn("latest 1.50 ms", k["detail"])
        c = ctx()
        E.lag_step_check(c, ev[:1], [0], 30_000, 0, "n")
        self.assertTrue(c.checks[-1]["ok"], "0.8 ms (emu's key 7 lines)")

    def test_gate_446_none_pairable_is_no_pass(self):
        c = ctx()
        ev = [dict(kind="key", t_us=50_000, value=1)]  # the next key before any relay command
        E.lag_step_check(c, ev, [0, 100_000], 30_000, 0, "n")
        self.assertTrue(c.no_pass)
        self.assertTrue(any("0 of 2 unkeys" in p for p in c.parts), c.parts)

    def test_gate_446_a_command_250_ms_late_fails(self):
        c = ctx()
        E.lag_step_check(c, [dict(kind="relay_word", t_us=280_000, value=5)], [0], 30_000, 0, "n")
        k = c.checks[-1]
        self.assertFalse(k["ok"])
        self.assertIn("1 of 1 unkeys judged (0 with no relay command", k["detail"])
        self.assertIn("latest 250.00 ms", k["detail"])

    def test_gate_446_j_of_m_named(self):
        c = ctx()
        ev = [dict(kind="relay_word", t_us=30_500, value=5), dict(kind="rf", t_us=60_000, value=1)]
        E.lag_step_check(c, ev, [0, 100_000], 30_000, 0, "n")
        self.assertIn("1 of 2 unkeys judged (1 with no relay command", c.checks[-1]["detail"])

    def test_lag_plus_step_information_on_the_model(self):  # the a110bda5 recount: 5.05 ms under host load
        c = ctx()
        E.lag_step_check(c, [dict(kind="relay", t_us=35_050, value=5)], [0], 30_000, 2_000, "n", judged=False)
        k = c.checks[-1]
        self.assertTrue(k["ok"] and k["name"].startswith("information (not judged"), k)
        self.assertIn("latest 5.05 ms", k["detail"])


if __name__ == "__main__":
    unittest.main()
