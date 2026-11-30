#!/usr/bin/env python3
"""The flag fixed_ports (format v1.12, 2026-11-30), no emulator. Holds when:
- the endpoint of a Bridge whose hosts[0] lists the fixed ports 1024 and 7250 names "fixed_ports" in its fixtures
  (the lane that offers them: lane 1 of a split run), once;
- with only one of them, or none (G7250_NO_FIXED_PORTS=1: every other lane), it does not;
- the fixtures the server offers stay as they were (the flag is added in the endpoint only);
- the runner's own need check (testlist_run.need_offered) counts fixed_ports as offered unless
  G7250_NO_FIXED_PORTS=1, so T-B3-33 and T-B8-19 run on the fixed-port lane (2026-12-01).

  python3 tests/baseline/fixed_ports_flag_check.py
"""
import os
import sys
import tempfile

E = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, os.path.join(E, "harness", "g7250emu"))
import benchnet  # noqa: E402

ok = True


def check(name, c, detail=""):
    global ok
    ok &= bool(c)
    print("%s %s%s" % ("ok  " if c else "FAIL", name, "" if c else " | %s" % (str(detail)[:300],)))


os.environ.pop(benchnet.LANE_PORT_ENV, None)
with tempfile.TemporaryDirectory() as d:
    br = benchnet.Bridge(os.path.join(d, "f.pcapng"))
    try:
        offered = list(benchnet.FixtureServer.OFFERED)
        br.radio_ip, br.netmask, br.directed = "169.254.109.173", "255.255.0.0", "169.254.255.255"
        for fixed, want, what in (([1024, 7250], True, "hosts[0] lists 1024 and 7250: fixed_ports offered"),
                                  ([1024], False, "only 1024: not offered"),
                                  (None, False, "no fixed ports (G7250_NO_FIXED_PORTS=1): not offered")):
            br.hosts = [dict({"ip": "169.254.0.20", "in_subnet": True, "bind": "127.0.0.1", "ports": [1, 2]},
                             **({"fixed_ports": fixed} if fixed else {}))]
            fx = br.endpoint(1, offered)["fixtures"]
            check(what, (fx.count("fixed_ports") == 1) == want and fx.count("fixed_ports") <= 1, fx[-3:])
        check("the server's own list unchanged", "fixed_ports" not in benchnet.FixtureServer.OFFERED and offered == benchnet.FixtureServer.OFFERED)
    finally:
        br.close()
# the runner's own need check (testlist_run.need_offered): fixed_ports offered unless G7250_NO_FIXED_PORTS=1, so a
# test with that need is not skipped before it runs on the fixed-port lane (2026-12-01)
import subprocess  # noqa: E402
code = "import sys; sys.path.insert(0, 'harness/g7250emu'); import testlist_run as t; print('fixed_ports' in t.need_offered())"
for env_no, want, what in (("0", "True", "fixed-port lane"), ("1", "False", "a lane without fixed ports")):
    env = dict(os.environ, G7250_NO_FIXED_PORTS=env_no)
    out = subprocess.run([sys.executable, "-c", code], cwd=E, env=env, capture_output=True, text=True).stdout.strip()
    check("the runner's need check, %s: fixed_ports offered %s" % (what, want), out == want, out)
print("fixed_ports_flag_check: %s" % ("ok" if ok else "FAIL"))
sys.exit(0 if ok else 1)
