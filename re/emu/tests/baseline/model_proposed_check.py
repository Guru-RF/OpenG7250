#!/usr/bin/env python3
"""emulator.proposed (2026-12-01, was model.proposed): an uncounted trial of proposed decisions, no emulator. Holds when:
- without G7250_MODEL_PROPOSED the endpoint has no "emulator" block and no "model" (every counted run);
- with G7250_MODEL_PROPOSED="0084, 0085,0106" the endpoint's emulator.proposed is ["0084", "0085", "0106"] (the
  bench's tb/proposed rows run only on a target that lists their decision);
- with it or without it, the endpoint still reads as an emulator by the bench's own test (tb core.py:
  "hw.observe" in fixtures and "model" not in endpoint): a "model" key made the bench count radio-time waits in
  host time, and the trial of 2026-12-01 lost 21 tests to it;
- lane/run_info.py records model_proposed and its line says "an uncounted trial".

  python3 tests/baseline/model_proposed_check.py
"""
import os
import subprocess
import sys

E = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
os.chdir(E)
ok = True


def check(name, c, detail=""):
    global ok
    ok &= bool(c)
    print("%s %s%s" % ("ok  " if c else "FAIL", name, "" if c else " | %s" % (str(detail)[:300],)))


CODE = r'''
import sys, json; sys.path.insert(0, "harness/g7250emu"); import benchnet
b = type("B", (), {})()
for k, v in (("radio_ip", "169.254.109.173"), ("netmask", "255.255.0.0"), ("hosts", []), ("directed", "x"), ("base", 10000), ("former_ip", None)):
    setattr(b, k, v)
ep = benchnet.Bridge.endpoint(b, 1, ["hw.observe"])
print(json.dumps([ep.get("emulator"), "model" in ep, "hw.observe" in ep.get("fixtures", []) and "model" not in ep]))
'''
for val, want, what in ((None, '[null, false, true]',
                         "without G7250_MODEL_PROPOSED: no emulator block, no model, read as an emulator"),
                        ("0084, 0085,0106", '[{"proposed": ["0084", "0085", "0106"]}, false, true]',
                         "with it: emulator.proposed lists the decisions, no model, still read as an emulator")):
    env = dict(os.environ)
    env.pop("G7250_MODEL_PROPOSED", None)
    if val is not None:
        env["G7250_MODEL_PROPOSED"] = val
    out = subprocess.run([sys.executable, "-c", CODE], env=env, capture_output=True, text=True).stdout.strip()
    check(what, out == want, out)
sys.path.insert(0, os.path.join(E, "lane"))
import run_info  # noqa: E402
line = run_info.line({"run": "x", "bench": {"commit": "b" * 40, "extract_matches_git": True}, "emulator": {"commit": "a" * 40},
                      "image": {"folder": "fw-x"}, "host": "h", "lane": {"gate": "16", "port_base": "10000"},
                      "model_proposed": ["0084", "0085"]})
check("run_info's line names the uncounted trial", "MODEL.PROPOSED 2 decisions: an uncounted trial" in line, line)
src = open(os.path.join(E, "lane", "run_info.py")).read()
check("run_info records model_proposed", '"model_proposed"' in src)
print("model_proposed_check: %s" % ("ok" if ok else "FAIL"))
sys.exit(0 if ok else 1)
