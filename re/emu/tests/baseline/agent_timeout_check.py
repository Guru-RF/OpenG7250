#!/usr/bin/env python3
"""The agent request timeout of a bench call (2026-12-27, tb's T-A3-13 through the coordinator), no emulator. Holds when:
- G7250_AGENT_ASK_S unset or empty gives 10 s; 1, 12.5 and 25 are taken; 0.5, 26, "x" and "-3" stop with ValueError;
- take_agent_timeout removes agent_timeout_s from the args in place and returns it (1, 20, 25.0); no field gives
  (None, None) and leaves the args; 0, 26, true, "10" and null are refused with an error text and also removed;
- the agent link's ask waits the call's own value first, then the env's, then 10 s (a fake link that never answers;
  the timeout it waited is the one in its "why");
- testlist_run's agent_timeout_block names job_s, default_s and the calls that set their own, and adds nothing when
  neither the env nor a call set one.

  python3 tests/baseline/agent_timeout_check.py
"""
import os
import queue
import sys
import threading

E = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, os.path.join(E, "harness", "g7250emu"))
import benchnet as bn  # noqa: E402
import testlist_run as tr  # noqa: E402

ok = True


def check(name, c, detail=""):
    global ok
    ok &= bool(c)
    print("%s %s%s" % ("ok  " if c else "FAIL", name, "" if c else " | %s" % (str(detail)[:400],)))


def env_s(v):
    if v is None:
        os.environ.pop("G7250_AGENT_ASK_S", None)
    else:
        os.environ["G7250_AGENT_ASK_S"] = v
    try:
        return bn.agent_ask_s()
    except ValueError:
        return "ValueError"


check("unset: 10 s", env_s(None) == 10.0, env_s(None))
check("empty: 10 s", env_s("") == 10.0)
for v, want in (("1", 1.0), ("12.5", 12.5), ("25", 25.0)):
    check("G7250_AGENT_ASK_S=%s taken" % v, env_s(v) == want, env_s(v))
for v in ("0.5", "26", "x", "-3"):
    check("G7250_AGENT_ASK_S=%s stops the run" % v, env_s(v) == "ValueError", env_s(v))
env_s(None)

for v in (1, 20, 25.0):
    a = {"value": 3, "agent_timeout_s": v}
    s, err = bn.take_agent_timeout(a)
    check("agent_timeout_s %r taken and removed" % (v,), s == float(v) and err is None and a == {"value": 3}, (s, err, a))
a = {"value": 3}
check("no field: (None, None), args unchanged", bn.take_agent_timeout(a) == (None, None) and a == {"value": 3})
check("args not a dict: (None, None)", bn.take_agent_timeout(None) == (None, None))
for v in (0, 26, True, "10", None):
    a = {"agent_timeout_s": v}
    s, err = bn.take_agent_timeout(a)
    check("agent_timeout_s %r refused and removed" % (v,), s is None and err and "1 to 25" in err and a == {}, (s, err, a))


class Silent:
    """A stand-in agent link: ask() as benchnet's, a connection that takes the line and never answers."""
    def __init__(self):
        self.tl = threading.local()
        self.cycling, self.desync, self.lock, self.replies = False, False, threading.Lock(), queue.Queue()
        self.slow_asks = []

        class C:
            def sendall(self, b):
                pass
        self.conn = C()

    ask = bn.Agent.ask if hasattr(bn, "Agent") else None
    _why = bn.Agent._why if hasattr(bn, "Agent") else None


agent_cls = None
for name in dir(bn):
    o = getattr(bn, name)
    if isinstance(o, type) and "ask" in o.__dict__ and "_why" in o.__dict__:
        agent_cls = o
check("benchnet has the agent link class with ask and _why", agent_cls is not None)
if agent_cls is not None:
    Silent.ask, Silent._why = agent_cls.ask, agent_cls._why

    def waited(call_s, env):
        g = Silent()
        g.tl.ask_s = call_s
        env_s(env)
        try:
            g.ask("adcraw 2 100")
        finally:
            env_s(None)
        return [w.get("timeout_s") for w in getattr(g.tl, "why", [])]

    check("the call's own 1 s first", waited(1.0, "2") == [1.0], waited(1.0, "2"))
    check("the env's 1.5 s without a call value", waited(None, "1.5") == [1.5], waited(None, "1.5"))
    check("10 s default", agent_cls.ask.__defaults__[0] is None and bn.AGENT_ASK_DEFAULT_S == 10.0)

e = {}
tr.agent_timeout_block(e, [{"op": "call", "of": "sensor.set", "agent_timeout_s": 20.0}, {"op": "call", "of": "hw.observe"}], 10.0)
check("a call's own value named", e.get("emulator", {}).get("agent_timeout") ==
      {"job_s": None, "default_s": 10.0, "calls": [{"op": "sensor.set", "s": 20.0}]}, e)
os.environ["G7250_AGENT_ASK_S"] = "18"
e = {}
tr.agent_timeout_block(e, [], 18.0)
check("the job's value named", e.get("emulator", {}).get("agent_timeout") == {"job_s": 18.0, "default_s": 10.0, "calls": []}, e)
os.environ.pop("G7250_AGENT_ASK_S", None)
e = {}
tr.agent_timeout_block(e, [{"op": "call", "of": "hw.observe"}], 10.0)
check("neither: nothing added", e == {}, e)

print("agent_timeout_check: %s" % ("ok" if ok else "FAIL"))
sys.exit(0 if ok else 1)
