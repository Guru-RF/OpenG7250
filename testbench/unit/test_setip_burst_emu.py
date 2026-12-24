"""T-B3-36 on an emulator without state.dump (emu, 6 Dec 2026): the address in use from net.endpoint, the stored one
from GET_CONFIG, the store writes from flash.log's program entries into the store sectors. A fake radio with 0121's
store rule (Radio0121 of test_setip) that logs each store write as program entries; it passes, and a radio that writes
every Set IP at once fails. No network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from contextlib import contextmanager
from unittest import mock

from testbench import core, t_flash, t_mgmt, t_setip, t_update
from testbench.core import Ctx
from unit.test_setip import IN, MAC, OUT, Radio0121

LO, HI = 0x080C0000, 0x08100000


class StoreRadio(Radio0121):
    """Each store write: two program entries 2 ms apart in the store sectors, one entry outside them.
    broken="every": each Set IP written at once (no 60 s rule)."""

    def __init__(self, broken=None):
        super().__init__(None)
        self.every = broken == "every"
        self.ip, self.mode = "192.168.73.60", b"\x01"
        self.stored = (self.mode, self.ip, self.mask, self.gw)
        self.flash: list[dict] = []

    def try_write(self):
        before = self.stored
        if self.every and self.pending is not None and not self.session:
            self.stored, self.pending, self.last = self.pending, None, self.t
        else:
            super().try_write()
        if self.stored != before:
            us = int(self.t * 1e6)
            self.flash += [dict(op="program", address=LO + 0x400, t_us=us),
                           dict(op="program", address=LO + 0x440, t_us=us + 2000),
                           dict(op="program", address=0x08020000, t_us=us)]

    def restart(self):
        self.mode, self.ip, self.mask, self.gw = self.stored
        self.pending = None


class EmuCtx(Ctx):
    def __init__(self, radio):
        super().__init__(dict(radio=dict(ip=radio.ip), hosts=[dict(ip=IN, in_subnet=True), dict(ip=OUT)],
                              fixtures=["net.endpoint", "flash.log", "time.advance"]), {})
        self.r = radio

    def fixture(self, op, /, **a):
        if op == "net.endpoint":
            return dict(radio=dict(ip=self.r.ip), hosts=self.endpoint["hosts"])
        if op == "flash.log":  # the runner's run-wide log; the test reads it through flog (patched)
            return {"entries": [], "count": 0}
        raise AssertionError(op)


class Limit:
    """B3.2, B11.14: discovery replies at most 10 per second per source; the excess dropped and counted."""

    def __init__(self, now, cap=10):
        self.now, self.cap, self.sent, self.drops = now, cap, [], 0

    def take(self, replies: list) -> list:
        out = []
        for d in replies:
            t = self.now()
            self.sent = [x for x in self.sent if t - x < 1.0]
            if self.cap is not None and len(self.sent) >= self.cap:
                self.drops += 1
                continue
            self.sent.append(t)
            out.append(d)
        return out


def run(radio, per_send=0.0, cap=10, inject=False):
    ctx = EmuCtx(radio)
    limit = Limit(lambda: radio.t, cap)
    injected = []  # replies to injected Set IPs, read by the host's next recv
    if inject:
        ctx.endpoint["fixtures"].append("net.inject")
        plain = ctx.fixture

        def fixture(op, /, **a):
            if op != "net.inject":
                return plain(op, **a)
            t0, out = radio.t, []
            for us, hx in zip(a["at_us"], a["payloads"]):
                data = bytes.fromhex(hx)
                radio.t = t0 + us / 1e6
                out.append(int(radio.t * 1e6))
                injected.extend(limit.take(radio.setip(bytes(data[5:11]), ".".join(str(x) for x in data[11:15]),
                                                       "limited", ctx.net.hosts[a["host"]]["ip"])))
            ctx.injects = a
            return {"t_us": out}
        ctx.fixture = fixture

    class BurstHost:
        port = 50999

        def __init__(self, net, idx=0):
            self.src, self.got = ctx.net.hosts[idx]["ip"], []

        def __enter__(self):
            return self

        def __exit__(self, *a):
            return False

        def send(self, port, data, kind):
            ip = ".".join(str(x) for x in data[11:15])
            radio.t += per_send  # the host's own cost per send (the pacing comes from time.sleep, patched)
            self.got += limit.take(radio.setip(bytes(data[5:11]), ip, kind, self.src))

        def recv(self, s, port):
            out, self.got = [(None, d, None) for d in self.got + injected], []
            injected.clear()
            return out

    class Clock:
        def __init__(self, ctx_):
            pass

        def now(self):
            return radio.t

    @contextmanager
    def updating(ctx_, s, restart_at_end=True):
        yield None
        if restart_at_end:
            radio.restart()

    def reread(ctx_):
        ctx_.endpoint["radio"]["ip"] = radio.ip

    patches = [
        mock.patch.object(t_setip, "Host", BurstHost),
        mock.patch.object(t_setip, "reread_endpoint", reread),
        mock.patch.object(t_setip, "wait_reachable", lambda *a, **k: 0.0),
        mock.patch.object(t_setip, "c1", lambda ctx_, s: radio.c1()),
        mock.patch.object(t_setip, "log_mark", lambda ctx_, s: len(radio.log) - 1),
        mock.patch.object(t_setip, "log_since", lambda ctx_, s, n0: radio.log[n0 + 1:]),
        mock.patch.object(t_setip, "mac_of", lambda ctx_: MAC),
        mock.patch.object(t_setip, "disc_drops", lambda ctx_, s: limit.drops),
        mock.patch.object(t_setip, "RadioClock", Clock),
        mock.patch.object(core, "RadioClock", Clock),  # arrived() imports it from core
        mock.patch.object(t_setip.time, "sleep", lambda dt: setattr(radio, "t", radio.t + dt)),
        mock.patch.object(t_mgmt, "secret_of", lambda ctx_: b"s" * 32),
        mock.patch.object(t_update, "updating", updating),
        mock.patch.object(t_update, "advance", lambda ctx_, s: radio.advance(s)),
        mock.patch.object(t_flash, "store_range", lambda u: (LO, HI)),
        mock.patch.object(t_flash, "flog", lambda ctx_, first=0: list(radio.flash[first:])),
        mock.patch.dict(core.REGISTRY, {"T-X": t_setip.t_b3_36}),
    ]
    for p in patches:
        p.start()
    try:
        return core.run_one("T-X", ctx), ctx
    finally:
        for p in reversed(patches):
            p.stop()


def failed(res):
    return [c["name"] for c in res.get("checks", []) if not c["ok"]]


class WriteTimes(unittest.TestCase):
    def test_entries_close_together_are_one_write_and_only_the_store_counts(self):
        e = [dict(op="program", address=LO, t_us=10), dict(op="program", address=LO + 64, t_us=5_000),
             dict(op="program", address=LO + 96, t_us=40_000),
             dict(op="erase", address=LO, t_us=2_000_000), dict(op="program", address=0x08020000, t_us=3_000_000),
             dict(op="program", address=hex(HI - 32), t_us=61_000_000)]
        self.assertEqual(t_setip.write_times(e, LO, HI), [10, 40_000, 61_000_000])


class BurstOnEmulator(unittest.TestCase):
    def test_every_set_ip_answered_fails(self):
        """The 5a33f2a7 count: 10 replies to the 20 is the rate limit of B3.2 (B3.9: only the reply is dropped); a
        radio answering all 20 within 1 s breaks it."""
        res, _ = run(StoreRadio(), cap=None)
        self.assertTrue(any("within the rate limit" in n for n in failed(res)), failed(res))

    def test_the_burst_injected_in_emulated_time(self):
        """openg7250, 14 Dec (ek31): host pacing shifted the burst up to 21.4 ms of radio time; with net.inject the 20
        Set IPs are placed PACE_S apart exactly, in one call, and judged as before."""
        res, ctx = run(StoreRadio(), inject=True)
        self.assertEqual((res["status"], failed(res)), ("pass", []), res)
        a = ctx.injects
        self.assertEqual(len(a["payloads"]), 20)
        gaps = {y - x for x, y in zip(a["at_us"], a["at_us"][1:])}
        self.assertEqual(gaps, {int(t_setip.PACE_S * 1e6)})
        self.assertEqual(a["to_port"], 1024)

    def test_the_replies_capped_at_10_pass(self):
        res, _ = run(StoreRadio())
        self.assertEqual(failed(res), [])
        names = [c["name"] for c in res["checks"]]
        self.assertTrue(any("answered or its reply dropped and counted" in n for n in names), names)

    def test_a_radio_with_0121_passes(self):
        r = StoreRadio()
        res, ctx = run(r)
        self.assertEqual(failed(res), [])
        self.assertEqual(res["status"], "pass", res)
        self.assertEqual(ctx.endpoint["radio"]["ip"], "192.168.73.60", "the start address put back")

    def test_a_host_too_slow_for_the_burst_is_a_part(self):
        # 443dcf0c: the 20 Set IPs took 1.99 s of radio time; a host that cannot make the burst within 1 s says so
        res, ctx = run(StoreRadio(), per_send=0.07)
        self.assertEqual(failed(res), [])
        self.assertEqual(res["status"], "skip", res)
        self.assertTrue(any("the burst within 1 s" in p for p in ctx.parts), ctx.parts)

    def test_a_radio_that_writes_every_set_ip_fails(self):
        res, _ = run(StoreRadio(broken="every"))
        bad = failed(res)
        self.assertIn("at most one Set IP store write in the burst (0121)", bad)

    def test_the_burst_goes_to_the_limited_broadcast(self):
        r = StoreRadio()
        kinds = []
        orig = r.setip
        r.setip = lambda mac, new, kind, src: kinds.append(kind) or orig(mac, new, kind, src)
        run(r)
        self.assertEqual(set(kinds), {"limited"})


class CatalogueNeeds(unittest.TestCase):
    """emu 9 Dec: no state.dump will be built; the row declares the emulator's way, so the runner runs it."""

    def test_needs_the_emulator_way_not_state_dump(self):
        import json
        from pathlib import Path
        cat = json.loads((Path(__file__).resolve().parents[1] / "catalogue" / "catalogue.json").read_text())
        row = next(t for t in cat["tests"] if t["id"] == "T-B3-36")
        self.assertNotIn("state.dump", row["needs"])
        for n in ("net.endpoint", "flash.log", "time.advance"):
            self.assertIn(n, row["needs"])

    def test_timeout_covers_its_own_waits(self):
        # count of 13fca427: the runner's default 30 s cut it twice ('timeout: 30.0 s emulated')
        import json
        from pathlib import Path
        from testbench import t_setip as S
        cat = json.loads((Path(__file__).resolve().parents[1] / "catalogue" / "catalogue.json").read_text())
        row = next(t for t in cat["tests"] if t["id"] == "T-B3-36")
        waits = 2 * (S.SETIP_GAP_S + 1) + 3 * S.MOVE_S + 2 * 40  # two advances, three moves, a RESTART's move and reach
        self.assertGreaterEqual(row.get("timeout_s", 30), waits + 20)


if __name__ == "__main__":
    unittest.main()
