"""The management client against a fake radio on a socket pair (no network, no ports): reply
matching on a fast stream, A1.4 retransmission, the 16 s window of 0069 in radio time, and what
the bench says when a request has no reply. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import hashlib
import json
import socket
import struct
import threading
import time
import unittest

from testbench import core, mgmt
from testbench.mgmt import CMD, MAGIC, Mgmt, parse
from testbench.t_a2 import limited_floor
from testbench.update import Updater, block_payload, header, image, parse_package

NAME = {v: k for k, v in CMD.items()}


def reply(req: bytes, status: int = 0, payload: bytes = b"") -> bytes:
    h = parse(req)
    return struct.pack(">IBBBBIHHH", MAGIC, 1, 0, 2, 0, h["id"], h["cmd"], status, len(payload)) + payload


class FakeSock:
    """sendto() hands the datagram to the radio; what the radio sends is read back here."""

    def __init__(self, radio):
        self.a, self.b = socket.socketpair(socket.AF_UNIX, socket.SOCK_DGRAM)
        self.radio = radio

    def fileno(self):
        return self.a.fileno()

    def sendto(self, d, addr):
        self.radio(d, self.b.send)

    def recvfrom(self, n):
        return self.a.recv(n), ("radio", 7251)

    def close(self):
        self.a.close()
        self.b.close()

    __del__ = close


class FakeNet:
    def dest(self, p, kind):
        return ("radio", p)

    def radio_port(self, src):
        return src[1]


class SlowClock:
    """Radio time at `rate` of wall time, as an emulator during an erase."""
    emu = True

    def __init__(self, rate):
        self.rate, self.t0 = rate, time.monotonic()

    def now(self):
        return (time.monotonic() - self.t0) * self.rate


def client(radio, clock=None):
    m = object.__new__(Mgmt)
    m.net, m.rid, m.s = FakeNet(), 100, FakeSock(radio)
    m.clock = clock
    return m


class FastStream(unittest.TestCase):
    def test_275_blocks_with_duplicates_and_strays(self):
        """A radio that answers at once, sends every reply twice and a stray one before it: no block
        may be reported unanswered and none executed with another's reply."""
        got = []

        def radio(d, send):
            h = parse(d)
            if NAME[h["cmd"]] == "GET_CHALLENGE":
                p = b"c" * 16
            else:
                n = struct.unpack(">I", d[18:22])[0]
                got.append(n)
                p = struct.pack(">II", n, n + 1)
            send(reply(d, 0, b"stray")[:8] + struct.pack(">I", 7) + reply(d)[12:])  # an earlier id
            send(reply(d, 0, p))
            send(reply(d, 0, p))
        c = client(radio)
        u = Updater(c, b"s" * 32)
        c.pace = 0  # the test is of the matching, not the pacing
        self.assertEqual(u.blocks(image(275 * 512)), (0, 275))
        self.assertEqual(got, list(range(275)))
        self.assertEqual(c.why, "")

    def test_block_reply_belongs_to_its_request(self):
        c = client(lambda d, send: send(reply(d, 0, b"x" * 16)))
        u = Updater(c, b"s" * 32)
        c.pace = 0
        for k in range(50):
            r = u.req("UPDATE_BLOCK", block_payload(k, b"d" * 512))
            self.assertEqual(r["id"], c.rid)


class Windows(unittest.TestCase):
    def radio(self, after_sends, seen):
        def r(d, send):
            h = parse(d)
            if NAME[h["cmd"]] == "GET_CHALLENGE":
                return send(reply(d, 0, b"c" * 16))
            seen.append(d)
            if len(seen) == after_sends:
                send(reply(d, 0))
        return r

    def test_flash_request_goes_on_after_5_retransmissions(self):
        seen = []
        c = client(self.radio(8, seen))
        r = mgmt.authed_retransmit(c, "UPDATE_BLOCK", b"s" * 32, b"p")
        self.assertEqual(r and r["status"], 0)
        self.assertEqual(len(set(seen)), 1, "a retransmission is the same bytes")

    def test_other_request_stops_after_5(self):
        seen = []
        c = client(self.radio(99, seen))
        self.assertIsNone(mgmt.authed_retransmit(c, "UPDATE_VERIFY", b"s" * 32))
        self.assertEqual(len(seen), 6)
        self.assertIn("no reply to UPDATE_VERIFY in 6 sends", c.why)

    def test_window_counts_radio_time(self):
        """At a fifth of real time a 1 s window lasts 5 s of wall time: a reply at 3 s is taken."""
        t0 = time.monotonic()

        def radio(d, send):
            if time.monotonic() - t0 > 3:
                send(reply(d, 0))
        c = client(radio, SlowClock(0.2))
        r = mgmt.send_retransmit(c, mgmt.build(CMD["UPDATE_BLOCK"], b"p", 5), window=1.0)
        self.assertEqual(r and r["status"], 0)

    def test_retransmissions_500_ms_of_radio_time_apart(self):
        times, clk = [], SlowClock(0.25)
        c = client(lambda d, send: times.append(clk.now()), clk)
        self.assertIsNone(mgmt.send_retransmit(c, mgmt.build(CMD["UPDATE_BLOCK"], b"p", 5), window=1.5))
        self.assertTrue(all(b - a >= 0.45 for a, b in zip(times, times[1:])), times)
        self.assertGreaterEqual(times[-1] - times[0], 1.0)

    def test_reply_during_the_slow_wait_is_taken(self):
        def radio(d, send):
            threading.Timer(0.9, lambda: send(reply(d, 55))).start()  # after the 0.5 s wall wait
        c = client(radio, SlowClock(0.1))
        r = mgmt.send_retransmit(c, mgmt.build(CMD["UPDATE_BLOCK"], b"p", 5), window=16)
        self.assertEqual(r and r["status"], 55)

    def test_refused_challenge_is_named(self):
        c = client(lambda d, send: send(reply(d, 34)))
        self.assertIsNone(mgmt.authed_retransmit(c, "UPDATE_BLOCK", b"s" * 32))
        self.assertEqual(c.why, "UPDATE_BLOCK not sent: GET_CHALLENGE answered 34")


class Pacing(unittest.TestCase):
    def test_under_20_per_second_of_radio_time(self):
        clk, times = SlowClock(0.3), []

        def radio(d, send):
            times.append(clk.now())
            send(reply(d, 0))
        c = client(radio, clk)
        c.pace = 18
        for k in range(45):
            c.req("IDENTIFY")
        worst = max(len([t for t in times if a <= t < a + 1.0]) for a in times)
        self.assertLessEqual(worst, 18)
        self.assertGreater(times[-1] - times[0], 1.5)

    def test_a_late_arrival_does_not_let_a_19th_in(self):
        """The flake of 30 Nov (bcb6afa's clean extract, load 7): the pacing judged each request by a radio time taken
        before it was sent. A request that reached the radio later than that time (host load) let one more in within
        a radio second. Here every 36th request is held 80 ms of host time on its way, the one 18 after it not."""
        clk, times = SlowClock(0.3), []
        n = [0]

        def radio(d, send):
            n[0] += 1
            if n[0] % 36 == 1:  # request k held, request k + 18 not
                time.sleep(0.08)  # on its way to the radio: arrives later than when the client let it go
            times.append(clk.now())
            send(reply(d, 0))
        c = client(radio, clk)
        c.pace = 18
        for k in range(40):
            c.req("IDENTIFY")
        worst = max(len([t for t in times if a <= t < a + 1.0]) for a in times)
        self.assertLessEqual(worst, 18)


class Fixture(unittest.TestCase):
    def test_op_as_an_argument(self):
        """flash.fault has its own `op` argument."""
        srv = socket.socketpair()
        seen = {}

        def serve():
            f = srv[1].makefile("rw")
            seen.update(json.loads(f.readline()))
            f.write(json.dumps({"ok": True, "value": 1}) + "\n")
            f.flush()
        threading.Thread(target=serve, daemon=True).start()
        ctx = core.Ctx(dict(radio=dict(ip="127.0.0.1"), fixtures=["flash.fault"], control=dict(address="x:1")))
        real = core.socket.create_connection
        core.socket.create_connection = lambda *a, **k: srv[0]
        try:
            self.assertEqual(ctx.fixture("flash.fault", op="erase", flag="PGSERR"), 1)
        finally:
            core.socket.create_connection = real
        self.assertEqual(seen, {"op": "flash.fault", "args": {"op": "erase", "flag": "PGSERR"}})


class Clock(unittest.TestCase):
    def test_counts_across_a_power_cycle(self):
        class Ctx:
            endpoint = dict(fixtures=["hw.observe"])
            ts = [5_000_000, 6_000_000, 200_000, 700_000]

            def fixture(self, op):
                return dict(t_us=self.ts.pop(0))
        k = core.RadioClock(Ctx())
        a = k.now()
        self.assertAlmostEqual(k.now() - a, 1.0)
        self.assertAlmostEqual(k.now() - a, 1.2)
        self.assertAlmostEqual(k.now() - a, 1.7)

    def test_wall_clock_on_the_model(self):
        class Ctx:
            endpoint = dict(kind="refmodel", fixtures=["hw.observe"], model={})
        self.assertFalse(core.RadioClock(Ctx()).emu)

    def test_an_emulator_with_a_proposed_list_still_reads_as_an_emulator(self):
        """1 Dec: emu's model.proposed block made the bench take the emulator for the model (a "model" key), so every
        radio-time wait ran in host time. The model is known by its kind only."""
        for ep in (dict(kind="emulator", fixtures=["hw.observe"], emulator=dict(proposed=["0104"])),
                   dict(kind="emulator", fixtures=["hw.observe"], model=dict(proposed=["0104"]))):
            class Ctx:
                endpoint = ep
            self.assertTrue(core.RadioClock(Ctx()).emu, ep)
            self.assertFalse(core.is_model(ep), ep)
        self.assertTrue(core.is_model(dict(kind="refmodel")))

    def test_the_proposed_list_from_the_emulator_or_the_model(self):
        """tb/proposed: emulator.proposed (emu ed2e14e) or model.proposed, whichever the target gives."""
        from testbench import t_flash, t_proposed

        class Ctx:
            def __init__(self, ep):
                self.endpoint = ep
        # accepted 5 Dec 2026: every accepted decision is in force on every target, listed or not; a decision still
        # proposed is in force where the emulator or the model lists it
        for ep in (dict(kind="emulator", emulator=dict(proposed=["0104", "0999"])),
                   dict(kind="refmodel", model=dict(proposed=["0104", "0999"]))):
            self.assertEqual(core.proposed_list(ep), list(core.ACCEPTED) + ["0999"])
            self.assertTrue(t_flash.proposed_on(Ctx(ep), "0999") and t_proposed.proposed(Ctx(ep), "0088"))
            self.assertFalse(t_flash.proposed_on(Ctx(ep), "0998"))
        self.assertEqual(core.proposed_list(dict(kind="emulator")), list(core.ACCEPTED))
        self.assertTrue(t_flash.proposed_on(Ctx({}), "0110"), "accepted: in force with no list at all")
        self.assertFalse(core.is_model(dict(kind="radio", model={})))


class NoticeFloor(unittest.TestCase):
    def test_the_fw_e518331_case(self):
        w = list(range(0, 1_310_001, 10_000))  # 1.310 s of writes
        self.assertEqual(limited_floor(w), 11)  # a 110 ms limiter lets 12 through, less one for the edges
        self.assertLessEqual(limited_floor(w), 12)  # the radio's 12 answers pass; the old bound was 13

    def test_never_more_than_the_span_allows(self):
        for step in (5_000, 30_000, 80_000, 130_000):
            w = list(range(0, 3_000_000, step))
            sent, last = 0, None  # a correct radio with exactly 100 ms
            for t in w:
                if last is None or t - last >= 100_000:
                    sent, last = sent + 1, t
            self.assertLessEqual(limited_floor(w), sent, step)

    def test_a_radio_that_shares_one_limit_fails(self):
        w = list(range(0, 3_000_000, 10_000))
        self.assertGreater(limited_floor(w), 15)  # half the rate (one limit for both) is below it


class PackageFile(unittest.TestCase):
    def test_annex_m(self):
        img = image(700)
        h = header(len(img), hashlib.sha256(img).digest(), version=(0, 2, 0), slot=2)
        self.assertEqual(parse_package(h + img)[1], img)
        for bad in (h + img + b"\0", (h + img)[:-1], h[:50] + b"\0\1" + h[52:] + img, b"X" + h[1:] + img,
                    h + img[:-1] + bytes([img[-1] ^ 1]), h[:40]):
            with self.assertRaises(ValueError):
                parse_package(bad)


class StatsRetransmit(unittest.TestCase):
    """stats(): a GET_STATS lost in a socket borrow is covered by the A1.4 retransmission (T-A1-95)."""

    def test_one_lost_reply(self):
        from testbench import mgmt

        class C:
            clock, why, sends = None, "", 0

            def next_id(self):
                return 7

            def raw(self, data, timeout):
                self.sends += 1
                if self.sends == 1:
                    return []  # the borrow: no answer
                payload = bytes([5]) + b"hp_rx" + (3).to_bytes(8, "big")
                return [dict(status=0, payload=payload, id=7)]
        c = C()
        self.assertEqual(mgmt.stats(c), {"hp_rx": 3})
        self.assertEqual(c.sends, 2)


class StalledClock(unittest.TestCase):
    """send_retransmit: where the radio's clock stands still, the wall cap ends the wait and the reason says so,
    not "no reply" (T-A1-94 in the third trial: 0.0 s of radio time in 96 s wall)."""

    def run_it(self, step_radio):
        from unittest import mock
        wall = [0.0]
        radio = [0.0]

        class Clock:
            emu = True

            def now(self):
                return radio[0]

        class C:
            clock, stale = Clock(), 0

            def raw(self, data, timeout):
                wall[0] += timeout
                radio[0] += step_radio * timeout
                return []

            def listen(self, data, timeout):
                wall[0] += timeout
                radio[0] += step_radio * timeout
                return None
        c = C()
        with mock.patch.object(mgmt.time, "monotonic", lambda: wall[0]):
            self.assertIsNone(mgmt.send_retransmit(c, b"x", window=16.0, what="GET_CHALLENGE"))
        return c.why

    def test_stalled_clock_names_the_wall_cap(self):
        why = self.run_it(0.0)
        self.assertIn("the radio's clock advanced only 0.0 s", why)
        self.assertIn("wall cap", why)
        self.assertNotIn("no reply to", why)

    def test_a_running_clock_is_no_reply(self):
        self.assertTrue(self.run_it(1.0).startswith("no reply to GET_CHALLENGE"))


class BurstOnRadioTime(unittest.TestCase):
    """T-A1-26 (burst): the replies counted in the first 0.8 s of radio time, read on the radio's clock (emu's timing
    re-audit, 5 Dec); a host-time window would count fewer of them on a slow emulator and could count 0."""

    def test_a_slow_radio_clock_counts_every_reply_of_its_first_radio_second(self):
        from unittest import mock
        from testbench import t_mgmt as T
        state = {"w": 0.0, "replies": [0.1 * k for k in range(16)]}  # host times: 0 to 1.5 s

        class Clock:
            def now(self):
                return state["w"] * 0.1  # the radio at a tenth of host speed

        class Sock:
            def sendto(self, data, dest):
                pass

            def recvfrom(self, n):
                state["replies"].pop(0)
                return b"r", ("192.0.2.1", 7251)

        class C:
            def __init__(self):
                self.s, self.clock, self.port = Sock(), Clock(), 50000

            def __enter__(self):
                return self

            def __exit__(self, *a):
                pass

        def select(r, w, x, t):
            due = state["replies"][0] if state["replies"] else None
            if due is not None and due <= state["w"] + t:
                state["w"] = max(state["w"], due)
                return ([r[0]], [], [])
            state["w"] += t
            return ([], [], [])
        ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "192.0.2.1"}, "fixtures": []})
        ctx.got = lambda v, *a: v or {}
        with mock.patch.object(T, "m", lambda c: C()), mock.patch("select.select", select), \
                mock.patch.object(T.time, "monotonic", lambda: state["w"]), \
                mock.patch("testbench.mgmt.stats", lambda c: {"status": 0}):
            T.burst(ctx, 16)
        chk = next(c for c in ctx.checks if "at most 20 replies" in c["name"])
        self.assertTrue(chk["ok"], chk)
        self.assertIn("16 replies", chk["detail"])


if __name__ == "__main__":
    unittest.main()
