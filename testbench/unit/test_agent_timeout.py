"""T-A3-13's fixture calls with agent_timeout_s 25 on the emulator (emu/bench b915a855; the flood's slow emulator ran
past the runner's 10 s agent request timeout), named in its notes; other rows and the model untouched. No network.
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import json
import socket
import threading
import unittest

from testbench import core


class Runner:
    """A control socket that answers ok and keeps each request's args."""

    def __init__(self):
        self.s = socket.socket()
        self.s.bind(("127.0.0.1", 0))
        self.s.listen(4)
        self.seen = []
        threading.Thread(target=self.serve, daemon=True).start()

    def serve(self):
        while True:
            c, _ = self.s.accept()
            with c:
                req = json.loads(c.makefile().readline())
                self.seen.append(req["args"])
                c.sendall(b'{"ok": true, "value": {}}\n')


class AgentTimeout(unittest.TestCase):
    def ctx(self, kind):
        r = Runner()
        c = core.Ctx({"kind": kind, "radio": {"ip": "x"}, "fixtures": ["hw.observe"],
                      "control": {"address": f"127.0.0.1:{r.s.getsockname()[1]}"}})
        return c, r

    def test_sent_where_set_on_the_emulator(self):
        c, r = self.ctx("emulator")
        c.fixture("hw.observe")
        c.__dict__["_agent_timeout_s"] = 25
        c.fixture("hw.observe")
        self.assertEqual(r.seen, [{}, {"agent_timeout_s": 25}])

    def test_never_on_the_model(self):
        c, r = self.ctx("refmodel")
        c.__dict__["_agent_timeout_s"] = 25
        c.fixture("hw.observe")
        self.assertEqual(r.seen, [{}])

    def test_the_row_sets_it_and_names_it(self):
        from unittest import mock
        from testbench import t_m3_caps as M
        c = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": ["rf.log"]})
        with mock.patch("testbench.t_emu_a3.tx_path", lambda c_, h: False), mock.patch.object(M, "Host"), \
                mock.patch.object(M, "unarmed_standby", lambda c_: None):
            M.t_a3_13.__wrapped__(c) if hasattr(M.t_a3_13, "__wrapped__") else M.t_a3_13(c)
        self.assertEqual(c.__dict__.get("_agent_timeout_s"), 25)
        self.assertTrue(any("agent_timeout_s 25" in n for n in c.notes), c.notes)


if __name__ == "__main__":
    unittest.main()
