"""T-A1-12 (A1.10; 0111) against a fake radio: from the outside host (in_subnet false) only IDENTIFY is answered on a
static address; while link-local every request is answered. No network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from unittest import mock

from testbench import core, t_b5_more as B

EP = {"kind": "emulator", "radio": {"ip": "192.168.73.60"}, "fixtures": ["net.outside", "power.cycle", "net.endpoint"],
      "hosts": [{"ip": "192.168.73.2"}, {"ip": "10.9.9.9", "in_subnet": False}]}


class FakeMgmt:
    """Answers by the rule under test; `broken`: answers everything from outside."""

    def __init__(self, idx, state, broken):
        self.idx, self.state, self.broken = idx, state, broken

    def __enter__(self):
        return self

    def __exit__(self, *a):
        return False

    def req(self, cmd, timeout=None):
        outside = self.idx == 1
        if outside and not self.state["ll"] and not self.broken and cmd != "IDENTIFY":
            return None
        return {"status": 0}


def run(link_local=False, broken=False):
    ctx = core.Ctx(EP)
    state = {"ll": link_local}
    mk = lambda net, idx=0: FakeMgmt(idx, state, broken)

    def base(c, s):  # the static address: no longer link-local
        state["ll"] = False
        return True
    with mock.patch("testbench.mgmt.Mgmt", mk), \
            mock.patch("testbench.t_linklocal.current_ip", lambda c: "169.254.1.2" if link_local else "192.168.73.60"), \
            mock.patch("testbench.t_mgmt.secret_of", lambda c: b"s" * 32), \
            mock.patch("testbench.t_setip.base", base), \
            mock.patch("testbench.t_stored.dhcp_back", lambda c, s: None), \
            mock.patch.dict(core.REGISTRY, {"T-X": B.t_a1_12}):
        return core.run_one("T-X", ctx)


class A1_12(unittest.TestCase):
    def test_static_only_identify(self):
        r = run()
        self.assertEqual(r["status"], "pass", r)

    def test_link_local_then_static(self):
        r = run(link_local=True)
        self.assertEqual([c["name"] for c in r["checks"] if not c["ok"]], [], r["checks"])

    def test_answering_outside_fails(self):
        self.assertEqual(run(broken=True)["status"], "fail")


if __name__ == "__main__":
    unittest.main()
