"""T-A3-27 on the emulator, information only (gate's hot-switch item, openg7250 2 Jan): the learned words, the
relay_word before and at the switch with their t_us, key 1, and P-RF-2 read back from the store; no check added.
No network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from unittest import mock

from testbench import core, t_m3_rfpath as R
from testbench.mgmt import calibration_payload


def ctx():
    return core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": ["rf.log"]})


class Path:
    def __init__(self, events, words=None, base=None):
        self._ev, self.words, self.base = events, words or {}, base

    def events(self):
        return self._ev


EVENTS = [{"kind": "relay_word", "value": 4, "t_us": 100}, {"kind": "key", "value": 1, "t_us": 150},
          {"kind": "relay_word", "value": 2, "t_us": 900}, {"kind": "relay_word", "value": 16, "t_us": 1_000},
          {"kind": "key", "value": 1, "t_us": 21_000}]


class FakeMgmt:
    payload = b"\x11" * 32 + calibration_payload({"P-RF-2": (20_000).to_bytes(4, "big") + b"\x01"}, date=1)  # set id first
    status = 0

    def __init__(self, net):
        pass

    def __enter__(self):
        return self

    def __exit__(self, *a):
        return False

    def req(self, cmd):
        assert cmd == "GET_CALIBRATION"
        return {"status": self.status, "payload": self.payload}


class SwitchRecord(unittest.TestCase):
    def go(self, events=EVENTS, sw=1_000, key=21_000, mgmt=FakeMgmt, base=7):
        c = ctx()
        p = Path(events, {2: 8, 3: 2, 5: 16, 7: 32}, base)
        with mock.patch("testbench.mgmt.Mgmt", mgmt):
            R.switch_record(c, p, 500, sw, key)
        return c

    def test_before_and_at_the_switch(self):
        c = self.go()
        r = c.data["t_a3_27_switch"]
        self.assertEqual(r["before"], {"t_us": 900, "value": 2}, "the last relay_word before the switch")
        self.assertEqual(r["switch"], {"t_us": 1_000, "value": 16})
        self.assertEqual(r["learned_words"], {"2": 8, "3": 2, "5": 16, "7": 32})
        self.assertEqual((r["edge_mark_us"], r["key1_us"]), (500, 21_000))

    def test_the_store_read_back(self):
        r = self.go().data["t_a3_27_switch"]["store_p_rf_2"]
        self.assertEqual((r["t_settle_us"], r["recommand"], r["raw"]), (20_000, 1, "00004e2001"))

    def test_no_word_before_uses_the_base(self):
        r = self.go(events=EVENTS[3:]).data["t_a3_27_switch"]
        self.assertEqual(r["before"], {"t_us": None, "value": 7, "from": "relay_word_base"})

    def test_no_check_added_only_a_note(self):
        c = self.go()
        self.assertEqual(c.checks, [])
        self.assertEqual(len(c.notes), 1)
        self.assertIn("relay_word before 2 at 900, at the switch 16 at 1000", c.notes[0])
        self.assertIn("t_settle 20000 us, re-command 1", c.notes[0])

    def test_store_errors_named_not_raised(self):
        class Refused(FakeMgmt):
            status = 5
        c = self.go(mgmt=Refused)
        self.assertIn("GET_CALIBRATION answered 5", c.notes[0])

        class NoEntry(FakeMgmt):
            payload = b"\x11" * 32 + calibration_payload({"P-RF-1": b"\x00"}, date=1)
        c = self.go(mgmt=NoEntry)
        self.assertIn("no P-RF-2 entry", c.notes[0])

        class Down(FakeMgmt):
            def req(self, cmd):
                raise OSError("no route")
        c = self.go(mgmt=Down)
        self.assertIn("OSError: no route", c.notes[0])
        self.assertEqual(c.checks, [])

    def test_wired_into_t_a3_27_on_the_emulator_only(self):
        import inspect
        src = inspect.getsource(R.t_a3_27)
        i = src.index("switch_record(ctx, p, t0, sw, key)")
        self.assertIn("if p.emu():", src[i - 40:i])
        self.assertLess(src.index('"the switch while unkeyed, the key t_settle after it"'), i)


if __name__ == "__main__":
    unittest.main()
