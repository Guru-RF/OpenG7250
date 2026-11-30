#!/usr/bin/env python3
"""lane/serve.sh with the stand-in program .private/bench/net_test.elf (2026-11-30, PLAN item 17), no product image.
An image folder in a temporary folder holds the stand-in as g7250.elf (G7250_LANE_IMAGES), the gate is set high, the
port base is 28250 (not the default 32500, which an instance for ctl may hold). Holds when:
- start: the interface appears (radio address, a port for each spec port, broadcast for 1024 and 7251, three host
  ranges) with no control socket and no fixture in it, and status says running;
- a client outside the bench reaches the radio through it: a datagram from a port in host 0's range to the radio's
  1024 comes back (the stand-in echoes on 1024), and a limited broadcast to 1024 comes back too;
- a second start under the same name is refused;
- stop: the run ends within 60 s, the interface is removed, status says not running, and the run's result is
  T-SERVE pass "stopped by the stop file";
- a name with a slash or a missing image folder is refused.
Skips (exit 0, named) without the stand-in program.

  python3 tests/baseline/serve_check.py
"""
import json
import os
import shutil
import socket
import subprocess
import sys
import tempfile
import time

E = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
os.chdir(E)
ELF = os.path.join(E, ".private", "bench", "net_test.elf")
ok = True


def check(name, c, detail=""):
    global ok
    ok &= bool(c)
    print("%s %s%s" % ("ok  " if c else "FAIL", name, "" if c else " | %s" % str(detail)[:400]))


if not os.path.isfile(ELF):
    print("serve_check: SKIP (no stand-in program .private/bench/net_test.elf)")
    sys.exit(0)

name = "servecheck-%d" % os.getpid()
d = os.path.join(E, ".private", "serve", name)


def addr(s):
    h, p = s.rsplit(":", 1)
    return h, int(p)


def echo(src_port, dest, payload, wait=20.0):
    s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    s.bind(("127.0.0.1", src_port))
    s.settimeout(1.0)
    t0 = time.time()
    try:
        while time.time() - t0 < wait:
            s.sendto(payload, addr(dest))
            try:
                data, _ = s.recvfrom(2048)
                return data
            except socket.timeout:
                continue
    finally:
        s.close()
    return None


with tempfile.TemporaryDirectory() as tmp:
    os.makedirs(os.path.join(tmp, "fw-standin"))
    shutil.copy(ELF, os.path.join(tmp, "fw-standin", "g7250.elf"))
    env = dict(os.environ, G7250_LANE_IMAGES=tmp, G7250_LANE_GATE="99", G7250_SERVE_PORT_BASE="28250")
    env.pop("G7250_LANE_PORT_BASE", None)
    p = subprocess.Popen(["bash", "lane/serve.sh", "start", "fw-standin", name, "0.2"], env=env,
                         stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    itf, t0 = None, time.time()
    while time.time() - t0 < 180 and p.poll() is None:
        f = os.path.join(d, "interface.json")
        if os.path.isfile(f):
            try:
                itf = json.load(open(f))
                if itf.get("radio", {}).get("ip"):
                    break
            except ValueError:
                pass
        time.sleep(1)
    try:
        r = itf.get("radio", {}) if itf else {}
        b = (itf or {}).get("broadcast", {}).get("send_to", {})
        check("start: the interface appears with the radio's address, 14 spec ports, broadcast for 1024 and 7251, 3 hosts",
              itf and r.get("ip") and len(r.get("connect", {})) == 14 and set(b.get("limited", {})) == {"1024", "7251"}
              and set(b.get("directed", {})) == {"1024", "7251"} and len(itf.get("hosts", [])) == 3, itf)
        check("no control socket and no fixture in the interface",
              itf and not any(k in json.dumps(itf) for k in ('"control"', '"fixtures"', "fixture_options")), itf)
        st = subprocess.run(["bash", "lane/serve.sh", "status", name], env=env, capture_output=True, text=True)
        check("status: running, with the interface", st.returncode == 0 and "running (pid" in st.stdout and '"radio"' in st.stdout, st.stdout[:300])
        if itf:
            h0 = itf["hosts"][0]["ports"][0] + 11
            got = echo(h0, r["connect"]["1024"], b"serve-check unicast")
            check("a client from host 0's range reaches the radio's 1024 and gets the echo", got is not None and b"serve-check unicast" in got, got)
            got = echo(h0 + 1, b["limited"]["1024"], b"serve-check broadcast")
            check("a limited broadcast to 1024 comes back", got is not None and b"serve-check broadcast" in got, got)
        p2 = subprocess.run(["bash", "lane/serve.sh", "start", "fw-standin", name], env=env, capture_output=True, text=True, timeout=30)
        check("a second start under the same name is refused", p2.returncode == 2 and "already running" in p2.stdout, p2.stdout)
    finally:
        sp = subprocess.run(["bash", "lane/serve.sh", "stop", name], env=env, capture_output=True, text=True)
        try:
            out, _ = p.communicate(timeout=60)
        except subprocess.TimeoutExpired:
            p.kill()
            out, _ = p.communicate()
    check("stop: the run ends within 60 s with exit 0", p.returncode == 0 and "stop asked" in sp.stdout, (p.returncode, sp.stdout, out[-400:]))
    check("the interface is removed", not os.path.exists(os.path.join(d, "interface.json")))
    st = subprocess.run(["bash", "lane/serve.sh", "status", name], env=env, capture_output=True, text=True)
    check("status: not running", st.returncode == 1 and "not running" in st.stdout, st.stdout)
    run = open(os.path.join(d, "run")).read().strip() if os.path.isfile(os.path.join(d, "run")) else ""
    res = os.path.join(E, ".private", "product-runs", run, "result.json")
    e = json.load(open(res))["results"][0] if run and os.path.isfile(res) else {}
    check("the run's result: T-SERVE pass, stopped by the stop file",
          e.get("id") == "T-SERVE" and e.get("status") == "pass" and "stopped by the stop file" in (e.get("reason") or ""), e)
    bad = subprocess.run(["bash", "lane/serve.sh", "start", "fw-standin", "a/b"], env=env, capture_output=True, text=True)
    check("a name with a slash is refused", bad.returncode == 2, bad.stdout)
    bad = subprocess.run(["bash", "lane/serve.sh", "start", "fw-none", name + "-x"], env=env, capture_output=True, text=True)
    check("a missing image folder is refused", bad.returncode == 2 and "no " in bad.stdout, bad.stdout)
    for x in (d, d + "-x"):
        shutil.rmtree(x, ignore_errors=True)
    if run:
        shutil.rmtree(os.path.join(E, ".private", "product-runs", run), ignore_errors=True)
        for f in (os.path.join(E, ".private", "run-%s.out" % run),):
            if os.path.isfile(f):
                os.remove(f)
print("serve_check: %s" % ("ok" if ok else "FAIL"))
sys.exit(0 if ok else 1)
