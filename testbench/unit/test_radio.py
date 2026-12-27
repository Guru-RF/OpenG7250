"""The radio target (testbench/radio.py): the M3 selection, the TX guard of B10.1 on real loopback sockets, the
verdict of a test with a refusal, the preflight, the plan, and a dry run through the command line that writes
the same result file as `run`. No radio, no model: datagrams go to a local socket of this test.
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import argparse
import json
import socket
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from testbench import __main__ as cli
from testbench import core, radio
from testbench.p2 import ATU_TUNE, CAP_REQUEST, PORT_HP, PORT_REG, TX_ARM, TX_MODE_CLASS, high_priority, regs


class Selection(unittest.TestCase):
    def test_the_58_are_the_needs_radio_tests_of_a3_and_b11(self):
        with tempfile.TemporaryDirectory() as d:
            out = Path(d) / "m3.json"
            a = argparse.Namespace(target="needs-radio", include_also=False, scope="v1.0", section=["A3", "B11"],
                                   implemented=False, boot="per-test", o=str(out))
            with mock.patch("sys.stderr"):
                cli.cmd_list(a)
            ids = [t["id"] for t in json.loads(out.read_text())["tests"]]
        self.assertEqual(len(ids), 58)  # spec 06f58d88: T-A3-82 (0147); 27 Dec: T-A3-82 an emulator row (cpu.stall)
        self.assertEqual(sum(i.startswith("T-A3-") for i in ids), 50)
        self.assertNotIn("T-A3-82", ids)
        self.assertEqual(sum(i.startswith("T-B11-") for i in ids), 8)


class Requests(unittest.TestCase):
    """B10.1: PTT, CWX dot or dash with CWX selected, ATU_TUNE; B10.2: the arm."""

    def test_high_priority(self):
        t = radio.tx_request
        self.assertIsNone(t(PORT_HP, high_priority(run=True)))
        self.assertIsNone(t(PORT_HP, high_priority(run=False)))
        self.assertIn("PTT", t(PORT_HP, high_priority(ptt=True)))
        self.assertIn("PTT", t(PORT_HP, high_priority(ptt=True)[:5]))  # truncated (T-B11-02): still not sent
        self.assertIn("CWX", t(PORT_HP, high_priority(cwx=0b011)))
        self.assertIn("CWX", t(PORT_HP, high_priority(cwx=0b101)))
        self.assertIsNone(t(PORT_HP, high_priority(cwx=0b001)))  # CWX selected, no paddle
        self.assertIsNone(t(PORT_HP, high_priority(cwx=0b110)))  # paddles without CWX selected
        self.assertIsNone(t(1026, high_priority(ptt=True)))  # not the High Priority port

    def test_registers(self):
        self.assertIn("ATU_TUNE", radio.tx_request(PORT_REG, regs([(TX_MODE_CLASS, 1), (ATU_TUNE, 1)])))
        self.assertIsNone(radio.tx_request(PORT_REG, regs([(ATU_TUNE, 0)])))  # the abort is no request
        self.assertIsNone(radio.tx_request(PORT_REG, regs([(CAP_REQUEST, 1)])))
        self.assertIn("TX_ARM", radio.arm_request(PORT_REG, regs([(TX_ARM, 0x1234)])))
        self.assertIsNone(radio.arm_request(PORT_REG, regs([(CAP_REQUEST, 1)])))

    def test_radio_port_through_the_endpoint_maps(self):
        ep = {"radio": {"ip": "127.0.0.1", "connect": {"1027": "127.0.0.1:17027"},
                        "former": {"ip": "x", "connect": {"7250": "127.0.0.1:17550"}}},
              "broadcast": {"send_to": {"limited": {"1024": "127.0.0.1:17924"}}}}
        self.assertEqual(radio.radio_port(ep, ("127.0.0.1", 17027)), 1027)
        self.assertEqual(radio.radio_port(ep, ("127.0.0.1", 17550)), 7250)
        self.assertEqual(radio.radio_port(ep, ("127.0.0.1", 17924)), 1024)
        self.assertEqual(radio.radio_port(ep, ("192.168.73.50", 1027)), 1027)  # no mapping: the spec port


class Loopback:
    """A local receiver standing in for the radio's ports 1027 and 7250 (both mapped through radio.connect)."""

    def __enter__(self):
        self.rx = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        self.rx.bind(("127.0.0.1", 0))
        self.rx.settimeout(0.2)
        a = f"127.0.0.1:{self.rx.getsockname()[1]}"
        self.ep = {"kind": "refmodel", "radio": {"ip": "127.0.0.1", "connect": {"1027": a}}, "hosts": []}
        self.reg = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        self.reg.bind(("127.0.0.1", 0))
        self.reg.settimeout(0.2)
        self.ep["radio"]["connect"]["7250"] = f"127.0.0.1:{self.reg.getsockname()[1]}"
        self.tx = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        return self

    def dest(self, port):
        h, p = self.ep["radio"]["connect"][str(port)].rsplit(":", 1)
        return h, int(p)

    def got(self, s):
        try:
            return s.recv(4096)
        except socket.timeout:
            return None

    def __exit__(self, *a):
        for s in (self.rx, self.reg, self.tx):
            s.close()


class GuardOnSockets(unittest.TestCase):
    def test_refused_requests_never_leave_the_host(self):
        with Loopback() as lb, radio.Guard(lb.ep) as g:
            g.begin("T-X", {}, [])
            lb.tx.sendto(high_priority(run=True), lb.dest(1027))
            self.assertIsNotNone(lb.got(lb.rx))
            for pkt in (high_priority(ptt=True), high_priority(cwx=0b011)):
                with self.assertRaises(radio.TxRefused):
                    lb.tx.sendto(pkt, lb.dest(1027))
                self.assertIsNone(lb.got(lb.rx))
            with self.assertRaises(radio.TxRefused):
                lb.tx.sendto(regs([(ATU_TUNE, 1)]), lb.dest(7250))
            self.assertIsNone(lb.got(lb.reg))
            lb.tx.sendto(regs([(TX_ARM, 1)]), lb.dest(7250))  # an arm alone passes by default
            self.assertIsNotNone(lb.got(lb.reg))
            self.assertEqual(len(g.refused), 3)
        with Loopback() as lb:  # uninstalled: nothing is checked any more
            lb.tx.sendto(high_priority(ptt=True), lb.dest(1027))
            self.assertIsNotNone(lb.got(lb.rx))

    def test_no_arm_refuses_the_arm(self):
        with Loopback() as lb, radio.Guard(lb.ep, radio.Policy(allow_arm=False)) as g:
            g.begin("T-X", {}, [])
            with self.assertRaises(radio.TxRefused):
                lb.tx.sendto(regs([(TX_ARM, 1)]), lb.dest(7250))
            self.assertIsNone(lb.got(lb.reg))

    def test_keying_needs_the_flag_the_dummy_load_and_the_pending_set(self):
        cases = [(radio.Policy(allow_key=True), {"P-RF-3": 1}, "dummy load"),
                 (radio.Policy(allow_key=True, dummy_load=True), {}, "pending P-RF-3 not set"),
                 (radio.Policy(dummy_load=True), {"P-RF-3": 1}, "no --allow-key")]
        for policy, params, why in cases:
            with Loopback() as lb, radio.Guard(lb.ep, policy) as g:
                g.begin("T-X", params, ["P-RF-3"])
                with self.assertRaises(radio.TxRefused) as e:
                    lb.tx.sendto(high_priority(ptt=True), lb.dest(1027))
                self.assertIn(why, str(e.exception))
        with Loopback() as lb, radio.Guard(lb.ep, radio.Policy(allow_key=True, dummy_load=True)) as g:
            g.begin("T-X", {"P-RF-3": 1}, ["P-RF-3"])
            lb.tx.sendto(high_priority(ptt=True), lb.dest(1027))
            self.assertIsNotNone(lb.got(lb.rx))
            self.assertEqual(g.sent_keys, [("T-X", "PTT (High Priority byte 4 bit [1])")])

    def test_a_connected_socket_send_sendall_and_sendmsg(self):
        with Loopback() as lb, radio.Guard(lb.ep) as g:
            g.begin("T-X", {}, [])
            c = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
            try:
                c.connect(lb.dest(1027))
                c.send(high_priority(run=True))
                self.assertIsNotNone(lb.got(lb.rx))
                for go in (lambda: c.send(high_priority(ptt=True)), lambda: c.sendall(high_priority(ptt=True)),
                           lambda: c.sendmsg([high_priority(ptt=True)[:4], high_priority(ptt=True)[4:]])):
                    with self.assertRaises(radio.TxRefused):
                        go()
                    self.assertIsNone(lb.got(lb.rx))
            finally:
                c.close()
            with self.assertRaises(radio.TxRefused):  # sendmsg with an address
                lb.tx.sendmsg([regs([(ATU_TUNE, 1)])], [], 0, lb.dest(7250))
            self.assertIsNone(lb.got(lb.reg))
            self.assertEqual(len(g.refused), 4)

    def test_an_unknown_destination_is_judged_as_either_port(self):
        g = radio.Guard({"radio": {"ip": "192.0.2.1"}})
        g.begin("T-X", {}, [])
        for pkt in (high_priority(ptt=True), regs([(ATU_TUNE, 1)])):
            with self.assertRaises(radio.TxRefused):
                g.check(None, pkt)
        g.check(None, high_priority(run=True))

    def test_a_raw_socket_sends_nothing_and_a_stream_passes(self):
        class Raw:
            type = socket.SOCK_RAW
        with radio.Guard({"radio": {"ip": "192.0.2.1"}}) as g:
            g.begin("T-X", {}, [])
            for m, args in (("sendto", (b"x", ("192.0.2.1", 1027))), ("send", (b"x",)), ("sendall", (b"x",)),
                            ("sendmsg", ([b"x"],))):
                with self.assertRaises(radio.TxRefused):
                    getattr(socket.socket, m)(Raw(), *args)
            a, b = socket.socketpair()
            try:
                a.sendall(high_priority(ptt=True))  # a stream socket (the fixture control socket) is no radio port
                self.assertEqual(len(b.recv(4096)), 1444)
            finally:
                a.close()
                b.close()

    def test_uninstall_restores_every_send_method(self):
        before = {m: getattr(socket.socket, m) for m in radio.Guard.SEND_METHODS}
        with radio.Guard({}):
            self.assertTrue(all(getattr(socket.socket, m) is not before[m] for m in before))
        self.assertEqual({m: getattr(socket.socket, m) for m in before}, before)
        self.assertFalse(any(m in vars(socket.socket) for m in ("sendto", "send", "sendmsg")))

    def test_the_bench_has_no_other_send_path(self):
        src = Path(radio.__file__).parent
        bad = []
        for f in sorted(src.glob("*.py")):
            if f.name == "radio.py":
                continue
            text = f.read_text()
            bad += [f"{f.name}: {w}" for w in ("import _socket", "_socket.", "os.write(", "SOCK_RAW", "sendfile(")
                    if w in text]
        self.assertEqual(bad, [])

    def test_one_guard_at_a_time(self):
        with radio.Guard({}):
            with self.assertRaises(RuntimeError):
                radio.Guard({}).install()


class Verdicts(unittest.TestCase):
    def run_test(self, fn):
        with Loopback() as lb, radio.Guard(lb.ep) as g, mock.patch.dict(core.REGISTRY, {"T-X": fn}):
            return radio.run_one(g, "T-X", core.Ctx(lb.ep), []), lb

    def test_a_refusal_after_checks_is_no_pass(self):
        def fn(ctx):
            ctx.check("unkeyed state read", True)
            ctx.net  # noqa: B018
            s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
            try:
                s.sendto(high_priority(ptt=True), ctx.net.dest(1027))
            finally:
                s.close()
            ctx.check("keyed", True)
        r, _ = self.run_test(fn)
        self.assertEqual(r["status"], "skip")
        self.assertIn("TX guard", r["reason"])
        self.assertEqual(r["reason"].count("TX guard"), 1, r["reason"])
        self.assertEqual([c["name"] for c in r["checks"]], ["unkeyed state read"])

    def test_a_test_that_swallows_the_refusal_still_does_not_pass(self):
        def fn(ctx):
            s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
            try:
                s.sendto(high_priority(ptt=True), ctx.net.dest(1027))
            except Exception:  # noqa: BLE001 - a test that carries on
                pass
            finally:
                s.close()
            ctx.check("no RF seen", True)
        r, _ = self.run_test(fn)
        self.assertEqual(r["status"], "skip")
        self.assertIn("TX guard refused PTT", r["reason"])

    def test_a_failed_check_still_fails(self):
        def fn(ctx):
            ctx.check("state", False, "wrong")
            s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
            try:
                s.sendto(high_priority(ptt=True), ctx.net.dest(1027))
            finally:
                s.close()
        r, _ = self.run_test(fn)
        self.assertEqual(r["status"], "fail")
        self.assertIn("TX guard", r["reason"])

    def test_without_a_request_the_verdict_is_untouched(self):
        def fn(ctx):
            s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
            try:
                s.sendto(high_priority(run=True), ctx.net.dest(1027))
            finally:
                s.close()
            ctx.check("ok", True)
        r, _ = self.run_test(fn)
        self.assertEqual(r["status"], "pass")


class Preflight(unittest.TestCase):
    def test_cases(self):
        p = radio.preflight
        ep = {"kind": "radio", "radio": {"ip": "192.168.73.50"}}
        self.assertEqual(p(ep, radio.Policy(), False), [])
        self.assertTrue(p(ep, radio.Policy(), True))  # a dry run never on the radio
        self.assertEqual(p(dict(ep, kind="refmodel"), radio.Policy(), True), [])
        self.assertTrue(p(dict(ep, kind="refmodel"), radio.Policy(), False))
        self.assertTrue(p(ep, radio.Policy(allow_key=True), False))  # no dummy load confirmed
        self.assertEqual(p(ep, radio.Policy(allow_key=True, dummy_load=True), False), [])
        self.assertTrue(p({"kind": "radio", "radio": {}}, radio.Policy(), False))


class Plan(unittest.TestCase):
    def test_plan(self):
        with mock.patch.dict(core.REGISTRY, {"T-X": lambda c: None, "T-Y": lambda c: None}, clear=False):
            rows = radio.plan([{"id": "T-X", "needs": ["sensor.set"], "tx_part": True, "params": {"pending": ["P-RF-3"]}},
                               {"id": "T-Y", "needs": [], "tx_part": False},
                               {"id": "T-NOPE-1"}], {"fixtures": []}, radio.Policy(), {})
        self.assertEqual(rows[0]["at_most"], "skip or blocked")
        self.assertIn("sensor.set", rows[0]["why"])
        self.assertIn("P-RF-3", rows[0]["why"])
        self.assertIn("TX part refused", rows[0]["why"])
        self.assertEqual(rows[1], {"id": "T-Y", "at_most": "pass"})
        self.assertEqual(rows[2]["at_most"], "skip")


class DryRunCommand(unittest.TestCase):
    def go(self, kind, *extra):
        with Loopback() as lb, tempfile.TemporaryDirectory() as d:
            ep = dict(lb.ep, kind=kind)
            Path(d, "ep.json").write_text(json.dumps(ep))

            def keyer(ctx):
                ctx.check("before the key", True)
                s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
                try:
                    s.sendto(high_priority(ptt=True), ctx.net.dest(1027))
                finally:
                    s.close()

            def quiet(ctx):
                ctx.check("ok", True)
            argv = ["testbench", "radio", "--endpoint", str(Path(d, "ep.json")), "--test", "T-K", "--test", "T-Q",
                    "-o", str(Path(d, "r.json")), *extra]
            with mock.patch("sys.argv", argv), mock.patch("sys.stdout"), mock.patch("sys.stderr"), \
                    mock.patch.dict(core.REGISTRY, {"T-K": keyer, "T-Q": quiet}):
                rc = cli.main()
            doc = json.loads(Path(d, "r.json").read_text()) if Path(d, "r.json").exists() else None
            got = lb.got(lb.rx)
        return rc, doc, got

    def test_dry_run_writes_the_result_file_of_run(self):
        rc, doc, got = self.go("refmodel", "--dry-run")
        self.assertEqual(rc, 0)
        self.assertIsNone(got)  # the PTT never reached the stand-in
        self.assertEqual(doc["format"], "g7250-testresult")
        self.assertEqual(doc["runner"]["target"], "dry-run")
        self.assertEqual(doc["runner"]["tx_guard"]["key"], "refused")
        self.assertEqual([r["status"] for r in doc["results"]], ["skip", "pass"])
        self.assertEqual(doc["summary"]["skip"], 1)
        self.assertEqual(radio.Guard._orig, None)  # the guard is gone after the run
        self.assertEqual(socket.socket.sendto.__qualname__, "socket.sendto")

    def test_a_radio_endpoint_is_refused_for_a_dry_run_and_a_stand_in_for_a_radio_run(self):
        self.assertEqual(self.go("radio", "--dry-run")[0], 2)
        self.assertEqual(self.go("refmodel")[0], 2)
        self.assertEqual(self.go("radio", "--allow-key")[0], 2)


class ZeroIq(unittest.TestCase):
    """The radio day's keyed stage only: zero I&Q while a test holds PTT itself (the coordinator, 1 Dec)."""

    def test_only_with_keying_allowed(self):
        self.assertFalse(radio.Policy(zero_iq=True).feeds_zero())
        self.assertFalse(radio.Policy(zero_iq=True, allow_key=True).feeds_zero())
        self.assertFalse(radio.Policy(allow_key=True, dummy_load=True).feeds_zero())
        self.assertTrue(radio.Policy(zero_iq=True, allow_key=True, dummy_load=True).feeds_zero())

    def test_install_sets_and_restores_the_feed(self):
        from testbench import p2
        before = (p2.Host.feed_iq, p2.Host.zero_iq)
        ep = {"kind": "radio", "radio": {"ip": "192.0.2.1"}}
        with radio.Guard(ep, radio.Policy()):
            self.assertEqual((p2.Host.feed_iq, p2.Host.zero_iq), (False, False))
        with radio.Guard(ep, radio.Policy(zero_iq=True, allow_key=True, dummy_load=True)):
            self.assertEqual((p2.Host.feed_iq, p2.Host.zero_iq), (True, True))
        self.assertEqual((p2.Host.feed_iq, p2.Host.zero_iq), before)

    def test_every_sample_exactly_zero(self):
        from testbench import p2
        self.assertEqual(len(p2.ZERO_IQ), len(p2.QUIET_IQ))
        self.assertEqual(set(p2.ZERO_IQ), {0})



class DeclaredFeed(unittest.TestCase):
    """A test's declared I&Q feed while it holds PTT (core.test iq; the coordinator, 1 Dec): the radio target feeds
    only what is declared, wherever keying is allowed (0113 (c), accepted 5 Dec: the declaration is the approval; the
    --feed-approved option of 1 Dec is gone)."""
    KEY = dict(allow_key=True, dummy_load=True)

    def test_policy(self):
        P = radio.Policy
        self.assertEqual(P(**self.KEY).declared_feed("quiet"), "quiet")  # the radio: the declaration is the approval
        self.assertEqual(P(dry_run=True, **self.KEY).declared_feed("zero"), "zero")
        self.assertIsNone(P(dry_run=True).declared_feed("quiet"))  # keying not allowed
        self.assertIsNone(P(**self.KEY).declared_feed("own"))
        self.assertIn("keying is not allowed", P().why_no_feed("quiet"))
        self.assertIsNone(P(**self.KEY).why_no_feed("quiet"))
        self.assertIsNone(P(**self.KEY).why_no_feed(None))

    def run_with(self, policy, iq):
        from testbench import p2
        seen = {}

        @core.test("T-F", iq=iq)
        def body(ctx):
            seen.update(feed=p2.Host.feed_iq, zero=p2.Host.zero_iq)
            ctx.check("ran", True, "")
        g = radio.Guard({"kind": "refmodel", "radio": {"ip": "192.0.2.1"}}, policy)
        try:
            r = radio.run_one(g, "T-F", core.Ctx({"radio": {"ip": "192.0.2.1"}}), [])
        finally:
            core.REGISTRY.pop("T-F", None)
        return seen, r

    def test_feed_per_declaration(self):
        dry = radio.Policy(dry_run=True, **self.KEY)
        self.assertEqual(self.run_with(dry, "quiet")[0], dict(feed=True, zero=False))
        self.assertEqual(self.run_with(dry, "zero")[0], dict(feed=True, zero=True))
        self.assertEqual(self.run_with(dry, "own")[0], dict(feed=False, zero=False))
        self.assertEqual(self.run_with(dry, None)[0], dict(feed=False, zero=False))  # undeclared: no feed
        stage3 = radio.Policy(dry_run=True, zero_iq=True, **self.KEY)
        self.assertEqual(self.run_with(stage3, None)[0], dict(feed=True, zero=True))  # 5e80dee's rule stays
        self.assertEqual(self.run_with(stage3, "quiet")[0], dict(feed=True, zero=False))  # a declaration wins

    def test_on_the_radio_the_declared_feed_runs(self):
        seen, r = self.run_with(radio.Policy(**self.KEY), "quiet")
        self.assertEqual(seen, dict(feed=True, zero=False))
        seen, r = self.run_with(radio.Policy(), "quiet")  # keying not allowed: no feed, named
        self.assertEqual(seen, dict(feed=False, zero=False))
        self.assertIn("keying is not allowed", r["reason"])

    def test_bad_declaration(self):
        with self.assertRaises(ValueError):
            core.test("T-G", iq="loud")


if __name__ == "__main__":
    unittest.main()
