"""Item 8 (the coordinator, 5 Dec): no test waits without reading a host's socket, while that host holds a running
session (the radio streams DDC0 and the High Priority status to it), long enough to fill the UDP receive buffer
(786896 bytes by default here: about 0.66 s of DDC0 at 192 ksps), and then reads that host to judge a push, an
answer or a silence. T-A3-01's WATCHDOG row lost its push that way (94d86da). A static audit of the test modules;
the waits that read (Host.recv, Owner.idle, t_m3_faults.wait_radio) are not waits here. No network.
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import ast
import glob
import unittest
from pathlib import Path

TB = Path(__file__).resolve().parents[1] / "testbench"
WAITS = {"radio_pause", "radio_wait", "advance", "sleep"}  # waits that do not read a socket
SHORT_S = 0.5  # a literal wait below this cannot fill the buffer (about 0.66 s of DDC0)
START = {"session", "owner", "keyed_owner", "bare_owner", "Path", "new_session"}
READS = {"pushed", "collect_for", "none_for", "status_count", "read", "tx_state", "atu_state", "need_token", "value",
         "keyed", "unkey_reason"}
# expression-length waits read as short, with the reason
ALLOWED = {
    ("t_cw.py", "hang_in_force", "sleep"): "5 ms send pacing inside a 20 ms loop",
    ("t_m3_caps.py", "t_a3_57", "radio_wait"): "T_BLANK_S + 10 ms = 20 ms",
}


def _name(call):
    f = call.func
    if isinstance(f, ast.Attribute):
        return f.attr, f.value
    if isinstance(f, ast.Name):
        return f.id, None
    return None, None


def _mentions(node, var):
    return any(isinstance(n, ast.Name) and n.id == var for n in ast.walk(node))


def _seconds(call):
    for a in call.args:
        if isinstance(a, ast.Constant) and isinstance(a.value, (int, float)):
            return float(a.value)
    return None


def _flat(body):
    for st in body:
        yield st
        for field in ("body", "orelse", "finalbody"):
            for s in getattr(st, field, None) or []:
                yield from _flat([s])
        for hnd in getattr(st, "handlers", None) or []:
            yield from _flat(hnd.body)


def _calls(st):
    if isinstance(st, (ast.With, ast.For, ast.While, ast.If, ast.Try)):
        heads = ([i.context_expr for i in st.items] if isinstance(st, ast.With) else
                 [st.test] if isinstance(st, (ast.If, ast.While)) else [st.iter] if isinstance(st, ast.For) else [])
        return [n for h in heads for n in ast.walk(h) if isinstance(n, ast.Call)]
    return [n for n in ast.walk(st) if isinstance(n, ast.Call)]


def sources():
    return [(Path(p).name, Path(p).read_text(encoding="utf-8")) for p in sorted(glob.glob(str(TB / "t_*.py")))]


def findings(srcs=None) -> list[tuple]:
    out = []
    for f, src in (srcs if srcs is not None else sources()):
        tree = ast.parse(src)
        for fn in [n for n in ast.walk(tree) if isinstance(n, ast.FunctionDef)]:
            for w in [n for n in ast.walk(fn) if isinstance(n, ast.With)]:
                for item in w.items:
                    ce = item.context_expr
                    if not (isinstance(ce, ast.Call) and _name(ce)[0] == "Host" and isinstance(item.optional_vars, ast.Name)):
                        continue
                    var, running, pending = item.optional_vars.id, False, None
                    for st in _flat(w.body):
                        for c in _calls(st):
                            n, obj = _name(c)
                            if n is None:
                                continue
                            mine = isinstance(obj, ast.Name) and obj.id == var
                            if (mine and n in ("start", "keepalive")) or (n in START and _mentions(c, var)) or n == "setup":
                                running = True
                            if mine and n == "stop":
                                running, pending = False, None
                            if n in WAITS and running and not (n == "sleep" and getattr(obj, "id", "time") != "time"):
                                secs = _seconds(c)
                                if secs is None or secs >= SHORT_S:
                                    pending = (c.lineno, n, secs)
                                continue
                            read = (mine and n in ("recv", "write", "recv_alive", "cap_request")) or \
                                   (n in READS and _mentions(c, var))
                            if read and pending:
                                if (f, fn.name, pending[1]) not in ALLOWED:
                                    out.append((f, fn.name, pending[0], pending[1], pending[2], c.lineno))
                                pending = None
    return out


class DrainAudit(unittest.TestCase):
    def test_no_long_unread_wait_before_a_judged_read(self):
        self.assertEqual(findings(), [], "a wait that does not read a streaming host, then a judged read of it")

    def test_the_audit_sees_the_old_watchdog_row(self):
        """The audit's own check: the shape of T-A3-01's old WATCHDOG row is found."""
        src = '''
def t_x(ctx):
    with Host(ctx.net) as h:
        o = keyed_owner(ctx, h)
        radio_wait(ctx, 1.5)
        pushed(ctx, "WATCHDOG", h)
'''
        self.assertEqual([x[1] for x in findings([("t_x.py", src)])], ["t_x"])
        fixed = src.replace("radio_wait(ctx, 1.5)", "h.recv(1.5)")
        self.assertEqual(findings([("t_x.py", fixed)]), [], "a wait that reads is no finding")


class ReceiveBuffer(unittest.TestCase):
    def test_a_host_asks_for_the_largest_receive_buffer(self):
        import socket
        from unittest import mock
        from testbench import p2

        class N:
            radio_ip = "127.0.0.1"

            def bind(self, s, idx, port):
                s.bind(("127.0.0.1", 0))
                return s.getsockname()[1]
        asked = []
        real = socket.socket.setsockopt

        def spy(self, level, opt, val):
            if opt == socket.SO_RCVBUF:
                asked.append(val)
            return real(self, level, opt, val)
        with mock.patch.object(socket.socket, "setsockopt", spy):
            h = p2.Host(N())
            h.close()
        self.assertEqual(asked[0], p2.RCVBUF_TRY[0])


class MaintenanceRow(unittest.TestCase):
    def test_the_c3_change_drains_first_and_returns_the_pairs_it_read(self):
        from unittest import mock
        from testbench import core, t_m3_drops as D
        from testbench.p2 import PORT_REG, TX_ARM_STATE, regs
        order = []

        class H:
            def drain(self, t):
                order.append("drain")

            def recv(self, t, port=None):
                order.append("recv")
                return [(PORT_REG, regs([(TX_ARM_STATE, 9 << 16)]), 0.0)] if order.count("recv") == 1 else []

            def keepalive(self, **kw):
                pass

        class U:
            c = None

            def req(self, cmd, payload):
                order.append("set")
                return {"status": 0}

            def __enter__(self):
                return self

            def __exit__(self, *a):
                pass
        o = mock.Mock(h=H(), hp={})
        ctx = core.Ctx({"radio": {"ip": "192.0.2.1"}})
        ctx.__dict__["_m3_secret"] = b"s" * 32
        with mock.patch("testbench.t_update.updating", lambda *a, **k: U()), \
                mock.patch("testbench.mgmt.req_retransmit", lambda c, cmd: {"payload": b"\x07\x04\x00\x04\x93\xe0"}):
            got = D.c3_change(ctx, o)
        self.assertEqual(order[:2], ["drain", "set"], "the stream drained before the change, not after it")
        self.assertIn((TX_ARM_STATE, 9 << 16), got)


if __name__ == "__main__":
    unittest.main()
