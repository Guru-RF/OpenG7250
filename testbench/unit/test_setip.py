"""T-B3-25, T-B3-29, T-B3-32, T-B3-34 (Set IP, B3.9; 0039) against a fake radio with the rules of B3.9: each passes
on a correct radio and fails on a broken one. No network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import ipaddress
import unittest
from unittest import mock

from testbench import core, t_cw, t_dhcpmode, t_mgmt, t_setip, t_stored
from testbench.core import Ctx

MAC = bytes.fromhex("02a1b2c3d4e5")
IN, OUT = "192.168.73.20", "10.99.0.20"


class Radio:
    def __init__(self, broken=None, link_local=False):
        self.broken = broken
        self.ip, self.mask, self.gw, self.mode = "169.254.7.7", "255.255.0.0", "0.0.0.0", b"\x00"
        self.log, self.ignored, self.dhcp = [], 0, []
        self.server = False

    # B3.9
    def inside(self, src):
        net = ipaddress.ip_network(f"{self.ip}/{self.mask}", strict=False)
        return ipaddress.ip_address(src) in net

    def setip(self, mac, new, kind, src):
        if mac != MAC:
            return []
        if kind != "limited" and not self.inside(src) and self.broken != "outside":
            self.ignored += 0 if self.broken == "nocount" else 1
            return []
        if self.broken == "noreply":
            r = []
        else:
            d = bytearray(60)
            d[4], d[5:11], d[11] = 2, MAC, 200
            r = [bytes(d)]
        if new == "0.0.0.0":
            self.mode = b"\x00"
            if self.server:
                self.dhcp.append(dict(type="DISCOVER"))
                self.ip, self.mask, self.gw = "192.168.73.10", "255.255.255.0", "192.168.73.1"
        else:
            m, g = t_setip.after_setip(self.ip, self.mask, self.gw, new)
            if self.broken == "mask":
                m, g = self.mask, self.gw
            self.ip, self.mask, self.gw = new, m, g
            self.mode = b"\x00" if self.broken == "nostore" else b"\x01"
        if self.broken != "nolog":
            self.log.append(f"Set IP from {src}:52000: {new}" + ("; DHCP selected" if new == "0.0.0.0" else
                            f" netmask {self.mask} gateway {self.gw if self.gw != '0.0.0.0' else 'none'}"))
        return r

    def set_config(self, ctx, s, *items, on_reply=None):
        it = dict(items)
        if 1 in it:
            self.mode = it[1]
        if 2 in it:
            self.ip = t_setip.dotted(it[2])
        if 3 in it:
            self.mask = t_setip.dotted(it[3])
        if 4 in it:
            self.gw = t_setip.dotted(it[4])
        return 0

    def c1(self):
        """GET_CONFIG's C-1 items: here the address in use is stored at once."""
        return self.mode, self.ip, self.mask, self.gw


class FakeCtx(Ctx):
    def __init__(self, radio, params=None):
        super().__init__(dict(radio=dict(ip=radio.ip),
                              hosts=[dict(ip=IN, in_subnet=True), dict(ip=OUT, in_subnet=False)],
                              fixtures=["power.cycle", "net.endpoint", "dhcp.server"]), params or {})
        self.r = radio

    def fixture(self, op, /, **a):
        if op == "dhcp.start":
            self.r.server = True
        elif op == "power.cycle":
            self.r.ip = "169.254.9.9" if self.r.mode == b"\x00" else self.r.ip
        return {}


class FakeHost:
    def __init__(self, *a, **k):
        pass

    def __enter__(self):
        return self

    def __exit__(self, *a):
        return False

    def discover(self, *a):
        return [b"\0" * 60]

    def start(self, *a, **k):
        pass

    def stop(self, *a, **k):
        pass

    def keepalive(self, *a, **k):
        pass

    def recv_alive(self, *a, **k):
        return []


class StepClock:
    """Radio time for stored()'s wait: it moves only on radio_pause, so a radio that never stores ends the wait at
    once in host time."""
    t = 0.0

    def __init__(self, ctx):
        pass

    def now(self):
        return StepClock.t

    @staticmethod
    def pause(s):
        StepClock.t += s


def run(fn, radio, params=None, host=FakeHost, extra=()):
    ctx = FakeCtx(radio, params)
    r = radio

    def send(ctx_, mac, ip, kind, idx=0):
        src = ctx_.net.hosts[idx]["ip"]
        return r.setip(mac, ip, kind, src), src

    def reread(ctx_):
        ctx_.endpoint["radio"]["ip"] = r.ip
    patches = [
        mock.patch.object(t_setip, "send_setip", send),
        mock.patch.object(t_setip, "reread_endpoint", reread),
        mock.patch.object(t_setip, "wait_reachable", lambda *a, **k: 0.0),
        mock.patch.object(t_setip, "c1", lambda ctx_, s: r.c1()),
        mock.patch.object(t_setip, "log_mark", lambda ctx_, s: len(r.log) - 1),
        mock.patch.object(t_setip, "log_since", lambda ctx_, s, n0: r.log[n0 + 1:]),
        mock.patch.object(t_setip, "ignored_count", lambda ctx_: r.ignored),
        mock.patch.object(t_setip, "mac_of", lambda ctx_: MAC),
        mock.patch.object(t_setip, "Host", host),
        mock.patch.object(t_setip, "begin", lambda ctx_, *fx: b"s" * 32),
        mock.patch.object(t_setip, "end", lambda ctx_, s: None),
        mock.patch.object(t_setip, "QUIET_S", 0.0),
        mock.patch.object(t_dhcpmode, "set_config", r.set_config),
        mock.patch.object(t_mgmt, "dhcp_messages", lambda ctx_: list(r.dhcp)),
        mock.patch.object(t_stored, "wait_dhcp_seen", lambda ctx_, before, *a: [m["type"] for m in r.dhcp[before:]]),
        mock.patch("testbench.t_emu_a3.tx_path", lambda c, h: False),
        mock.patch.object(t_cw, "pending_reason", lambda ctx_: "pending:P-X"),
        mock.patch.dict(core.REGISTRY, {"T-X": fn}),
        mock.patch.object(t_setip, "RadioClock", StepClock),
        mock.patch.object(t_setip, "radio_pause", StepClock.pause),
        *extra,
    ]
    for p in patches:
        p.start()
    try:
        res = core.run_one("T-X", ctx)
    finally:
        for p in reversed(patches):
            p.stop()
    return res


def failed(res):
    return [c["name"] for c in res.get("checks", []) if not c["ok"]]


class Pure(unittest.TestCase):
    def test_packet(self):
        p = t_setip.setip(MAC, "192.168.73.61")
        self.assertEqual((len(p), p[4], p[5:11], p[11:15]), (60, 3, MAC, bytes([192, 168, 73, 61])))

    def test_after_setip_0039(self):
        a = t_setip.after_setip
        self.assertEqual(a("192.168.73.60", "255.255.0.0", "192.168.1.1", "192.168.80.61"), ("255.255.0.0", "192.168.1.1"))
        self.assertEqual(a("192.168.80.61", "255.255.0.0", "192.168.1.1", "10.20.30.40"), ("255.255.255.0", "0.0.0.0"))
        self.assertEqual(a("192.168.73.60", "255.255.255.0", "192.168.73.1", "192.168.74.5"), ("255.255.255.0", "0.0.0.0"))
        self.assertEqual(a("192.168.73.60", "255.255.255.0", "192.168.73.1", "192.168.73.70"),
                         ("255.255.255.0", "192.168.73.1"))

    def test_names_source(self):
        self.assertTrue(t_setip.names_source(["Set IP from 192.168.73.20:52000"], "192.168.73.20"))
        self.assertFalse(t_setip.names_source(["Set IP from 192.168.73.201"], "192.168.73.20"))


class Flows(unittest.TestCase):
    def test_correct_radio(self):
        for fn in (t_setip.t_b3_25, t_setip.t_b3_29, t_setip.t_b3_34):
            res = run(fn, Radio())
            self.assertEqual(failed(res), [], fn.__name__)
        res = run(t_setip.t_b3_25, Radio())
        self.assertEqual(res["status"], "skip")  # the armed case is a part where TX cannot be armed
        self.assertEqual(run(t_setip.t_b3_29, Radio())["status"], "pass")
        self.assertEqual(run(t_setip.t_b3_34, Radio())["status"], "pass")

    def test_broken_radios_fail(self):
        for broken in ("noreply", "nostore", "nolog"):
            for fn in (t_setip.t_b3_25, t_setip.t_b3_29):
                self.assertEqual(run(fn, Radio(broken))["status"], "fail", (broken, fn.__name__))
        self.assertEqual(run(t_setip.t_b3_34, Radio("mask"))["status"], "fail")

    def test_outside(self):
        res = run(t_setip.t_b3_32, Radio())  # accepts a limited broadcast from outside on a static address
        self.assertEqual(res["status"], "fail")  # P-NET-3 pending: its placeholder is the not-reported case
        self.assertTrue("P-NET-3 pending" in res["reason"])
        self.assertEqual(run(t_setip.t_b3_32, Radio(), {"P-NET-3": "reported"})["status"], "pass")
        self.assertEqual(run(t_setip.t_b3_32, Radio("outside"))["status"], "fail")
        self.assertEqual(run(t_setip.t_b3_32, Radio("nocount"))["status"], "fail")

    def test_outside_not_reported_needs_the_link_local_acceptance(self):
        class R(Radio):
            def setip(self, mac, new, kind, src):  # every Set IP as unicast: own subnet only, any source while link-local
                if not self.inside(src) and not self.ip.startswith("169.254."):
                    self.ignored += 1
                    return []
                return Radio.setip(self, mac, new, "limited", src)
        self.assertEqual(failed(run(t_setip.t_b3_32, R(), {"P-NET-3": "not-reported"})), [])
        self.assertEqual(failed(run(t_setip.t_b3_32, R())), [])  # pending: the placeholder, the same case
        self.assertEqual(failed(run(t_setip.t_b3_32, Radio(), {"P-NET-3": "not-reported"}))[:1],
                         ["from outside, to 255.255.255.255 (destination not reported): no reply (datagrams from port "
                          "1024 in 1 s)"])


class StoredNote(unittest.TestCase):
    """emu run of f1b6ce5 on de0c2e0: after a Set IP, 'reached at .61, while the stored configuration the bench last
    set gives static .60' (8 times, all checks true): the bench's record, not the radio's store."""

    def test_the_record_follows_an_answered_set_ip(self):
        from testbench.mgmt import STORED_KEY
        from testbench.p2 import stored_address_note
        ctx = FakeCtx(Radio())
        ctx.endpoint[STORED_KEY] = {1: b"\x01", 2: bytes([192, 168, 73, 60])}  # the SET_CONFIG of the static start
        self.assertIsNotNone(stored_address_note(ctx.endpoint, "192.168.73.61"))  # the old note
        t_setip.remember(ctx, "192.168.73.61")
        self.assertIsNone(stored_address_note(ctx.endpoint, "192.168.73.61"))
        t_setip.remember(ctx, "0.0.0.0")
        self.assertIsNone(stored_address_note(ctx.endpoint, "192.168.73.10"))


class Radio0121(Radio):
    """0121 (B3.9): a Set IP is applied at once, its store write at most once per 60 s and not while a P2 session
    runs; SET_CONFIG of C-1 cancels a waiting write. GET_CONFIG gives the store. broken="drops": a Set IP within the
    60 s is never stored (0121's alternative (b), not chosen)."""

    def __init__(self, broken=None):
        super().__init__(broken)
        self.t, self.last, self.pending, self.session = 0.0, None, None, False
        self.stored = (self.mode, self.ip, self.mask, self.gw)

    def in_use(self):
        return self.mode, self.ip, self.mask, self.gw

    def try_write(self):
        if self.pending is None or self.session:
            return
        if self.pending == self.stored:
            self.pending = None
        elif self.last is None or self.t - self.last >= 60.0:
            self.stored, self.pending, self.last = self.pending, None, self.t
        elif self.broken == "drops":
            self.pending = None

    def setip(self, mac, new, kind, src):
        r = Radio.setip(self, mac, new, kind, src)
        if r:
            self.pending = self.in_use()
            self.try_write()
        return r

    def set_config(self, ctx, s, *items, on_reply=None):
        st = Radio.set_config(self, ctx, s, *items, on_reply=on_reply)
        self.stored, self.pending = self.in_use(), None
        return st

    def advance(self, dt):
        self.t += dt
        self.try_write()

    def c1(self):
        return self.stored


def run0121(fn, radio):
    class Clock:
        def __init__(self, ctx):
            pass

        def now(self):
            return radio.t

    class SessionHost(FakeHost):
        def start(self, *a, **k):
            radio.session = True

        def stop(self, *a, **k):
            radio.session = False
            radio.try_write()
    return run(fn, radio, host=SessionHost, extra=(mock.patch.object(t_setip, "RadioClock", Clock),
                                                   mock.patch.object(t_setip, "radio_pause", radio.advance)))


class StoreWait0121(unittest.TestCase):
    """emu run of 8301bf17 (tb d2015fd): T-B3-29 and T-B3-34 pass->fail, T-B3-25 skip->fail, as each test's second Set
    IP within 60 s is applied but GET_CONFIG still shows the first address (0121). The stored check now waits."""

    def test_a_0121_radio_passes(self):
        for fn in (t_setip.t_b3_29, t_setip.t_b3_34):
            res = run0121(fn, Radio0121())
            self.assertEqual(failed(res), [], fn.__name__)
            self.assertEqual(res["status"], "pass", fn.__name__)
            self.assertIn("the store write waited", res["reason"])
        res = run0121(t_setip.t_b3_25, Radio0121())
        self.assertEqual(failed(res), [])
        self.assertEqual(res["status"], "skip")  # the armed case is a part where TX cannot be armed

    def test_the_wait_is_bounded(self):
        r = Radio0121()
        run0121(t_setip.t_b3_29, r)
        self.assertLessEqual(r.t, 2 * t_setip.STORE_BY_S)  # two Set IPs: the first stored at once, the second <= 70 s

    def test_a_radio_that_drops_the_deferred_write_fails(self):
        for fn in (t_setip.t_b3_25, t_setip.t_b3_29, t_setip.t_b3_34):
            bad = failed(run0121(fn, Radio0121("drops")))
            self.assertTrue(any("stored within 70 s" in n for n in bad), (fn.__name__, bad))

    def test_the_session_case_is_judged_after_the_session(self):
        class Strict(Radio0121):
            def c1(self):
                assert not self.session, "GET_CONFIG read for the stored check while the P2 session ran"
                return self.stored
        self.assertEqual(failed(run0121(t_setip.t_b3_25, Strict())), [])


if __name__ == "__main__":
    unittest.main()
