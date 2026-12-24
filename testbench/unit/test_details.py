"""The judging parts of t_details and the uptime rule of T-B5-22 (0073, 0074). No network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest

from testbench import t_details, t_flash
from testbench.core import Ctx, Skip
from testbench.t_details import COUNTERS, GAP_CASES, due_during, gaps, judge_counters, judge_pages, other_address, renewals


def stats(names, own=()):
    return b"".join(bytes([len(n)]) + n.encode() + (0).to_bytes(8, "big") for n in [*names, *own])


def failed(names, own=()):
    ctx = Ctx({})
    judge_counters(ctx, stats(names, own))
    return [c["name"] for c in ctx.checks if not c["ok"]]


class Counters(unittest.TestCase):
    def test_table_m_6(self):
        self.assertEqual(len(COUNTERS), 48)  # 0080, 0130
        self.assertEqual(COUNTERS[COUNTERS.index("duc_fifo_drop") + 1:][:2], ["rx_lost", "rx_late"])  # 0130
        self.assertEqual(COUNTERS[3], "mg_auth_required")
        self.assertEqual(failed(COUNTERS), [])
        self.assertEqual(failed(COUNTERS, ["net_busy_max_us"]), [])

    def test_faults(self):
        self.assertTrue(failed(COUNTERS[:-1]))  # one left out
        self.assertTrue(failed(["own"] + COUNTERS))  # an own one first
        self.assertTrue(failed(COUNTERS[1:] + COUNTERS[:1]))  # another order
        # an own entry after Table M-6 is the firmware's: not judged (Table M-1, spec c36e5d0)
        self.assertEqual(failed(COUNTERS, ["a_name_of_more_than_16"]), [])
        self.assertTrue(failed(COUNTERS, ["hp_rx"]))  # twice
        self.assertTrue(failed(COUNTERS, [f"own_counter_{i:03}" for i in range(30)]))  # more than 1400 bytes


class Pages(unittest.TestCase):
    E = [(1, 1, "x")]

    def test_pages(self):
        self.assertTrue(judge_pages([(2, self.E), (2, self.E), (0, self.E), (0, [])])[0])
        self.assertTrue(judge_pages([(0, self.E), (0, [])])[0])
        for bad in ([(0, self.E), (0, self.E), (0, [])],  # never set
                    [(2, self.E), (2, self.E), (0, [])],  # set on the last
                    [(2, self.E), (0, self.E), (2, [])],  # set on the empty page
                    [(2, self.E), (0, self.E), (0, self.E), (0, [])]):
            self.assertFalse(judge_pages(bad)[0], bad)


class Due(unittest.TestCase):
    def test_shown_and_kept(self):
        self.assertEqual(due_during(1_000, 5_000, 90_000, 3_000)[:2], (True, True))
        self.assertEqual(due_during(1_000, 5_000, 250_000, 3_000)[:2], (True, False))  # later than 100 ms
        self.assertEqual(due_during(1_000, 5_000, 4_000, 3_000)[:2], (True, False))  # before the reply
        self.assertFalse(due_during(1_000, 5_000, 90_000, 6_000)[0])  # due after the reply
        self.assertFalse(due_during(4_000, 5_000, 90_000, 3_000)[0])  # due before the request
        self.assertFalse(due_during(1_000, None, 90_000, 3_000)[0])


class Over60(unittest.TestCase):
    """over_60 (T-A1-15) on a simulated session: the idle time pauses, or runs on, during A's own request."""

    def run_it(self, wait=57, work=6.4, paused=True, status=0, slow=0.0):
        sim = dict(t=0.0, idle=None)  # idle: the time from which the session's idle time counts

        class Ck:
            now = lambda self: sim["t"]

            def wait(self, s):
                sim["t"] += s

        class C:
            why = ""

            def __init__(self, name):
                self.name = name

            def authed(self, cmd, s, p):
                sim["t"] += 0.1
                if self.name == "b":
                    return dict(status=35 if sim["t"] - sim["idle"] < 60 else 0)
                sim["idle"] = sim["t"]
                return dict(status=48)

        def send(c, data, window=None, what=""):
            t = sim["t"] = sim["t"] + 0.1
            sim["t"] += work
            if paused:
                sim["idle"] = sim["t"]
            return dict(status=status)

        def signed(c, *a):
            sim["t"] += slow
            return b"x"
        saved = t_details.signed, t_details.send_retransmit
        t_details.signed, t_details.send_retransmit = signed, send
        ctx = Ctx({})
        try:
            t_details.over_60(ctx, Ck(), C("a"), C("b"), b"", b"", "x", wait, status, lambda: None, lambda st: True)
        finally:
            t_details.signed, t_details.send_retransmit = saved
        return [c["name"] for c in ctx.checks if not c["ok"]], len(ctx.parts)

    def test_pause(self):
        self.assertEqual(self.run_it(), ([], 0))
        self.assertEqual(len(self.run_it(paused=False)[0]), 1)  # B's write taken
        self.assertEqual(self.run_it(55, 8, status=55), ([], 0))

    def test_not_shown(self):
        self.assertEqual(self.run_it(50), ([], 1))  # the form that shows nothing
        self.assertEqual(self.run_it(slow=4.0), ([], 1))  # sent after the 60 s


class Gaps(unittest.TestCase):
    def test_cases(self):
        for port, seqs, want in GAP_CASES:
            self.assertEqual(gaps(port, list(seqs)), want, seqs)

    def test_rule(self):
        self.assertEqual(gaps(1029, [5, 5 + 2**31, 6]), 0)  # not newer: the newest stays 5
        self.assertEqual(gaps(1029, [5, 4 + 2**31]), 1)
        self.assertEqual(gaps(1027, [0xFFFFFFFF, 2]), 1)
        self.assertEqual(gaps(1029, [0xFFFFFFFF, 1]), 1)


class Uptime(unittest.TestCase):
    def judge(self, behind, n, width=20.0):
        ctx = Ctx({})
        t_flash.judge_uptime(ctx, "x", (0.0, 1000, width), (10_000.0, 11_000 - behind, 10_000.0 + width), n)
        return ctx.checks[0]["ok"]

    def test_lost_time(self):
        self.assertTrue(self.judge(0, 5))
        self.assertTrue(self.judge(5, 5))
        self.assertTrue(self.judge(20, 5))  # within what the two samples leave open
        self.assertFalse(self.judge(40, 5))
        self.assertFalse(self.judge(4000, 1400))  # one erase not counted over a whole sector of writes
        self.assertTrue(self.judge(1400, 1400))

    def test_no_sample(self):
        ctx = Ctx({})
        t_flash.judge_uptime(ctx, "x", None, (0, 0, 0), 5)
        self.assertEqual((ctx.checks, len(ctx.parts)), ([], 1))


class NearCompaction(unittest.TestCase):
    """A store that appends records of 96 bytes: left writes fit, the next needs a compaction."""

    def run_it(self, used, left, status=0):
        lo, hi = 0x080C0000, 0x08100000
        log, radio = [], dict(at=lo + used, n=0)

        def set_plain(u, v, window=None):
            radio["n"] += 1
            log.append(dict(op="program", address=radio["at"], len=96))
            radio["at"] += 96
            return dict(status=status)
        saved = {k: getattr(t_flash, k) for k in ("flog", "flog_start", "set_plain")}
        t_flash.flog, t_flash.flog_start, t_flash.set_plain = (lambda c, first=0: log[first:]), (lambda c: None), set_plain
        ctx = Ctx({})
        try:
            v = t_flash.near_compaction(ctx, None, lo, hi, 200_000, left)
        finally:
            for k, f in saved.items():
                setattr(t_flash, k, f)
        end = lo + 131072 if used < 131072 else hi
        return v, (end - radio["at"]) // 96, radio["n"], ctx

    def test_room_left(self):
        for used in (0, 5000, 130_000, 140_000):
            v, room, n, _ = self.run_it(used, 1)
            self.assertEqual((room, v), (1, 200_000 + n), used)
        self.assertEqual(self.run_it(1000, 60)[1], 60)

    def test_refused(self):
        v, _, _, ctx = self.run_it(0, 1, status=55)
        self.assertIsNone(v)
        self.assertIn("answered 55", ctx.__dict__["_near"])


class Addresses(unittest.TestCase):
    def test_other_address(self):
        ep = dict(hosts=[dict(ip="192.168.73.11"), dict(ip="192.168.73.12")])
        self.assertEqual(other_address(ep, "192.168.73.10", "255.255.255.0"), bytes([192, 168, 73, 13]))
        self.assertEqual(other_address(dict(hosts=[]), "127.0.0.1", "255.0.0.0"), bytes([127, 0, 0, 2]))
        with self.assertRaises(Skip):
            other_address(dict(hosts=[]), "192.168.73.10", "255.255.255.255")

    def test_renewals(self):
        ip = "192.168.73.10"
        log = [dict(type="DHCPREQUEST", src="0.0.0.0:68", t_us=1), dict(type="DHCPREQUEST", src=ip + ":68", t_us=9),
               dict(type="DHCPACK", src="192.168.73.1:67", t_us=10), dict(type="REQUEST", src=ip, t_us=5)]
        self.assertEqual(renewals(log, ip), [5, 9])


class FaultRecord(unittest.TestCase):
    """T-A3-62 with cpu.fault: the fault line of A3.6 and the mode of the record."""

    def test_fault_line(self):
        from testbench.t_details import fault_line_ok
        for ok in ("restart: processor fault usage", "restart: processor fault hard at 0x08021234", "restart: processor fault other"):
            self.assertTrue(fault_line_ok(ok), ok)
        for bad in ("restart: processor fault", "restart: processor fault undefined", "restart: stop 1", None, "restart: restart"):
            self.assertFalse(fault_line_ok(bad), bad)

    def test_mode(self):
        from testbench.t_details import in_mode
        self.assertTrue(in_mode({"ipsr": 0}, "thread"))
        self.assertFalse(in_mode({"IPSR": "0x2f"}, "thread"))
        self.assertTrue(in_mode({"ipsr": 47}, "handler"))
        self.assertFalse(in_mode({"ipsr": 0}, "handler"))
        self.assertIsNone(in_mode({}, "handler"))
        self.assertTrue(in_mode({"entry": {"ipsr": 3}}, "handler"))

    def test_entry_time(self):
        from testbench.t_details import entry_t_us
        self.assertEqual(entry_t_us({"entry": {"t_us": 12345}, "injected": {"t_us": 12300}}), 12345)
        self.assertIsNone(entry_t_us({"injected": {"t_us": 1}}))


class C3Rewrite(unittest.TestCase):
    """T-A1-15's flash-work parts need a store erase: a C-3 write of the TX time as it is (0072)."""

    def test_payload(self):
        from testbench.t_details import c3_rewrite
        tx = (250_000).to_bytes(4, "big")
        self.assertEqual(c3_rewrite({7: tx, 11: b""}), bytes([7, 4]) + tx)
        self.assertIsNone(c3_rewrite({11: b""}))
        self.assertIsNone(c3_rewrite({7: b"\x01"}))


class FaultmaskAtRaise(unittest.TestCase):
    """T-A3-62's reading of cpu.fault (emu 8388c09): injected.faultmask says FAULTMASK at the raise."""

    def test_a_wait_then_a_clean_raise_is_judged(self):
        from testbench.t_details import faultmask_at_raise
        lockup, notes = faultmask_at_raise({"state": "entered", "injected": {"faultmask": 0},
                                            "held_by_faultmask_set": 12, "waited_for_faultmask_us": 340})
        self.assertFalse(lockup)
        self.assertTrue(any("340 us" in n and "12 samples" in n for n in notes))

    def test_faultmask_1_at_the_raise_is_the_lockup_case(self):
        from testbench.t_details import faultmask_at_raise
        self.assertTrue(faultmask_at_raise({"state": "lockup", "injected": {"faultmask": 1}})[0])
        self.assertTrue(faultmask_at_raise({"state": "lockup", "injected": {"FAULTMASK": "1"}})[0])

    def test_no_wait_is_judged_without_a_note(self):
        from testbench.t_details import faultmask_at_raise
        self.assertEqual(faultmask_at_raise({"state": "injected", "injected": {"faultmask": 0},
                                             "held_by_faultmask_set": 0, "waited_for_faultmask_us": 0}), (False, []))

    def test_no_injected_faultmask_is_taken_as_0_and_noted(self):
        from testbench.t_details import faultmask_at_raise
        lockup, notes = faultmask_at_raise({"state": "entered"})
        self.assertFalse(lockup)
        self.assertIn("no injected.faultmask", notes[0])


class RenewalSeen(unittest.TestCase):
    """PLAN 25, T-A1-98: a renewal is a REQUEST from the lease, by its source or by ciaddr (RFC 2131 4.3.2), of this
    boot only; the lease's address comes from this boot's DHCPACK."""

    def test_by_ciaddr_too(self):
        from testbench.t_details import renewals
        ip = "192.168.73.10"
        log = [dict(type="DHCPREQUEST", src="0.0.0.0:68", ciaddr="0.0.0.0", t_us=1),
               dict(type="DHCPREQUEST", src="02:00:00:00:72:50", ciaddr=ip, t_us=8_000_000),
               dict(type="DHCPREQUEST", src=ip + ":68", ciaddr=ip, t_us=16_000_000),
               dict(type="DHCPREQUEST", ciaddr=ip, t_us=17_000_000, t_us_approx=True)]
        self.assertEqual(renewals(log, ip), [8_000_000, 16_000_000])
        self.assertEqual(renewals(log, ""), [])

    def test_the_lease_and_this_boot(self):
        from testbench.t_details import dhcp_digest, leased, this_boot
        old = [dict(type="DHCPACK", yiaddr="192.168.73.20", t_us=50_000_000)]
        new = [dict(type="DHCPDISCOVER", src="0.0.0.0:68", t_us=1), dict(type="DHCPACK", yiaddr="192.168.73.10", t_us=3)]
        self.assertEqual(leased(this_boot(old + new, 1)), "192.168.73.10")
        self.assertEqual(this_boot(new, 5), new, "a log that started again at the power cycle")
        self.assertIsNone(leased(old[:0]))
        self.assertIn("DHCPACK", dhcp_digest(new))
        self.assertEqual(dhcp_digest([]), "empty")


class WordFaultCases(unittest.TestCase):
    """T-A3-62 with cpu.fault on_write at the commanded-reset word (emu fa5f505a): the place from the store map's
    [kept_ram] reset_word; three arms (before, after the RESTART's write; after the boot stage's clear, next_boot)."""

    def run_cases(self, place):
        from contextlib import contextmanager
        from unittest import mock
        ctx = Ctx({"kind": "emulator", "fixtures": ["cpu.fault"]})
        arms, judged = [], []

        @contextmanager
        def updating(c, s):
            yield None

        def fixture(op, **a):
            arms.append((op, a))
            return {}
        with mock.patch.object(ctx, "fixture", fixture), mock.patch.object(t_details, "reset_word", lambda c: place), \
                mock.patch("testbench.t_update.updating", updating), \
                mock.patch.object(t_details, "judge_after_fault", lambda c, label, mode, j, boot_stage=False:
                                  judged.append((label, mode, boot_stage))):
            t_details.word_fault_cases(ctx, b"s", None)
        return ctx, arms, judged

    def test_three_arms_at_the_word(self):
        ctx, arms, judged = self.run_cases((0x2401FFE0, 8))
        w = dict(address=0x2401FFE0, size=8, count=1)
        self.assertEqual(arms, [("cpu.fault", {"on_write": dict(w, when="before")}),
                                ("cpu.fault", {"on_write": dict(w, when="after")}),
                                ("cpu.fault", {"on_write": dict(w, when="after"), "next_boot": True})])
        self.assertEqual([(m, b) for _, m, b in judged], [(None, False), (None, False), (None, True)])

    def test_no_place_no_arm(self):
        ctx, arms, judged = self.run_cases(None)
        self.assertEqual((arms, judged), ([], []))

    def test_reset_word_from_the_map(self):
        from unittest import mock
        ctx = Ctx({})
        smap = mock.Mock()
        smap.m = {"kept_ram": {"reset_word": "0x2401FFE0", "reset_word_size": "8"}}
        with mock.patch("testbench.storemap.from_fixture", lambda c: smap):
            self.assertEqual(t_details.reset_word(ctx), (0x2401FFE0, 8))
        smap.m = {}
        with mock.patch("testbench.storemap.from_fixture", lambda c: smap):
            self.assertIsNone(t_details.reset_word(ctx))
        self.assertTrue(any("[kept_ram] reset_word" in p for p in ctx.parts))


class CutCases(unittest.TestCase):
    """T-A3-62 with ram.cut ending in a software reset (emu, 8 Dec; fw-m2's review of e499b1d): a probe counts the
    word's stores; a cut after each store of the write and of the clear, and instead of each store of the write;
    judged per T-A3-62 (judge, the software cause, start evidence); a part until the arm echoes reset "software"."""

    def test_plan_one_store_each(self):
        plan = t_details.cut_plan([{"n": 1, "t_us": 100}, {"n": 2, "t_us": 50_000}])
        self.assertEqual([p[:3] for p in plan], [(1, False, False), (1, True, True), (2, False, True)])

    def test_plan_a_write_in_two_stores(self):
        # F3: two 32-bit stores of the word: only the second made gives a whole word
        plan = t_details.cut_plan([{"n": 1, "t_us": 100}, {"n": 2, "t_us": 101}, {"n": 3, "t_us": 40_000}])
        self.assertEqual([p[:3] for p in plan],
                         [(1, False, True), (1, True, True), (2, False, False), (2, True, True), (3, False, True)])

    def run_cases(self, echo, stores=None, fired=True, place=(0x2401FFE0, 8)):
        from unittest import mock
        ctx = Ctx({"kind": "emulator", "fixtures": ["ram.cut"]})
        calls, judged, evidence, restarts = [], [], [], []

        def fixture(op, **a):
            calls.append(a)
            if a.get("read"):
                if len(restarts) == 1:
                    return {"state": "armed", "stores": stores or []}
                return {"state": "fired" if fired else "armed", "fired_at_us": 5 if fired else None}
            if a.get("clear"):
                return {}
            return echo
        with mock.patch.object(ctx, "fixture", fixture), mock.patch.object(t_details, "reset_word", lambda c: place), \
                mock.patch.object(t_details, "restart_through", lambda c, s, label: restarts.append(label)), \
                mock.patch.object(t_details, "software_cause", lambda c, label: evidence.append(("cause", label))), \
                mock.patch.object(t_details, "start_evidence", lambda c, label: evidence.append(("start", label))):
            t_details.cut_cases(ctx, b"s", lambda label, want: judged.append(want))
        return ctx, calls, judged, evidence, restarts

    def test_a_part_until_the_software_reset_is_offered(self):
        ctx, calls, judged, _, restarts = self.run_cases({"state": "armed"})
        self.assertEqual((judged, restarts), ([], []))
        self.assertTrue(any(c.get("clear") for c in calls))
        self.assertTrue(any("software reset" in p for p in ctx.parts), ctx.parts)

    def test_each_store_cut_and_judged_in_full(self):
        stores = [{"n": 1, "t_us": 100}, {"n": 2, "t_us": 60_000}]
        ctx, calls, judged, evidence, restarts = self.run_cases({"reset": "software", "state": "armed"}, stores)
        self.assertEqual(judged, [False, True, True])
        self.assertEqual(len(restarts), 4)  # the probe and three cuts
        arms = [c for c in calls if "after_writes" in c]
        self.assertEqual([(c["after_writes"], c["drop"], c["reset"]) for c in arms],
                         [(1000, False, "software"), (1, False, "software"), (1, True, "software"), (2, False, "software")])
        self.assertEqual([k for k, _ in evidence], ["cause", "start"] * 3)
        self.assertEqual(sum(1 for c in calls if c.get("clear")), 4)

    def test_not_fired_is_a_part(self):
        stores = [{"n": 1, "t_us": 100}, {"n": 2, "t_us": 60_000}]
        ctx, _, judged, _, _ = self.run_cases({"reset": "software"}, stores, fired=False)
        self.assertEqual((judged, len(ctx.parts)), ([], 3))

    def test_no_place_no_cut(self):
        ctx, calls, _, _, _ = self.run_cases({"reset": "software"}, place=None)
        self.assertEqual(calls, [])


class B1104Fifo(unittest.TestCase):
    """emu's count 3683aa56: T-B11-04 called duc.fifo with no action on the emulator, which refuses it."""

    def test_the_model_s_duc_fifo_only(self):
        from testbench import core, t_details as D
        for kind, want in (("refmodel", True), ("emulator", False)):
            c = core.Ctx({"kind": kind, "radio": {"ip": "x"}, "fixtures": ["duc.fifo"]})
            self.assertEqual(D.fifo_counts(c), want, kind)
        c = core.Ctx({"kind": "refmodel", "radio": {"ip": "x"}, "fixtures": []})
        self.assertFalse(D.fifo_counts(c))


if __name__ == "__main__":
    unittest.main()
