"""T-A3-17 and T-A3-50 (A3.9b item 1) against a register-level fake owner session: each passes on a radio that
follows A3.9b and fails on one that breaks it. No network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from unittest import mock

from testbench import core, t_m3_atu as M
from testbench.p2 import ATU_STATE, ATU_TUNE, TX_ARM, TX_ARM_STATE, TX_MODE_CLASS, TX_STATE, WR_CODE, WRITE_STATUS


class Radio:
    """Keyed by PTT (HP byte 4 bit 1) or by CWX (byte 5 dot with bit 0, speed set) once armed; the ATU tune cycle of
    A3.9b item 1. `broken`: "latch" (a KEYED start runs after the unkey), "ends" (the rejected start unkeys),
    "zero" (ATU_TUNE = 0 rejected while unarmed), "abort" (0 leaves the cycle keyed)."""

    def __init__(self, broken=None):
        self.broken = broken
        self.armed, self.ptt, self.cwx, self.atu, self.latched = False, False, False, 0, False
        self.reason, self.atu_state = 0, 1

    def source(self):
        if self.atu:
            return M.SRC_ATU
        if self.armed and self.ptt:
            return M.SRC_PTT
        if self.armed and self.cwx:
            return M.SRC_CWX
        return 0

    def tx_state(self):
        s = self.source()
        return (1 if s else 0) | s << 8 | self.reason << 16

    def hp(self, ptt=False, cwx=0, **_):
        was = self.source()
        self.ptt, self.cwx = ptt, bool(cwx & 1 and cwx & 6)
        if was and not self.source():
            self.reason = 1
            if self.latched:
                self.atu, self.latched, self.atu_state = 1, False, 2

    def write(self, pairs):
        out = []
        for a, v in pairs:
            if a == TX_ARM:
                self.armed = True
                out.append((TX_ARM_STATE, 1))
            elif a == TX_MODE_CLASS:
                out.append((a, v))
            elif a == ATU_TUNE and v == 1:
                if self.source():
                    out.append((WRITE_STATUS, ATU_TUNE << 16 | 1 << 8 | WR_CODE["KEYED"]))
                    if self.broken == "latch":
                        self.latched = True
                    if self.broken == "ends":
                        self.ptt = self.cwx = False
                elif not self.armed:
                    out.append((WRITE_STATUS, ATU_TUNE << 16 | 1 << 8 | WR_CODE["NOT_ARMED"]))
                else:
                    self.atu, self.atu_state = 1, 2
                    out += [(a, 1), (ATU_STATE, 2)]
            elif a == ATU_TUNE and v == 0:
                if self.broken == "zero" and not self.armed:
                    out.append((WRITE_STATUS, ATU_TUNE << 16 | 1 << 8 | WR_CODE["NOT_ARMED"]))
                    continue
                if self.atu and self.broken != "abort":
                    self.atu, self.reason, self.atu_state = 0, 1, 4
                out.append((a, 0))
            elif a == TX_STATE:
                out.append((a, self.tx_state()))
            elif a == TX_ARM_STATE:
                out.append((a, int(self.armed)))
            elif a == ATU_STATE:
                out.append((a, self.atu_state))
        return out


class FakeHost:
    def __init__(self, radio):
        self.r, self.running, self.hp_kw = radio, False, {}

    def __enter__(self):
        return self

    def __exit__(self, *a):
        return False

    def send(self, port, data, kind="unicast"):
        pass

    def recv(self, timeout=0.5, from_port=None):
        return []

    def keepalive(self, **kw):
        self.r.hp(**kw)

    def write(self, pairs, timeout=0.3, radio=False):
        return self.r.write(pairs)

    def stop(self, *a, **k):
        self.r.hp()


def run(fn, radio):
    ctx = core.Ctx({"radio": {"ip": "192.0.2.1"}, "fixtures": []})
    with mock.patch.object(M, "Host", lambda net: FakeHost(radio)), \
            mock.patch.object(M, "need_record", lambda c, h: {0x20: 1 << 4}), \
            mock.patch.object(M, "need_token", lambda c, h, p=None: 7), \
            mock.patch.object(M.time, "sleep", lambda s: None), \
            mock.patch.dict(core.REGISTRY, {"T-X": fn}):
        return core.run_one("T-X", ctx)


class A3_17(unittest.TestCase):
    def test_a_radio_that_follows_item_1_passes(self):
        r = run(M.t_a3_17, Radio())
        self.assertEqual(r["status"], "pass", r)

    def test_a_latched_start_or_an_ended_transmission_fails(self):
        for b in ("latch", "ends"):
            self.assertEqual(run(M.t_a3_17, Radio(b))["status"], "fail", b)


class A3_50(unittest.TestCase):
    def test_a_radio_that_follows_item_1_passes(self):
        self.assertEqual(run(M.t_a3_50, Radio())["status"], "pass")

    def test_a_refused_zero_or_an_abort_that_keeps_keying_fails(self):
        for b in ("zero", "abort"):
            self.assertEqual(run(M.t_a3_50, Radio(b))["status"], "fail", b)

    def test_tx_locked_is_blocked(self):
        with mock.patch.object(M, "need_record", lambda c, h: {0x20: 0}), \
                mock.patch.object(M, "pending_reason", lambda c: "pending:P-ATU-1"):
            ctx = core.Ctx({"radio": {"ip": "192.0.2.1"}})
            with mock.patch.object(M, "Host", lambda net: FakeHost(Radio())), \
                    mock.patch.dict(core.REGISTRY, {"T-X": M.t_a3_50}):
                self.assertEqual(core.run_one("T-X", ctx)["status"], "blocked")


class B10_47NoBoardValue(unittest.TestCase):
    """fw-m3, 14 Dec (ek32, 5a33f2a7-emu-keys): ATU_TUNE needs P-ATU-1, a built-in board value never in a set (Annex P;
    0122); a build holding none shows ATU_STATE 5 (Table B8 group 4): the row is skipped there, not failed."""

    def test_atu_state_5_skips(self):
        from testbench import t_atu

        class H:
            def __init__(self, *a, **k):
                self.stopped = False

            def __enter__(self):
                return self

            def __exit__(self, *a):
                return False

            def stop(self):
                self.stopped = True
        ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": []})
        with mock.patch.object(t_atu, "Host", H), mock.patch.object(t_atu, "setup", lambda c, h: None), \
                mock.patch.object(t_atu, "atu_state", lambda h: 5), \
                mock.patch.object(t_atu, "start", lambda *a: self.fail("no tune cycle started")):
            with self.assertRaises(core.Skip) as e:
                t_atu.t_b10_47(ctx)
        self.assertIn("P-ATU-1", str(e.exception))

    def test_other_states_run(self):
        from testbench import t_atu
        with mock.patch.object(t_atu, "atu_state", lambda h: 0):
            self.assertFalse(t_atu.no_atu_board_value(None))
        with mock.patch.object(t_atu, "atu_state", lambda h: None):
            self.assertFalse(t_atu.no_atu_board_value(None))


if __name__ == "__main__":
    unittest.main()
