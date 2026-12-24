"""T-A1-101 (spec/draft cab14fe): a stored static C-1 configuration in force after a power cycle, a RESTART and a
watchdog reset; stored DHCP mode starts with a DHCP exchange. The whole test against a fake radio whose start
honours (or not) the stored configuration. No network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import contextlib
import unittest
from unittest import mock

from testbench import t_stored as T
from testbench.core import Ctx

LL, OTHER = "169.254.9.9", "169.254.8.8"


class Radio:
    """Stored C-1 items and the address in force; `keeps`: a start brings up the stored configuration (else every
    start is DHCP, as before fw/v2 512764a)."""

    def __init__(self, keeps=True, wdt=True, former_answers=False):
        self.keeps, self.former_answers = keeps, former_answers
        self.stored = {1: b"\x00"}
        self.ip, self.former = LL, None
        self.dhcp = []
        self.fixtures = ["power.cycle", "net.endpoint", "dhcp.server"] + (["reset.wdt"] if wdt else [])
        self.starts = []

    def move(self, ip):
        if ip != self.ip:
            self.former, self.ip = self.ip, ip

    def start(self, how):
        self.starts.append(how)
        if self.stored[1] == b"\x01" and self.keeps:
            self.move(".".join(str(b) for b in self.stored[2]))
        else:
            self.dhcp.append(dict(type="DHCPDISCOVER", src="0.0.0.0:68"))
            self.move(OTHER if self.ip == LL else LL)

    def fixture(self, name, /, **a):
        if name in ("power.cycle", "reset.wdt"):
            self.start(name)
        elif name == "dhcp.log":
            return dict(messages=list(self.dhcp))
        return {}

    def set_config(self, ctx, s, *items, on_reply=None):
        self.stored.update(dict(items))
        if self.stored[1] == b"\x01":
            self.move(".".join(str(b) for b in self.stored[2]))
        else:
            self.dhcp.append(dict(type="DHCPDISCOVER", src=f"{self.ip}:68"))
            self.move(LL)
        return 0

    def endpoint(self, ctx):
        ctx.endpoint["radio"] = dict(ip=self.ip, connect={})
        if self.former:
            ctx.endpoint["radio"]["former"] = dict(ip=self.former, connect={"1024": "127.0.0.1:1"})

    def answers_at(self, net, wait_s=None):
        at_now = net.radio_ip == self.ip
        ok = at_now or self.former_answers
        return ok, (dict(status=0) if ok else None)

    def silent_at(self, ctx, net, name, radio_s=T.FORMER_S):
        ok, _ = self.answers_at(net)
        return ctx.check(name, not ok, "discovery and IDENTIFY answered" if ok else "nothing")


def run(radio):
    ctx = Ctx(dict(radio=dict(ip=radio.ip), fixtures=radio.fixtures))
    ctx.fixture = radio.fixture

    @contextlib.contextmanager
    def updating(c, s, restart_at_end=True):
        class U:
            c = None

            def req(self, cmd, payload=b""):
                if cmd == "RESTART":
                    radio.start("RESTART")
                return dict(status=0)
        yield U()

    def reachable(c, what="", limit_s=0):
        radio.endpoint(c)
        c.__dict__.pop("_net", None)
        return 0.1
    with contextlib.ExitStack() as st:
        for target, value in (
                ("testbench.t_stored.wait_reachable", reachable), ("testbench.t_stored.answers_at", radio.answers_at),
                ("testbench.t_stored.silent_at", radio.silent_at),
                ("testbench.t_stored.time.sleep", lambda s: None),
                ("testbench.t_dhcpmode.set_config", radio.set_config),
                ("testbench.t_dhcpmode.address_mode", lambda c, s: radio.stored[1]),
                ("testbench.t_linklocal.dhcp_mode_stored", lambda c, label: True),
                ("testbench.t_mgmt.secret_of", lambda c: b"k"),
                ("testbench.t_update.updating", updating),
                ("testbench.t_store.get_config", lambda c: dict(radio.stored)),
                ("testbench.core.RadioClock.now", lambda self: 1e9)):
            st.enter_context(mock.patch(target, value))
        T.t_a1_101(ctx)
    return ctx


def fails(ctx):
    return [c["name"] for c in ctx.checks if not c["ok"]]


class Stored(unittest.TestCase):
    def test_a_radio_that_keeps_it_passes(self):
        r = Radio()
        ctx = run(r)
        self.assertEqual(fails(ctx), [])
        self.assertFalse(ctx.no_pass)
        self.assertEqual(r.starts[1:4], ["power.cycle", "RESTART", "reset.wdt"])
        for label in ("a power cycle", "a RESTART", "a processor watchdog reset"):
            self.assertTrue(any(c["name"].startswith(f"after {label}: GET_CONFIG") for c in ctx.checks), label)
        self.assertEqual(r.stored[1], b"\x00")  # DHCP mode stored at the end, as the test began
        self.assertTrue(any("GET_CONFIG only" in n for n in ctx.notes))

    def test_a_radio_that_starts_dhcp_every_time_fails_each_start(self):
        ctx = run(Radio(keeps=False))
        f = fails(ctx)
        for label in ("a power cycle", "a RESTART", "a processor watchdog reset"):
            self.assertIn(f"after {label}: the radio at the stored address (net.endpoint: the chip's own address, "
                          "the IP source of its sends)", f)
            self.assertIn(f"after {label}: stored static mode starts with no DHCP exchange (dhcp.log)", f)

    def test_the_former_address_answering_fails(self):
        f = fails(run(Radio(former_answers=True)))
        self.assertEqual(len([x for x in f if "nothing answers at the former address" in x]), 3)

    def test_no_watchdog_fixture_is_a_part(self):
        ctx = run(Radio(wdt=False))
        self.assertEqual(fails(ctx), [])
        self.assertTrue(ctx.no_pass)
        self.assertTrue(any("watchdog reset: not run" in p for p in ctx.parts))


class Pure(unittest.TestCase):
    def test_client_kinds_and_since(self):
        m = [dict(type="DHCPDISCOVER"), dict(type="DHCPOFFER"), dict(type="DHCPREQUEST")]
        self.assertEqual(T.client_dhcp(m), ["DISCOVER", "REQUEST"])
        self.assertEqual(T.since(m, 2), m[2:])
        self.assertEqual(T.since(m, 5), m)  # the log emptied at a start: all of it is new


if __name__ == "__main__":
    unittest.main()
