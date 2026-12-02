#!/usr/bin/env python3
"""Hold bench for lane/serve.sh (2026-11-30, PLAN item 17: g7250ctl against the emulated radio). Same command line
as `python3 -m testbench run` (g7250-testlist v1.2) and one test, T-SERVE: it writes the client's interface (the
radio's address, its port map, the broadcast map and the host ranges: what endpoint.json gives a bench, without the
control socket or the fixtures) to $G7250_SERVE_DIR/interface.json, then holds the boot until
$G7250_SERVE_DIR/stop exists or $G7250_SERVE_HOURS (default 8) have passed, rewriting interface.json each second
while the radio's address changes. It calls no fixture: the radio is changed only through its own ports.
The result is pass with the hold's end in its reason."""
import argparse
import json
import os
import sys
import time

KEEP = ("ip", "netmask", "mac", "connect")


def interface(ep, started):
    r = ep.get("radio") or {}
    b = ep.get("broadcast") or {}
    return {"format": "g7250-serve-interface", "version": 1, "started": started,
            "updated": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
            "radio": {k: r.get(k) for k in KEEP},
            "broadcast": {"directed": b.get("directed"), "send_to": b.get("send_to")},
            "hosts": ep.get("hosts"),
            "time_scale": ep.get("time_scale")}


def write(path, obj):
    tmp = path + ".tmp"
    with open(tmp, "w") as f:
        json.dump(obj, f, indent=1)
    os.replace(tmp, path)


def serve(endpoint):
    d = os.environ.get("G7250_SERVE_DIR")
    if not d or not os.path.isdir(d):
        return "error", "G7250_SERVE_DIR is not a folder: %r" % d
    hours = float(os.environ.get("G7250_SERVE_HOURS", "8"))
    stop, out = os.path.join(d, "stop"), os.path.join(d, "interface.json")
    started = time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())
    t0, last = time.time(), None
    while True:
        try:
            ep = json.load(open(endpoint))
        except (OSError, ValueError):
            ep = None
        if ep is not None:
            cur = interface(ep, started)
            key = json.dumps({k: v for k, v in cur.items() if k != "updated"}, sort_keys=True)
            if key != last:
                write(out, cur)
                last = key
        if os.path.exists(stop):
            # the stop file's record of who asked and why (lane/serve.sh stop, 2026-12-02); empty from an older stop
            try:
                rec = "; ".join(l.strip() for l in open(stop) if l.strip())
            except OSError:
                rec = ""
            why = "stopped by the stop file" + (" (%s)" % rec[:300] if rec else " (no record of who asked)")
            break
        if time.time() - t0 > hours * 3600:
            why = "held the limit of %g h" % hours
            break
        time.sleep(1.0)
    try:
        os.remove(out)
    except OSError:
        pass
    return "pass", "%s after %.0f s" % (why, time.time() - t0)


def main():
    ap = argparse.ArgumentParser()
    sub = ap.add_subparsers(dest="cmd")
    r = sub.add_parser("run")
    r.add_argument("--endpoint", required=True)
    r.add_argument("--test", action="append", default=[])
    r.add_argument("--json", action="store_true")
    r.add_argument("--param", action="append", default=[])
    a = ap.parse_args()
    for tid in a.test:
        t0 = time.time()
        if tid == "T-SERVE":
            st, why = serve(a.endpoint)
        else:
            st, why = "error", "unknown test"
        print(json.dumps({"id": tid, "status": st, "reason": why, "duration_s": round(time.time() - t0, 3)}))
        sys.stdout.flush()


if __name__ == "__main__":
    main()
