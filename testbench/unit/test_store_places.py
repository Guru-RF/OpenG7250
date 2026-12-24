"""PLAN 25, T-A1-92 (0072, 0104): the two cases the build's store map makes possible, against fakes: G-1's number
unreadable in both places (the begin record's second place and the commit word), and a fall-back whose failed
generation's C-3 record is unreadable, TX closed at every point. No network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from unittest import mock

from testbench import t_stale
from testbench.core import Ctx
from testbench.storemap import StoreMap
from unit.test_storemap import MAP, begin_record

S0, S1 = 0x080C0000, 0x080E0000
C0, C1 = S0 + 0x2A0, S1 + 0x2A0  # the commit addresses of the generations the fake writes


class Fake:
    """A store of two sectors: each C-3 write is one compaction into the other sector; the flash.ecc marks kept."""

    def __init__(self, lost_texts=True, closed=True):
        self.next, self.ecc, self.tx, self.lost_texts, self.closed = S1, [], 250_000, lost_texts, closed
        self.restarts = 0

    def write(self):
        sec = self.next
        self.next = S0 if sec == S1 else S1
        return [dict(op="erase", address=sec, len=0x20000, result="ok"),
                dict(op="program", address=sec, len=64, result="ok"),
                dict(op="program", address=(C1 if sec == S1 else C0), len=32, result="ok")]

    def dump(self, address, len):
        commit = C1 if address == S1 else C0
        return {"hex": begin_record(3, commit)[:len].hex()}


def state(fake):
    ctx = Ctx({"radio": {"ip": "192.0.2.1"}, "fixtures": ["flash.dump", "flash.ecc", "store.map", "power.cycle"],
               "model": {"build_pwr2": True}})  # a build holding S2 and T3: the lost state can end
    st = t_stale.State.__new__(t_stale.State)
    st.ctx, st.cur, st.missing, st.wiped, st.secs, st.dump, st.known, st.words = ctx, b"s", [], False, [S0, S1], True, \
        False, 0
    st.smap = StoreMap(MAP)

    def fixture(op, /, **a):
        if op == "flash.dump":
            return fake.dump(a["address"], a["len"])
        return {}
    ctx.fixture = fixture
    return ctx, st


class U:
    c = None


class Mg:
    def __enter__(self):
        return U()

    def __exit__(self, *a):
        return False


def patches(fake, st, last):
    def set_tx(u, ms):
        fake.tx = ms
        last[:] = fake.write()
        return {"status": 0}

    def restart(how):
        fake.restarts += 1
        return [dict(op="erase", address=S0, len=0x20000, result="ok")]
    st.restart = restart
    return [mock.patch.object(t_stale, "mg", lambda ctx, s: Mg()),
            mock.patch.object(t_stale, "tx_time", lambda u: fake.tx),
            mock.patch.object(t_stale, "set_tx_time", set_tx),
            mock.patch.object(t_stale, "flog_start", lambda ctx: None),
            mock.patch.object(t_stale, "flog", lambda ctx, first=0: list(last)),
            mock.patch.object(t_stale, "double_ecc", lambda ctx, w: fake.ecc.append(w)),
            mock.patch.object(t_stale, "run_texts",
                              lambda ctx: [t_stale.LOST_LINE] if fake.lost_texts else ["start: ok"])]


class BothPlaces(unittest.TestCase):
    def test_the_number_unreadable_at_both_of_its_places(self):
        fake = Fake()
        ctx, st = state(fake)
        last = []
        ps = patches(fake, st, last)
        for p in ps:
            p.start()
        try:
            with mock.patch.object(t_stale.State, "lines", lambda *a, **k: None):
                ok = t_stale.older_generation_case(ctx, st, "G-1 both places", both_places=True)
        finally:
            for p in ps:
                p.stop()
        self.assertTrue(ok)
        # G-1 was the first write, into sector 7: its second place (the begin record's word) and its commit word
        self.assertEqual(fake.ecc, sorted([S1, C1]))

    def test_without_a_map_a_part_that_names_it(self):
        fake = Fake()
        ctx, st = state(fake)
        st.smap = None
        last = []
        ps = patches(fake, st, last)
        for p in ps:
            p.start()
        try:
            with mock.patch.object(t_stale.State, "lines", lambda *a, **k: None):
                t_stale.older_generation(ctx, st)
        finally:
            for p in ps:
                p.stop()
        self.assertIn("store map (0104)", ctx.parts[-1])


class UnreadableRecord(unittest.TestCase):
    def go(self, closed=True, lost=True):
        fake = Fake(lost_texts=lost)
        ctx, st = state(fake)
        last = []
        ps = patches(fake, st, last)
        sent = []

        class UC(U):
            def req(self, cmd, payload):
                sent.append(cmd)
                return {"status": 0}

        class MgC(Mg):
            def __enter__(self):
                return UC()
        bands = {1: 0, 2: 0} if closed else {1: 1000, 2: 0}
        conf0 = {7: b"\x00\x03\xd0\x90", 8: {1: 1000, 2: 1000}}
        calls = [0]

        def get_config(c):
            calls[0] += 1
            return conf0 if calls[0] == 1 else {7: conf0[7], 8: dict(bands)}
        for p in ps:
            p.start()
        try:
            with mock.patch.object(t_stale, "mg", lambda ctx, s: MgC()), \
                    mock.patch("testbench.t_store.get_config", get_config):
                ok = t_stale.unreadable_record(ctx, st, "rec", [("plain", None)])
        finally:
            for p in ps:
                p.stop()
        return ok, ctx, fake, sent

    def test_tx_closed_at_this_start_and_the_next_and_the_lost_line(self):
        ok, ctx, fake, sent = self.go()
        self.assertTrue(ok)
        self.assertTrue(all(c["ok"] for c in ctx.checks), ctx.checks)
        # N (the write into sector 7): its commit word, then both words of its C-3 record (commit address - 64)
        self.assertEqual(fake.ecc, [C1, C1 - 64, C1 - 32])
        self.assertEqual(sent, ["SET_CONFIG"], "the lost state ended by every C-3 item as before")

    def test_a_band_open_or_no_lost_line_fails(self):
        _, ctx, _, _ = self.go(closed=False)
        self.assertFalse(all(c["ok"] for c in ctx.checks))
        _, ctx, _, _ = self.go(lost=False)
        self.assertFalse(all(c["ok"] for c in ctx.checks))


class LostStateGuard(unittest.TestCase):
    """Run 6ef35ed: on a build without S2 and T3 the lost state unreadable_record makes cannot end; it is a part there,
    and its result is passed on by stricter_record."""

    def test_a_part_where_the_build_does_not_hold_s2_t3(self):
        fake = Fake()
        for model in ({"build_pwr2": False}, {}):
            ctx, st = state(fake)
            ctx.endpoint.pop("model")
            ctx.endpoint["emulator"] = model
            self.assertIsNone(t_stale.unreadable_record(ctx, st, "rec", [("plain", None)]))
            self.assertIn("not known to hold S2 and T3", ctx.parts[-1])
            self.assertEqual(fake.ecc, [], "nothing done")

    def test_stricter_record_passes_its_result_on(self):
        import inspect
        src = inspect.getsource(t_stale.stricter_record)
        self.assertIn("return unreadable_record(", src)


if __name__ == "__main__":
    unittest.main()
