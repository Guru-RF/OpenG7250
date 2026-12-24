"""T-A3-70 after spec 3354b2c4: unkeyed, the RX band-pass segment follows DDC0 only once P-RF-1 maps the
receive frequencies (else a part); the TX low-pass relays do not move while unkeyed where their output enable
(hw.observe spi1_a.oe_PA10) is held at its safe level (1). No network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest

from testbench import core, t_emu_a3 as E


class P:
    def __init__(self, ev):
        self.ev = ev

    def events(self):
        return self.ev


def ctx_for(kind, fixtures, observe=None, board=None):
    ep = {"kind": kind, "radio": {"ip": "x"}, "fixtures": fixtures}
    if board is not None:
        ep["emulator"] = {"board_values": board}
    c = core.Ctx(ep)
    c.fixture = lambda op, **a: observe if op == "hw.observe" else {}
    return c


class UnkeyedFollow(unittest.TestCase):
    def test_emulator_without_p_rf_1_a_part_and_pa10_judged(self):
        c = ctx_for("emulator", ["hw.observe", "rf.log"], {"spi1_a": {"oe_PA10": 1}}, board=[])
        E.unkeyed_follow(c, P([{"kind": "relay_word", "t_us": 5, "value": 3}]), 0, "x")
        self.assertTrue(any("waits for P-RF-1" in p for p in c.parts), c.parts)
        self.assertEqual([(x["name"].startswith("x: the TX low-pass relays' output enable (spi1_a.oe_PA10)"), x["ok"]) for x in c.checks],
                         [(True, True)])

    def test_pa10_enabled_while_unkeyed_fails(self):
        c = ctx_for("emulator", ["hw.observe", "rf.log"], {"spi1_a": {"oe_PA10": 0}}, board=[])
        E.unkeyed_follow(c, P([]), 0, "x")
        self.assertFalse(c.checks[0]["ok"])

    def test_model_judges_the_receive_state(self):
        c = ctx_for("refmodel", ["rf.log"])
        E.unkeyed_follow(c, P([{"kind": "relay", "t_us": 10, "value": 2}]), 5, "x")
        self.assertTrue(c.checks[0]["ok"] and "follows DDC0" in c.checks[0]["name"], c.checks)
        self.assertTrue(any("no spi1_a.oe_PA10" in p for p in c.parts), c.parts)
        c = ctx_for("refmodel", ["rf.log"])
        E.unkeyed_follow(c, P([]), 5, "x")
        self.assertFalse(c.checks[0]["ok"])


if __name__ == "__main__":
    unittest.main()
