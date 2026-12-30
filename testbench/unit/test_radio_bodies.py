"""The signal helpers of t_radio_bodies (T-B6-09, -11, -12, -28): 24-bit two's complement, the DDC0 packet's
samples, the DFT bin's sign, sequence gaps. No network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import math
import unittest
from unittest import mock

from testbench.t_radio_bodies import ddc_iq, dft_db, s24, seq_gaps


def s24b(v: int) -> bytes:
    return (v & 0xFFFFFF).to_bytes(3, "big")


def packet(seq: int, iq) -> bytes:
    b = seq.to_bytes(4, "big") + bytes(8) + (24).to_bytes(2, "big") + len(iq).to_bytes(2, "big")
    for i, q in iq:
        b += s24b(i) + s24b(q)
    return b + bytes(1444 - len(b))


class Samples(unittest.TestCase):
    def test_two_s_complement_msb_first(self):
        self.assertEqual(s24(s24b(-1), 0), -1)
        self.assertEqual(s24(s24b(-(1 << 23)), 0), -(1 << 23))
        self.assertEqual(s24(s24b((1 << 23) - 1), 0), (1 << 23) - 1)

    def test_packet_samples(self):
        self.assertEqual(ddc_iq([packet(1, [(5, -7), (-(1 << 23), (1 << 23) - 1)])]),
                         [(5, -7), (-(1 << 23), (1 << 23) - 1)])


class Tone(unittest.TestCase):
    def test_a_tone_above_the_centre_shows_at_plus_delta_not_minus(self):
        n, rate, f = 4800, 48_000, 1000
        iq = [(round(1e6 * math.cos(2 * math.pi * f * k / rate)), round(1e6 * math.sin(2 * math.pi * f * k / rate)))
              for k in range(n)]
        self.assertGreater(dft_db(iq, rate, f) - dft_db(iq, rate, -f), 30)

    def test_swapped_i_and_q_show_below(self):
        n, rate, f = 4800, 48_000, 1000
        iq = [(round(1e6 * math.sin(2 * math.pi * f * k / rate)), round(1e6 * math.cos(2 * math.pi * f * k / rate)))
              for k in range(n)]
        self.assertGreater(dft_db(iq, rate, -f) - dft_db(iq, rate, f), 30)


class Gaps(unittest.TestCase):
    def test_gaps_and_wrap(self):
        self.assertEqual(seq_gaps([packet(s, []) for s in (1, 2, 3)]), [])
        self.assertEqual(seq_gaps([packet(s, []) for s in (1, 3)]), [(1, 3)])
        self.assertEqual(seq_gaps([packet(s, []) for s in (0xFFFFFFFF, 0)]), [])


class SpecAb602bcc(unittest.TestCase):
    """spec 841a3f4d (in ab602bcc): T-A1-52 names the foreign UPDATE_BEGIN, RETURN_TO_STOCK and ENTER_VENDOR_RECOVERY
    only (A1.8a item 6); T-A1-80's third case is after the restart an activation causes."""
    def test_a1_52_sends_no_update_activate(self):
        import inspect
        from testbench import t_radio_bodies
        src = inspect.getsource(t_radio_bodies.t_a1_52)
        self.assertNotIn('"UPDATE_ACTIVATE"', src)
        for cmd in ("RETURN_TO_STOCK", "ENTER_VENDOR_RECOVERY"):
            self.assertIn(cmd, src)

    def test_a1_80_label(self):
        import inspect
        from testbench import t_update
        self.assertIn("after the restart that an activation causes", inspect.getsource(t_update.t_a1_80))


class KeyedLead0148(unittest.TestCase):
    """T-B6-09's keyed case (0148, spec 06f58d88): the host's I&Q at least 5 ms ahead, judged from the DUC depth."""

    def go(self, depth):
        from testbench import core
        from testbench.t_radio_bodies import keyed_lead
        c = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": []})
        keyed_lead(c, depth, 48)
        return c.checks[0]

    def test_at_least_5_ms(self):
        c = self.go([4800, 1000, 960])
        self.assertTrue(c["ok"], c)
        self.assertIn("at or above 960 samples", c["name"])

    def test_below_fails(self):
        c = self.go([4800, 959])
        self.assertFalse(c["ok"])
        self.assertEqual(c["detail"], "2 packets, 959 to 4800 samples")

    def test_no_depth_is_information(self):
        c = self.go([])
        self.assertTrue(c["ok"])
        self.assertTrue(c["name"].startswith("information (not judged)"))

    def test_the_feed_runs_before_the_key(self):
        import inspect
        from testbench import t_radio_bodies as R
        src = inspect.getsource(R.b6_09_body)
        self.assertLess(src.index("o.idle(LEAD_FEED_S)"), src.index("o.set(ptt=True)"))
        self.assertIn("with iq_feed(ctx, h, 0.5):", src)
        self.assertNotIn("Load(", src)

    def test_the_rate_set_before_the_arm(self):
        """0144: a DDC0 rate sent while armed is held (reason 16): the model's run of 22 Dec sent no DDC0 packet."""
        import inspect
        from testbench import t_radio_bodies as R
        src = inspect.getsource(R.b6_09_body)
        self.assertIn("armed_at(ctx, h, rate,", src)
        k = src.index("armed_at(ctx, h, rate,")
        self.assertNotIn("ddc_specific(rate, True)", src[k:])
        self.assertNotIn("armed_owner(", src)  # every armed session through armed_at (DDC0 streaming first)


class MarkedLoss0149(unittest.TestCase):
    """T-B6-09 under 0149 (a1; spec f9bcd19c): 192 ksps judged by the marks; 48 and 96 without loss."""

    def run_(self, skips=((1.0, 3),), marks=(1.05,), dl=3, dt=2, n=1600, want=1613, share=0.18, end=None):
        from testbench.t_radio_bodies import marked_loss
        ddc, seq, t = [], 1, 0.0
        gaps = dict(skips)
        for k in range(n):
            t = round(t + 0.00124, 5)
            for at in [a for a in gaps if t >= a]:
                seq += gaps.pop(at)
            ddc.append((t, seq))
            seq += 1
        status = [(round(0.05 * k, 3), 0) for k in range(40)] + [(m, 1) for m in marks]
        s0 = {"rx_lost": 10, "rx_late": 4}
        s1 = None if dl is None else {"rx_lost": 10 + dl, "rx_late": 4 + dt}
        return {name.split(" (")[0]: (ok, d) for name, ok, d in marked_loss(ddc, sorted(status), s0, s1, want, share,
                                                                             session_end=end)}

    def test_marked_and_counted_passes(self):
        r = self.run_()
        self.assertTrue(all(ok for ok, _ in r.values()), r)

    def test_a_skip_without_the_bit_fails(self):
        r = self.run_(marks=(1.5,))
        self.assertFalse(r["every sequence skip with byte 30 bit 0 in a status packet near it"][0])

    COUNTED = "the skips counted: rx_lost by exactly the packets skipped"

    def test_a_counter_that_does_not_rise_fails(self):
        self.assertFalse(self.run_(dl=2)[self.COUNTED][0])
        self.assertFalse(self.run_(dl=None)[self.COUNTED][0], "GET_STATS not read: not shown")

    def test_rx_late_not_required(self):
        """spec 617728e1: a send-side loss raises rx_lost alone; rx_late is shown, not judged."""
        ok, detail = self.run_(dt=0)[self.COUNTED]
        self.assertTrue(ok, detail)
        self.assertIn("rx_late +0 (a late service's share, not judged", detail)

    def test_no_skip_no_counter_rise(self):
        r = self.run_(skips=(), marks=(), dl=0, dt=0)
        self.assertTrue(all(ok for ok, _ in r.values()), r)
        r = self.run_(skips=(), marks=(), dl=1, dt=0)
        self.assertFalse(r["no counter rise without a skip"][0])

    def test_the_share(self):
        r = self.run_(skips=((1.0, 400),), dl=400, dt=5, n=1213, want=1613)
        k = next(k for k in r if k.startswith("the loss within"))
        self.assertFalse(r[k][0], r[k])
        r2 = self.run_(skips=((1.0, 400),), dl=400, dt=5, n=1213, share=0.30)
        self.assertTrue(r2[next(k for k in r2 if k.startswith("the loss within"))][0])

    def test_rates_split_at_96(self):
        from testbench import t_radio_bodies as R
        self.assertEqual((R.LOSS_FREE_MAX, R.LOSS_SHARE), (96, 0.18))
        import inspect
        src = inspect.getsource(R.b6_09_body)
        self.assertIn("if rate <= LOSS_FREE_MAX:", src)
        self.assertIn("marked_loss(ddc, st, s0, s1, n_want if seq_span(got) >= n_want else None,", src)


class ImageNote3586205e(unittest.TestCase):
    """spec 3586205e: the 18 % share and 96 ksps without loss from fw/v2-m1 eec20e76 on: the scope and the image noted."""

    def ctx(self, kind="emulator", emulator=None):
        from testbench import core
        return core.Ctx({"kind": kind, "radio": {"ip": "x"}, "fixtures": [], **({"emulator": emulator} if emulator else {})})

    def test_noted_once_with_the_image(self):
        from testbench.t_radio_bodies import loss_share
        c = self.ctx(emulator={"image": "fw/v2-m1 eec20e76"})
        self.assertEqual((loss_share(c), loss_share(c)), (0.18, 0.18))
        self.assertEqual(len(c.notes), 1)
        self.assertIn("this run's image: fw/v2-m1 eec20e76", c.notes[0])
        self.assertIn("8b798c0d the share reaches 24 %", c.notes[0])

    def test_no_image_named(self):
        from testbench.t_radio_bodies import loss_share
        c = self.ctx()
        loss_share(c)
        self.assertIn("not named by the endpoint (emulator.image)", c.notes[0])

    def test_model_and_radio_no_note(self):
        from testbench.t_radio_bodies import loss_share
        m, r = self.ctx("refmodel"), self.ctx("radio")
        self.assertEqual((loss_share(m), loss_share(r)), (0.18, None))
        self.assertEqual((m.notes, r.notes), ([], []))


class B6_09Stats(unittest.TestCase):
    """fw-m4 (count of dedd9601): GET_STATS before and after each sub-run of T-B6-09, its rx_lost and rx_late rises
    reported at 48 and 96 too, so a loss there can be told apart (late service, overrun, shed)."""

    def test_delta(self):
        from testbench.t_radio_bodies import stats_delta
        self.assertEqual(stats_delta({"rx_lost": 3, "rx_late": 1}, {"rx_lost": 5, "rx_late": 1}), "rx_lost +2, rx_late +0")
        self.assertEqual(stats_delta(None, {"rx_lost": 0}), "GET_STATS not read")
        self.assertEqual(stats_delta({"rx_lost": 0}, {"rx_lost": 1}), "rx_lost +1, rx_late not listed")

    def test_read_at_every_rate(self):
        import inspect
        from testbench import t_radio_bodies
        src = inspect.getsource(t_radio_bodies.b6_09_body)
        self.assertIn("s0 = stats_of(ctx)  # every rate", src)
        self.assertIn("stats_delta(s0, s1)", src)


class Bracketed(unittest.TestCase):
    """fw-m4, 25 Dec: the image's rx_lost equals the skips between its own GET_STATS answers (T-B10-56 625 for 625);
    the bench bracketed them by when it read its datagrams (633). The counters judged over the skips between the
    answers in the DDC0 stream; those at a bracket's edge shown, not judged."""

    def test_counted_skips_inside_and_edge(self):
        from testbench.t_0142 import counted_skips
        seqs = [1, 2, 4, 5, 6, 9, 10, 11, 15, 16, 18]  # skips after indices 1, 4, 7, 9 (into 2, 5, 8, 10)
        ddc = [(0.01 * i, q) for i, q in enumerate(seqs)]
        inside, edge = counted_skips(ddc, (1, 3), (8, 9))
        self.assertEqual([n for _, n in inside], [2], "4 to 5 and 6 to 9: only 6 to 9 lies wholly between")
        self.assertEqual([n for _, n in edge], [1, 3], "2 to 4 at s0's edge, 11 to 15 at s1's")
        self.assertEqual(counted_skips(ddc, (1, 3), (8, 9), exclude=(5,))[0], [], "a planned pause left out")

    def test_marked_loss_judges_the_skips_between_the_answers(self):
        from testbench.t_radio_bodies import marked_loss
        seqs = [1, 3, 4, 5, 8, 9, 10, 11, 13]
        ddc = [(0.01 * i, q) for i, q in enumerate(seqs)]
        st = [(0.01 * i, 1) for i in range(len(seqs))]
        s0 = {"rx_lost": 0, "rx_late": 0}
        r = {n.split(" (")[0]: (ok, d) for n, ok, d in
             marked_loss(ddc, st, s0, {"rx_lost": 2, "rx_late": 0}, 9, None, [(0, 2), (7, 8)])}
        ok, d = r["the skips counted: rx_lost by exactly the packets skipped"]
        self.assertTrue(ok, d)
        self.assertIn("2 packets skipped between the two GET_STATS answers (and 2 in 2 skips at their edges", d)
        self.assertIn("; the brackets 2 and 1 packets wide", d, "gate 295 N1")
        r = {n.split(" (")[0]: ok for n, ok, d in marked_loss(ddc, st, s0, {"rx_lost": 2, "rx_late": 0}, 9, None)}
        self.assertFalse(r["the skips counted: rx_lost by exactly the packets skipped"], "unbracketed: all 4 counted")

    def test_exactly_with_the_edge_in_either_window(self):
        """spec db509927: rx_lost rises by exactly the packets skipped in the window; an edge skip may count in it or
        in the next; one packet more or less fails."""
        from testbench.t_radio_bodies import judge_marks
        inside, edge = [(0.2, 5), (0.3, 2)], [(0.1, 3), (0.9, 1)]
        st = [(t, 1) for t in (0.1, 0.2, 0.3, 0.9)]

        def ok(dl):
            out = judge_marks(inside + edge, 100, st, {"rx_lost": 0, "rx_late": 0}, {"rx_lost": dl, "rx_late": 0},
                              counted=inside, edge=edge)
            return next(k for n, k, _ in out if n.startswith("the skips counted"))
        self.assertEqual([d for d in range(0, 14) if ok(d)], [7, 8, 10, 11], "7 plus none, 1, 3 or both edges")

    def test_edge_only_is_no_rise_without_a_skip(self):
        from testbench.t_radio_bodies import judge_marks
        out = judge_marks([(0.1, 3)], 10, [(0.1, 1)], {"rx_lost": 0, "rx_late": 0}, {"rx_lost": 3, "rx_late": 0},
                          counted=[], edge=[(0.1, 3)])
        self.assertTrue(all(ok for _, ok, _ in out), out)

    def test_bracketed_stats_drains_around_the_answer(self):
        from unittest import mock
        from testbench import core, t_0142 as Z
        w = mock.MagicMock()
        w.ddc0, w.brackets = [(0, 1)] * 5, []
        order = []
        w.drain.side_effect = lambda: (order.append("drain"), w.ddc0.extend([(0, 2)] * 3))

        def stats(c_):
            order.append("stats")
            return {"rx_lost": 1}
        with mock.patch.object(Z, "stats_now", stats):
            s = Z.bracketed_stats(core.Ctx({"kind": "emulator", "radio": {"ip": "x"}}), w)
        self.assertEqual((s, order, w.brackets), ({"rx_lost": 1}, ["drain", "stats", "drain"], [(8, 11)]))


class B6_09Armed(unittest.TestCase):
    """Spec 7a312051: beside the owner's DUC stream an unkeyed sub-run armed (each rate set before the arm, a session
    per rate, none changed while armed), judged as the others; a part where the build does not accept the arm."""

    def run_b6_09(self, blocked=False):
        from testbench import core, t_radio_bodies as R
        c = core.Ctx({"kind": "model", "radio": {"ip": "x"}, "fixtures": []})
        calls = []

        def armed(ctx_, h, rate, label):
            calls.append(("armed", rate))
            if blocked:
                raise core.Blocked("TX locked")
            return mock.MagicMock()

        def feed(ctx_, h, amp):
            calls.append(("feed",))
            return R.nullcontext()
        from testbench.p2 import PORT_DDC0
        alive = lambda h, secs, port=None, stamps=None: [(PORT_DDC0, n.to_bytes(4, "big"), 0.0) for n in range(1, 2000)]
        H = mock.MagicMock()
        H.return_value.__enter__.return_value.recv_ready.return_value = []
        with mock.patch.object(R, "Host", H), \
                mock.patch.object(R, "offered_rates", lambda c_, h, rec=None: [48, 96]), \
                mock.patch("testbench.p2.need_record", lambda c_, h: {0xCF: 0}), \
                mock.patch.object(R, "ddc_session", lambda c_, h, rate: calls.append(("plain", rate))), \
                mock.patch.object(R, "armed_at", armed), \
                mock.patch.object(R, "disarm_before_stop", lambda c_, h, label: calls.append(("disarm", label))), \
                mock.patch("testbench.t_m3_caps.iq_feed", feed), \
                mock.patch.object(R, "alive", alive), \
                mock.patch.object(R, "stats_of", lambda c_: {"rx_lost": 0, "rx_late": 0}), \
                mock.patch.object(R, "loss_share", lambda c_: None):
            R.t_b6_09(c)
        return c, calls

    def test_three_sub_runs_the_armed_one_per_rate(self):
        c, calls = self.run_b6_09()
        self.assertEqual([x for x in calls if x[0] == "armed"], [("armed", 48), ("armed", 96)])
        disarms = [x[1] for x in calls if x[0] == "disarm"]
        self.assertEqual(disarms, ["48 ksps, armed and unkeyed beside the owner's DUC stream",
                                   "96 ksps, armed and unkeyed beside the owner's DUC stream"])
        k = [i for i, x in enumerate(calls) if x[0] in ("armed", "disarm")]
        self.assertEqual([calls[i][0] for i in k], ["armed", "disarm"] * 2, "each armed session disarmed before the next")
        self.assertEqual([x for x in calls if x[0] == "plain"], [("plain", 48), ("plain", 96)] * 2)
        self.assertEqual(sum(1 for x in calls if x[0] == "feed"), 4, "beside: not armed and armed")
        names = [k["name"] for k in c.checks]
        self.assertTrue(any(n.startswith("48 ksps, armed and unkeyed beside the owner's DUC stream: 2 s without loss")
                            for n in names), names)
        self.assertFalse([p for p in c.parts if "arm" in p], c.parts)

    def test_a_build_that_does_not_arm_is_a_part(self):
        c, calls = self.run_b6_09(blocked=True)
        self.assertEqual([x for x in calls if x[0] == "armed"], [("armed", 48)], "given up at the first rate")
        self.assertTrue(any("needs a build that accepts the arm" in p for p in c.parts), c.parts)
        self.assertFalse(any("armed and unkeyed" in k["name"] for k in c.checks))


class SessionEndE8b0eaed(MarkedLoss0149):
    """spec e8b0eaed (B11.7): a skip after its session's last status packet is counted, not marked: set apart from the
    bit's rule as information (emu's 08e38ede timed T-B10-55: skip 4585 about 7 ms before the bench's Stop)."""

    BIT = "every sequence skip with byte 30 bit 0 in a status packet near it"

    APART = ("apart", "net.log: the last status packet sent to port 50000 (1950000 us) is the last received")

    def test_a_skip_after_the_last_status_set_apart(self):
        r = self.run_(skips=((1.97, 1),), marks=(), dl=1, dt=1, end=self.APART)  # the last status at 1.95 s
        self.assertTrue(r[self.BIT][0], r)
        self.assertIn("1 after the session's last status packet set apart", r[self.BIT][1])
        self.assertIn("the last status packet in the list at 1.95 s", r["information"][1])
        self.assertIn("source: net.log", r["information"][1])
        self.assertTrue(all(ok for ok, _ in r.values()), r)

    def test_it_still_counts(self):  # rx_lost by exactly the packets skipped, the tail skip included
        r = self.run_(skips=((1.97, 1),), marks=(), dl=0, dt=0, end=self.APART)
        self.assertFalse(r["no counter rise without a skip"][0] if "no counter rise without a skip" in r
                         else r[self.COUNTED][0], r)

    def test_a_skip_before_the_last_status_keeps_the_rule(self):
        r = self.run_(skips=((1.80, 1),), marks=(), dl=1, dt=1, end=self.APART)
        self.assertFalse(r[self.BIT][0], r)

    def test_neither_complete_a_part(self):  # gate 479 N1: the list ends at the bench's last read
        r = self.run_(skips=((1.97, 1),), marks=(), dl=1, dt=1, end=("part", "no net.log"))
        self.assertTrue(r[self.BIT][0], r)
        part = [v for k, v in r.items() if k.startswith("skips after the bench's last status packet read")]
        self.assertTrue(part and part[0][0] is None and "source: no net.log" in part[0][1], r)

    def test_no_reading_keeps_the_rule(self):
        r = self.run_(skips=((1.97, 1),), marks=(), dl=1, dt=1)
        self.assertFalse(r[self.BIT][0], r)


class SessionTail479(unittest.TestCase):
    """gate 479 N1: session_tail from net.log on the emulator; the model's own list; neither: a part."""

    def ctx(self, kind="emulator", fixtures=("net.log",)):
        from testbench import core
        return core.Ctx({"kind": kind, "radio": {"ip": "x"}, "fixtures": list(fixtures)})

    def ent(self, t, head):
        return {"dir": "from_radio", "radio_port": 1025, "peer": "10.0.0.1:50000", "t_us": t, "head": head.hex()}

    def test_the_model(self):
        from testbench import t_radio_bodies as R
        with mock.patch("testbench.core.is_model", lambda e: True):
            self.assertEqual(R.session_tail(self.ctx("model"), 50000, [])[0], "apart")

    def test_net_log_last_received(self):
        from testbench import t_radio_bodies as R
        heads = [bytes([0, 0, 0, k]) + bytes(12) for k in (1, 2)]
        es = [self.ent(100, heads[0]), self.ent(150, heads[1])]
        with mock.patch("testbench.core.is_model", lambda e: False), \
                mock.patch("testbench.t_a2.netlog_read", lambda c: es):
            m, src = R.session_tail(self.ctx(), 50000, heads)
        self.assertEqual(m, "apart")
        self.assertIn("(150 us) is the last received", src)

    def test_net_log_more_sent_a_part(self):
        from testbench import t_radio_bodies as R
        heads = [bytes([0, 0, 0, k]) + bytes(12) for k in (1, 2, 3)]
        es = [self.ent(100, heads[0]), self.ent(150, heads[1]), self.ent(200, heads[2])]
        with mock.patch("testbench.core.is_model", lambda e: False), \
                mock.patch("testbench.t_a2.netlog_read", lambda c: es):
            m, src = R.session_tail(self.ctx(), 50000, heads[:2])
        self.assertEqual(m, "part")
        self.assertIn("1 status packets sent to port 50000 after the last received", src)

    def test_no_net_log_a_part(self):
        from testbench import t_radio_bodies as R
        with mock.patch("testbench.core.is_model", lambda e: False):
            self.assertEqual(R.session_tail(self.ctx(fixtures=()), 50000, [b"x"])[0], "part")


if __name__ == "__main__":
    unittest.main()
