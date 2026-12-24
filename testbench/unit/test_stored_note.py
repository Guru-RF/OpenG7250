"""The bench-wide note in wait_reachable when the radio is reached at an address other than the one the stored C-1
configuration gives (A1.6; fw/v2 512764a): the record of each SET_CONFIG answered 0, and the note. A note only,
never a verdict. No network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from unittest import mock

from testbench import p2
from testbench.core import Ctx
from testbench.mgmt import CMD, STORED_KEY, build, config_tlv, parse, stored_record

STATIC = bytes([192, 168, 1, 77])


def reply(cmd: str, status: int = 0) -> dict:
    return dict(cmd=CMD[cmd], status=status, id=1, payload=b"")


def sent(cmd: str, payload: bytes = b"") -> dict:
    return parse(build(CMD[cmd], payload, 1))


class Record(unittest.TestCase):
    def test_set_config_answered_0_is_kept(self):
        ep = {}
        stored_record(ep, sent("SET_CONFIG", config_tlv((1, b"\x01"), (2, STATIC), (3, bytes(4)))), reply("SET_CONFIG"))
        self.assertEqual(ep[STORED_KEY], {1: b"\x01", 2: STATIC})
        stored_record(ep, sent("SET_CONFIG", config_tlv((1, b"\x00"))), reply("SET_CONFIG"))
        self.assertEqual(ep[STORED_KEY], {1: b"\x00", 2: STATIC})

    def test_refused_or_other_items_not_kept(self):
        ep = {}
        stored_record(ep, sent("SET_CONFIG", config_tlv((1, b"\x01"), (2, STATIC))), reply("SET_CONFIG", 33))
        stored_record(ep, sent("SET_CONFIG", config_tlv((7, b"\0\0\0\1"))), reply("SET_CONFIG"))
        stored_record(ep, sent("GET_CONFIG"), reply("GET_CONFIG"))
        self.assertNotIn(STORED_KEY, ep)

    def test_factory_reset_makes_it_unknown(self):
        ep = {STORED_KEY: {1: b"\x01", 2: STATIC}}
        stored_record(ep, sent("FACTORY_RESET"), reply("FACTORY_RESET"))
        self.assertNotIn(STORED_KEY, ep)

    def test_kept_over_an_endpoint_reread(self):
        ctx = Ctx(dict(radio=dict(ip="192.168.1.77"), fixtures=["net.endpoint"], **{STORED_KEY: {1: b"\x01", 2: STATIC}}))
        ctx.fixture = lambda name, /, **a: dict(radio=dict(ip="192.168.1.77"), fixtures=["net.endpoint"])
        p2.reread_endpoint(ctx)
        self.assertEqual(ctx.endpoint[STORED_KEY], {1: b"\x01", 2: STATIC})
        self.assertEqual(ctx.notes, [])  # a "_" key is the bench's own: not named as lost


class Note(unittest.TestCase):
    def test_pure(self):
        ep = {STORED_KEY: {1: b"\x01", 2: STATIC}}
        self.assertIsNone(p2.stored_address_note(ep, "192.168.1.77"))
        self.assertIn("static 192.168.1.77", p2.stored_address_note(ep, "169.254.3.4"))
        self.assertIsNone(p2.stored_address_note({STORED_KEY: {1: b"\x00", 2: STATIC}}, "10.0.0.5"))  # DHCP: any address
        self.assertIsNone(p2.stored_address_note({}, "10.0.0.5"))

    def test_in_wait_reachable_a_note_only(self):
        ctx = Ctx(dict(radio=dict(ip="169.254.3.4"), fixtures=[], **{STORED_KEY: {1: b"\x01", 2: STATIC}}))

        class H:
            def __init__(self, net): pass
            def __enter__(self): return self
            def __exit__(self, *a): pass
            def discover(self, t): return True
        with mock.patch.object(p2, "Host", H):
            p2.wait_reachable(ctx, "a power cycle", 5)
        self.assertTrue(any("after a power cycle: reached at 169.254.3.4" in n for n in ctx.notes))
        self.assertEqual((ctx.checks, ctx.parts, ctx.no_pass), ([], [], False))


if __name__ == "__main__":
    unittest.main()
