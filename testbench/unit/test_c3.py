"""The C-3 writes of T-A1-86 (0072) against a fake store: one erase for a C-3 write, the cuts at
each word of a mixed write, the cuts during a C-1 compaction's erase, and the cut (at_power_on) in
the start's erase of what a write cut before its commit word left. No network.

MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST.
"""
import struct
import unittest
from unittest import mock
from contextlib import contextmanager

from testbench import t_flash
from testbench.core import Ctx

STORE, N, BUILT_IN = 0x080C0000, 6, 300_000  # N words per generation, the last the commit word


class C3Radio:
    def __init__(self, broken=None, words=False):
        self.tx, self.gw, self.broken = 250_000, bytes(4), broken
        self.words = words  # emu 65190cd1: a program_word entry before each word's program entry, both 'cut' at a cut
        self.log, self.cut, self.addr, self.appended, self.stale = [], None, STORE, 0, False
        self.pon, self.left = None, None  # a cut armed for the next power-on; what a cut write left
        self.mute, self.muted, self.cycles = 0, False, 0  # C-1 writes left unanswered (broken "c1-mute")
        # "ones-word" (ek24, 14 Dec): word N - 1 of a C-3 generation programs all ones (unset band limits and padding),
        # so a cut there tears nothing and the start check has nothing to erase
        self.ones = {N - 1} if broken == "ones-word" else set()
        self.ones_addr, self.dumps = set(), 0

    def fixture(self, op, **a):
        if op == "flash.log":
            if a.get("action") == "start":
                self.log = []
                return None
            return dict(count=len(self.log), dropped=0, entries=self.log[a.get("from", 0):])
        if op == "power.cycle":
            self.cycles += 1
            self.cut = self.pon = None  # an armed cut does not survive a power cycle
            return None
        if op == "flash.dump":
            self.dumps += 1
            return dict(hex=("ff" if a["address"] in self.ones_addr else "00") * a["len"])
        if op == "power.cut":
            if self.broken == "c1-mute" and a.get("during_erase") == 0.1 and not self.muted:
                self.mute, self.muted = 5, True  # every attempt of that case ends unanswered, no erase
            if a.get("at_power_on"):
                self.pon = a
            else:
                self.cut, self.n_left = a, a.get("after_flash_words")
            return None
        raise AssertionError(op)

    def program(self, n: int) -> int | None:
        """n words; the word the cut lands in (1-based), or None."""
        for i in range(1, n + 1):
            if self.cut and "after_flash_words" in self.cut:
                self.n_left -= 1
                if self.n_left == 0:
                    if self.words:
                        self.log.append(dict(op="program_word", address=self.addr, len=32, result="cut"))
                    e = dict(op="program", address=self.addr, len=32, result="cut", words_written=i - 1)
                    self.log.append(e)
                    self.cut = None
                    if i in self.ones:
                        self.ones_addr.add(t_flash.torn_address(e))
                    return i
            if self.words:
                self.log.append(dict(op="program_word", address=self.addr, len=32, result="ok"))
            self.log.append(dict(op="program", address=self.addr, len=32, result="ok"))
            self.addr += 32
        return None

    def erase(self) -> bool:
        e = dict(op="erase", address=self.addr - (self.addr - 0x0800_0000) % 0x20000, len=131072, result="ok")
        self.log.append(e)
        if self.cut and "during_erase" in self.cut:
            e["result"], e["fraction_done"] = "cut", self.cut["during_erase"]
            self.cut = None
            if self.broken == "erase-cut-built-in":
                self.tx = BUILT_IN
            return True
        return False

    def power_on(self):
        """After a cut: the start check erases what a write cut before its commit word left; a cut armed
        at_power_on cuts that erase, and the power-on after it erases the sector again."""
        while self.left is not None:
            if self.pon:
                self.cut, self.pon = self.pon, None
            if self.erase():
                if self.broken == "left-cut-stricter":
                    self.tx = min(self.tx, self.left)
                continue
            self.left = None

    def restart(self):
        """The start check erases the stale sector a CHANGE_SECRET left (A1.10)."""
        if self.stale:
            self.stale = False
            self.erase()

    def set_config(self, p: bytes):
        its, i = {}, 0
        while i < len(p):
            its[p[i]] = p[i + 2:i + 2 + p[i + 1]]
            i += 2 + p[i + 1]
        tx = struct.unpack(">I", its[7])[0] if 7 in its else None
        gw = its.get(4)
        if tx is not None and self.broken != "c3-appends":  # a C-3 write always compacts
            if self.erase():
                return None
            # "fewer-words": a build whose cut writes program two words fewer than the reference write (another
            # image's store layout), so a cut planned at the last two words does not fire
            n = N - 2 if self.broken == "fewer-words" and self.cut and "after_flash_words" in self.cut else N
            torn = self.program(n)
            if torn is None:
                self.tx, self.gw = tx, gw if gw is not None else self.gw
                return 0
            if torn < N and torn not in self.ones:  # the new generation left without its commit word
                self.left = tx
                self.power_on()
            if torn == N:  # the commit word cut: C-1 old, C-3 the stricter
                self.tx = max(self.tx, tx) if self.broken == "commit-looser" else min(self.tx, tx)
                if self.broken == "commit-c1-new" and gw is not None:
                    self.gw = gw
            return None
        if self.mute:
            self.mute -= 1
            return None
        self.appended += 1
        if self.appended % 5 == 0 and self.erase():  # a C-1 compaction
            return None
        if self.program(2) is not None:
            return None
        self.tx, self.gw = tx if tx is not None else self.tx, gw if gw is not None else self.gw
        return 0


class FakeU:
    def __init__(self, r):
        self.r, self.c = r, self

    def req(self, cmd, payload=b"", window=None):
        if cmd == "SET_CONFIG":
            st = self.r.set_config(payload)
            return None if st is None else dict(status=st, payload=b"")
        if cmd == "RESTART":
            self.r.restart()
            return None
        if cmd == "GET_CONFIG":
            return dict(status=0, payload=bytes([4, 4]) + self.r.gw + bytes([7, 4]) + struct.pack(">I", self.r.tx))
        return dict(status=0, payload=b"")

    def identify(self):
        return {25: bytes([2, 2, 4, 2, 6, 2])}


def run(broken=None, cycle=False, dump=False, words=False):
    r = C3Radio(broken, words)
    ctx = Ctx(dict(radio=dict(ip="10.0.0.5"), fixtures=["flash.log", "power.cut"] + (["power.cycle"] if cycle else [])
                   + (["flash.dump"] if dump else [])))
    ctx.fixture = r.fixture

    @contextmanager
    def mg(ctx_, s):
        yield FakeU(r)
    from testbench import t_store
    saved_change = t_store.change_secret

    def change(ctx_, u, new, window=16.0):
        r.stale = True
        return dict(status=0)
    t_store.change_secret = change
    saved = {k: getattr(t_flash, k) for k in ("mg", "wait_reachable", "lost_lines", "log_end")}
    t_flash.mg, t_flash.wait_reachable = mg, (lambda *a, **k: 0.0)
    t_flash.lost_lines, t_flash.log_end = (lambda ctx_, u, first: 0), (lambda u: 0)
    missing = []
    try:
        t_flash.c3_writes(ctx, b"s" * 32, missing)
    finally:
        for k, v in saved.items():
            setattr(t_flash, k, v)
        t_store.change_secret = saved_change
    ctx.radio = r
    return [c["name"] for c in ctx.checks if not c["ok"]], missing, ctx


class C3Writes(unittest.TestCase):
    def setUp(self):
        # 0104 (accepted 5 Dec): its compaction-log checks run on every target now. These cases judge the store,
        # not 0104's log (unit/test_flash_tests covers that): the log reads are stubbed (no compaction lines)
        from testbench import mgmt, t_flash
        for p in (mock.patch.object(t_flash, "compaction_cause", lambda *a, **k: None),
                  mock.patch.object(mgmt, "read_log", lambda *a, **k: [])):
            p.start()
            self.addCleanup(p.stop)

    def test_correct_store(self):
        bad, missing, ctx = run()
        self.assertEqual((bad, missing), ([], []))
        self.assertEqual(sum("cut at word" in c["name"] and "left" not in c["name"] for c in ctx.checks), N + 1)
        self.assertTrue(ctx.parts)
        self.assertEqual(sum("start check's erase cut" in c["name"] and "as before" in c["name"] for c in ctx.checks), 3)
        self.assertEqual(sum("left, cut at" in c["name"] and "as before" in c["name"] for c in ctx.checks), 6)
        self.assertFalse(any("waits for" in x for x in ctx.parts))

    def test_per_word_entries_as_without(self):
        """gate 281 F1 (emu 65190cd1): a program cut gives the cut word's program_word entry and the run's program
        entry, both 'cut'; the cut readers leave the word entries out, so every cut is placed as without them."""
        bad, missing, ctx = run(words=True)
        self.assertTrue(any(e["op"] == "program_word" and e["result"] == "cut" for e in ctx.radio.log))
        self.assertEqual((bad, missing), ([], []))
        self.assertEqual(sum("cut at word" in c["name"] and "left" not in c["name"] for c in ctx.checks), N + 1)
        self.assertEqual(sum("start check's erase cut" in c["name"] and "as before" in c["name"] for c in ctx.checks), 3)

    def test_unfired_cut_dropped(self):
        """A C-1 compaction cut that never fired is dropped by a power cycle, so it cannot cut the next
        case's own erase (the d290206 run: the start check's CHANGE_SECRET got 33)."""
        bad, missing, ctx = run("c1-mute", cycle=True)
        self.assertEqual(bad, [])
        self.assertEqual(len(missing), 1, missing)
        self.assertIn("at 0.1", missing[0])
        self.assertEqual(ctx.radio.cycles, 1)
        self.assertEqual(sum("start check's erase cut" in c["name"] and "as before" in c["name"] for c in ctx.checks), 3)

    def test_unfired_cut_without_power_cycle(self):
        bad, missing, ctx = run("c1-mute")
        self.assertEqual(bad, [])
        self.assertTrue(any("stays armed" in p for p in ctx.parts), ctx.parts)
        self.assertFalse(any("start check's erase cut" in c["name"] for c in ctx.checks))

    def test_unfired_word_cut_dropped(self):
        """A word cut planned past the words a write programs does not fire: it is dropped (a power cycle) before the
        next case, so it cannot cut a later case's or a later test's flash work (the trial of 1 Dec)."""
        bad, missing, ctx = run("fewer-words", cycle=True)
        word = [m for m in missing if m.startswith("a mixed SET_CONFIG")]
        self.assertEqual(len(word), 3, missing)  # words N-1 and N tightening, N loosening
        left = [m for m in missing if m.startswith("the start check's erase of what")]
        self.assertEqual(ctx.radio.cycles, len(word) + len(left), "every unfired cut dropped by a power cycle")
        self.assertIsNone(ctx.radio.cut, "no cut left armed")
        self.assertEqual(sum("erase at" in c["name"] and "as before" in c["name"] for c in ctx.checks), 3,
                         "the erase cuts of a C-1 compaction still run")

    def test_unfired_word_cut_without_power_cycle(self):
        """Without a way to drop it, the word cuts stop at the first unfired cut, and no later cut stage runs."""
        bad, missing, ctx = run("fewer-words")
        self.assertEqual(len([m for m in missing if m.startswith("a mixed SET_CONFIG")]), 1, missing)
        self.assertTrue(any("stays armed" in p for p in ctx.parts), ctx.parts)
        self.assertFalse(any("erase at" in c["name"] for c in ctx.checks))
        self.assertFalse(any("start check's erase cut" in c["name"] for c in ctx.checks))

    def test_a_setup_cut_on_an_all_ones_word_runs_again_a_word_earlier(self):
        # openg7250, 14 Dec, ek24: the setup cut at word 8 of 9 tore an all-ones word, so the start check erased
        # nothing and the armed erase cut never fired ('no flash.log entry of the planned cut')
        bad, missing, ctx = run("ones-word", cycle=True, dump=True)
        self.assertEqual(bad, [])
        self.assertEqual([m for m in missing if "left, cut at" in m], [], missing)
        self.assertEqual(sum("left, cut at" in c["name"] and "as before" in c["name"] for c in ctx.checks), 6)
        self.assertTrue(all(f"cut at word {N - 2} of {N}" in c["name"] for c in ctx.checks if "left, cut at" in c["name"]))
        again = [n for n in ctx.notes if "reads all ones" in n]
        self.assertEqual(len(again), 3, ctx.notes)
        self.assertIsNone(ctx.radio.pon, "the erase cut armed for the power-on dropped before the retry")

    def test_without_flash_dump_no_retry(self):
        bad, missing, ctx = run("ones-word", cycle=True)
        self.assertEqual(len([m for m in missing if "left, cut at" in m]), 3, missing)
        self.assertFalse(any("reads all ones" in n for n in ctx.notes))

    def test_a_tearing_setup_cut_runs_once(self):
        bad, missing, ctx = run(cycle=True, dump=True)
        self.assertEqual((bad, missing), ([], []))
        self.assertFalse(any("reads all ones" in n for n in ctx.notes))

    def test_broken_stores(self):
        for broken, seen in (("c3-appends", "one store erase"), ("commit-c1-new", "the C-1 item (gateway) old"),
                             ("commit-looser", "the stricter"), ("erase-cut-built-in", "the C-3 item as before"),
                             ("left-cut-stricter", "left, cut at 0.1: the C-3 item and the gateway as before")):
            bad, _, _ = run(broken)
            self.assertTrue(any(seen in b for b in bad), (broken, bad[:4]))



class CutPlaced(unittest.TestCase):
    """cut_placed: a cut found by its word count, or by its torn word being the k-th of the reference."""
    REF = [STORE + 32 * i for i in range(7)] + [STORE + 0x200]  # the commit word elsewhere

    def test_by_count(self):
        log = [dict(op="program", address=STORE, len=224, result="ok"),
               dict(op="program", address=STORE + 0x200, len=32, result="cut", words_written=0)]
        self.assertEqual(t_flash.cut_placed(log, 8, self.REF), (True, ""))

    def test_by_the_torn_word(self):
        # the count disagrees (one word logged elsewhere), the torn word is the reference's 8th
        log = [dict(op="program", address=STORE, len=192, result="ok"),
               dict(op="program", address=STORE + 0x200, len=32, result="cut", words_written=0, torn=hex(STORE + 0x200))]
        self.assertEqual(t_flash.cut_placed(log, 8, self.REF)[0], True)

    def test_a_cut_word_entry_left_out(self):
        # gate 281 F1: the cut word's program_word entry first, then the run's program entry, both 'cut'
        log = [dict(op="program", address=STORE, len=224, result="ok"),
               dict(op="program_word", address=STORE + 0x200, len=32, result="cut"),
               dict(op="program", address=STORE + 0x200, len=32, result="cut", words_written=0)]
        self.assertEqual(t_flash.cuts_of(log), [log[2]])
        self.assertIs(t_flash.cut_entry(log, "program"), log[2])
        self.assertEqual(t_flash.cut_placed(log, 8, self.REF), (True, ""))
        log[1] = dict(kind="program_word", op="program", address=STORE + 0x200, len=32, result="cut")
        self.assertIs(t_flash.cut_entry(log, "program"), log[2], "a kind field marks a word too")

    def test_not_placed_says_why(self):
        log = [dict(op="program", address=STORE, len=192, result="ok"),
               dict(op="program", address=STORE + 0xC0, len=32, result="cut", words_written=0)]
        placed, why = t_flash.cut_placed(log, 8, self.REF)
        self.assertFalse(placed)
        self.assertIn("words before the cut 6", why)
        self.assertIn(hex(STORE + 0x200), why)


class CommitCutByMap(unittest.TestCase):
    """PLAN 25 (run d449c38): the cut write went into the other sector than the reference write (torn 0x80c00c0, the
    reference's word 8 at 0x80e0100): the commit-word case is placed by the store map of the sector it erased."""

    def go(self, torn, commit_address):
        from testbench.storemap import StoreMap
        from unit.test_storemap import MAP, begin_record
        s0 = 0x080C0000
        ctx = Ctx({"radio": {"ip": "192.0.2.1"}})
        ctx.fixture = lambda op, **a: {"hex": begin_record(5, commit_address)[:a["len"]].hex()}
        log = [dict(op="erase", address=s0, len=0x20000, result="ok"),
               dict(op="program", address=s0, len=192, result="ok"),
               dict(op="program", address=torn, len=32, result="cut", words_written=0, torn=hex(torn))]
        return t_flash.commit_cut_by_map(ctx, StoreMap(MAP), log, s0, 0x08100000, "why"), ctx

    def test_the_torn_word_is_that_generations_commit_word(self):
        (placed, why), ctx = self.go(0x080C00C0, 0x080C00B0)  # commit word = commit_address + 16
        self.assertEqual((placed, why), (True, ""))
        self.assertIn("placed by the store map", ctx.notes[-1])

    def test_another_word_is_not_placed_and_says_where_the_commit_word_is(self):
        (placed, why), _ = self.go(0x080C00A0, 0x080C00B0)
        self.assertFalse(placed)
        self.assertIn("0x80c00c0", why)


class CutPhase(unittest.TestCase):
    """fw-m3 (13 Dec, fa2): each compaction's begin record names its own commit record (u32 at sector start + 20),
    commit word = commit_address + 16. fa2's decode: begin, boot counter, configuration, secret, C-3 record
    (0x080C00C0, 0x080C00E0), commit record due at 0x080C0100 and still erased: the cut at 0x080C00E0 came before the
    commit, both items old (test_fa2_cut_before_the_commit). The other cases place a commit record at 0x080C00C0."""

    def test_fa2_cut_before_the_commit(self):
        from testbench.storemap import StoreMap
        from unit.test_storemap import MAP, begin_record
        s6 = 0x080C0000
        ctx = Ctx({"radio": {"ip": "192.0.2.1"}})
        ctx.fixture = lambda op, **a: {"hex": begin_record(4, 0x080C0100)[:a["len"]].hex()}
        log = [dict(op="erase", address=s6, len=0x20000, result="ok"),
               dict(op="program", address=s6, len=224, result="ok"),
               dict(op="program", address=0x080C00E0, len=32, result="cut", words_written=0, torn="0x80c00e0")]
        phase, why = t_flash.cut_phase(ctx, StoreMap(MAP), log, s6, 0x08100000)
        self.assertEqual(phase, "before")
        self.assertIn("0x80c0100", why)

    def go(self, torn, crc_ok=True, erase=True):
        from testbench.storemap import StoreMap
        from unit.test_storemap import MAP, begin_record
        s6 = 0x080C0000
        ctx = Ctx({"radio": {"ip": "192.0.2.1"}})
        ctx.fixture = lambda op, **a: {"hex": begin_record(14, 0x080C00C0, crc_ok)[:a["len"]].hex()}
        log = ([dict(op="erase", address=s6, len=0x20000, result="ok")] if erase else []) + [
            dict(op="program", address=s6, len=32 * ((torn - s6) // 32), result="ok"),
            dict(op="program", address=torn, len=32, result="cut", words_written=0, torn=hex(torn))]
        return t_flash.cut_phase(ctx, StoreMap(MAP), log, s6, 0x08100000)

    def test_the_8th_word_is_after_the_commit(self):
        phase, why = self.go(0x080C00E0)
        self.assertEqual(phase, "after")
        self.assertIn("0x80c00c0", why)  # the flash word holding the commit word 0x080C00D0

    def test_the_commit_word(self):
        self.assertEqual(self.go(0x080C00C0)[0], "commit")

    def test_before(self):
        self.assertEqual(self.go(0x080C00A0)[0], "before")

    def test_no_begin_record_is_before(self):
        self.assertEqual(self.go(0x080C00A0, crc_ok=False)[0], "before")

    def test_no_erase_is_unplaced(self):
        self.assertIsNone(self.go(0x080C00A0, erase=False)[0])


class FirstGenRadio:
    """A store for T-A1-86's cases with C-3 never written (first_generation_cases): two sectors, the first generation
    in the first, C-1 writes appended (two words; every 5th compacts, erasing the other sector), a start that erases
    foreign data in the other sector and appends its boot counter (one word). broken: "cut-lost" (a cut write leaves
    C-3 lost: the TX time 0 and a 'C-3 lost' line), "c1-mix" (a C-1 write cut at word 2 leaves another gateway),
    "slot-b" (runs from slot B)."""
    SECS = (STORE, STORE + 0x20000)

    def __init__(self, broken=None):
        self.broken, self.tx, self.gw, self.band = broken, 250_000, bytes([10, 0, 0, 1]), bytes([1, 0, 50])
        self.log, self.cut, self.n_left, self.lost, self.appended = [], None, 0, 0, 0
        self.foreign, self.filled, self.cycles, self.secret = False, [], 0, None
        self.addr = STORE

    def fixture(self, op, **a):
        if op == "flash.log":
            if a.get("action") == "start":
                self.log = []
                return None
            return dict(count=len(self.log), dropped=0, entries=self.log[a.get("from", 0):])
        if op == "power.cycle":
            self.cycles += 1
            self.cut = None
            self.start()
            return None
        if op == "flash.dump":
            return dict(hex="00" * a["len"])
        if op == "flash.fill":
            self.filled.append(a)
            if "data" in a and self.SECS[1] <= a["address"] < self.SECS[1] + 0x20000 and a["len"] == 0x20000:
                self.foreign = True
            if "data" not in a and a["address"] == self.SECS[0]:  # the wipe
                self.tx, self.addr, self.secret = None, STORE, None
            return None
        if op == "power.cut":
            self.cut = a
            self.n_left = a.get("after_flash_words")
            return None
        raise AssertionError(op)

    def hit(self):
        if self.broken == "cut-lost":
            self.tx, self.lost = 0, self.lost + 1

    def program(self, n: int) -> int | None:
        for i in range(1, n + 1):
            if self.cut and "after_flash_words" in self.cut:
                self.n_left -= 1
                if self.n_left == 0:
                    self.log.append(dict(op="program", address=self.addr, len=32, result="cut", words_written=i - 1))
                    self.cut = None
                    self.hit()
                    self.start()
                    return i
            self.log.append(dict(op="program", address=self.addr, len=32, result="ok"))
            self.addr += 32
        return None

    def erase(self, sector: int) -> bool:
        e = dict(op="erase", address=sector, len=0x20000, result="ok")
        self.log.append(e)
        if self.cut and "during_erase" in self.cut:
            e["result"], e["fraction_done"] = "cut", self.cut["during_erase"]
            self.cut = None
            self.hit()
            self.start()
            return True
        return False

    def start(self):
        if self.tx is None:
            return  # an erased store: nothing to check, nothing to count
        if self.foreign:
            if self.erase(self.SECS[1]):
                return
            self.foreign = False
        self.program(1)

    def first_secret(self):
        self.tx, self.secret = 300_000, True
        self.program(2)
        return 0

    def set_gw(self, gw: bytes):
        self.appended += 1
        if self.appended % 5 == 0 and self.erase(self.SECS[1]):
            return None
        torn = self.program(2)
        if torn is None:
            self.gw = gw
            return 0
        if torn == 2 and self.broken == "c1-mix":
            self.gw = bytes([9, 9, 9, 9])
        return None


class FirstGenU:
    def __init__(self, r):
        self.r, self.c = r, self

    def req(self, cmd, payload=b"", window=None):
        if cmd == "SET_CONFIG":
            assert payload[0] == 4, payload
            st = self.r.set_gw(payload[2:6])
            return None if st is None else dict(status=st, payload=b"")
        if cmd == "RESTART":
            self.r.start()
            return None
        if cmd == "GET_CONFIG":
            r = self.r
            return dict(status=0, payload=bytes([4, 4]) + r.gw + bytes([7, 4]) + struct.pack(">I", r.tx or 0)
                        + bytes([8, 3]) + r.band)
        return dict(status=0, payload=b"")

    def identify(self):
        return {25: bytes([2, 2, 4, 2, 6, 2])}


def run_first(broken=None, fixtures=("flash.log", "power.cut", "power.cycle", "flash.dump", "flash.fill")):
    from testbench import t_stale, t_store
    r = FirstGenRadio(broken)
    ctx = Ctx(dict(radio=dict(ip="10.0.0.5"), fixtures=list(fixtures)))
    ctx.fixture = r.fixture

    @contextmanager
    def mg(ctx_, s):
        yield FirstGenU(r)
    patches = [mock.patch.object(t_flash, "mg", mg), mock.patch.object(t_flash, "wait_reachable", lambda *a, **k: 0.0),
               mock.patch.object(t_flash, "lost_lines", lambda ctx_, u, first: r.lost),
               mock.patch.object(t_flash, "log_end", lambda u: 0),
               mock.patch.object(t_stale, "ident", lambda ctx_: {23: b"\x02" if broken == "slot-b" else b"\x01"}),
               mock.patch.object(t_stale, "accepts", lambda ctx_, s: 0 if s == b"s" * 32 else 33),
               mock.patch.object(t_store, "first_secret", lambda ctx_, new: r.first_secret()),
               mock.patch.object(t_store, "keep_secret", lambda ctx_, s: None)]
    for p in patches:
        p.start()
    missing = []
    try:
        t_flash.first_generation_cases(ctx, b"s" * 32, (bytes([10, 0, 0, 1]), bytes([10, 0, 0, 4])), missing)
    finally:
        for p in patches:
            p.stop()
    ctx.radio = r
    return [c["name"] for c in ctx.checks if not c["ok"]], missing, ctx


class FirstGeneration(unittest.TestCase):
    """openg7250, 14 Dec (ek27): T-A1-86's cases with C-3 never written, in a store wiped as T-A1-92 wipes it."""

    def test_correct_store(self):
        bad, missing, ctx = run_first()
        self.assertEqual((bad, missing), ([], []))
        names = [c["name"] for c in ctx.checks]
        self.assertEqual(sum("a C-1 write cut at word" in n and "built-in" in n for n in names), 2)
        self.assertEqual(sum("boot counter's write at a start cut at word" in n and "built-in" in n for n in names), 1)
        self.assertEqual(sum("start check's erase of the other sector cut at" in n and "built-in" in n for n in names), 3)
        self.assertEqual(sum("C-1 compaction cut during its erase" in n and "built-in" in n for n in names), 3)
        self.assertTrue(any("the store put back" in n for n in names))
        self.assertTrue(any("programs 2 words, each cut once" in x for x in ctx.notes), ctx.notes)
        self.assertTrue(any("programs 1 words, each cut once" in x for x in ctx.notes), ctx.notes)
        self.assertIsNone(ctx.radio.cut, "no cut left armed")
        back = [f for f in ctx.radio.filled if "data" in f and f["len"] == 32768]
        self.assertEqual(len(back), 2 * 4, "both sectors put back page by page")
        self.assertFalse(ctx.parts)

    def test_a_cut_that_loses_c3_fails(self):
        bad, _, _ = run_first("cut-lost")
        self.assertTrue(any("built-in values" in b for b in bad), bad[:3])
        self.assertTrue(any("C-3 lost" in b for b in bad), bad[:3])

    def test_a_mixed_gateway_fails(self):
        bad, _, _ = run_first("c1-mix")
        self.assertEqual(bad, ["C-3 never written: a C-1 write cut at word 2: the gateway old or new"])

    def test_not_run_without_the_wipe_fixtures_or_from_slot_b(self):
        for kw, why in ((dict(fixtures=("flash.log", "power.cut", "power.cycle")), "no flash.dump, flash.fill"),
                        (dict(broken="slot-b"), "slot A")):
            bad, missing, ctx = run_first(**kw)
            self.assertEqual((bad, missing), ([], []))
            self.assertTrue(any(why in p for p in ctx.parts), ctx.parts)
            self.assertEqual(ctx.radio.filled, [], "nothing wiped")

    def test_the_store_put_back_after_a_failed_first_secret(self):
        from testbench import t_store
        with mock.patch.object(t_store, "first_secret", lambda ctx_, new: 33):
            r = FirstGenRadio()
            ctx = Ctx(dict(radio=dict(ip="10.0.0.5"), fixtures=["flash.log", "power.cut", "power.cycle", "flash.dump",
                                                                 "flash.fill"]))
            ctx.fixture = r.fixture
            from testbench import t_stale

            @contextmanager
            def mg(ctx_, s):
                yield FirstGenU(r)
            with mock.patch.object(t_flash, "mg", mg), mock.patch.object(t_flash, "wait_reachable", lambda *a, **k: 0.0), \
                    mock.patch.object(t_stale, "ident", lambda ctx_: {23: b"\x01"}), \
                    mock.patch.object(t_stale, "accepts", lambda ctx_, s: 0), \
                    mock.patch.object(t_store, "keep_secret", lambda ctx_, s: None):
                t_flash.first_generation_cases(ctx, b"s" * 32, (bytes(4), bytes([1, 1, 1, 1])), [])
        names = [c["name"] for c in ctx.checks if not c["ok"]]
        self.assertEqual(names, ["an erased store: SET_FIRST_SECRET answered 0 (the first generation)"])
        self.assertEqual(len([f for f in r.filled if "data" in f]), 8, "put back all the same")
        self.assertEqual(r.cycles, 2)


if __name__ == "__main__":
    unittest.main()
