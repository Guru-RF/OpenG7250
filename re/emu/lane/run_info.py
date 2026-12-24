"""run_info.py <run id> <image folder> <tb commit> <list> <exit code> <started epoch> [<bench extract>]
Writes .private/product-runs/<run id>/run-info.json for lane/prun.sh (2026-11-30): what a product run really ran,
from the lane side, since the runner's result.json gives the bench as {"commit": "unknown"}:
- the bench: the tb commit (full id) and its testbench tree id, and whether the extract the run used
  (.private/tb-<commit>/testbench, or the extract given) is that tree file for file (every file's blob id against
  git's; the files that differ, are missing or extra are named);
- the emulator: this tree's commit, branch and the count of changed tracked files (dirty), untracked left out;
- the image folder's name and its g7250.elf's sha256 (a product image built from fw, never a stock image), the list
  file and its sha256, the lane's gate, port base, G7250_MULTI_LANE and G7250_NO_FIXED_PORTS, the host's short name,
  the start and end time and the runner's exit code;
- the list's run_part (lane/mklist.py --part, 2026-11-30): the part (quiet or soft) and the rgate mode it is run
  under, or none for a list with no part.
  python3 lane/run_info.py --show <run id>   prints one line of it."""
import datetime
import hashlib
import json
import os
import socket
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import cfg  # noqa: E402

os.chdir(cfg.E)


def git(*a):
    p = subprocess.run(["git"] + list(a), capture_output=True, text=True)
    return p.stdout.strip() if p.returncode == 0 else None


def sha(p):
    if not os.path.isfile(p):
        return None
    h = hashlib.sha256()
    with open(p, "rb") as f:
        for b in iter(lambda: f.read(1 << 20), b""):
            h.update(b)
    return h.hexdigest()


def bench(tb, extract):
    out = {"commit": git("rev-parse", "--verify", "--quiet", "%s^{commit}" % tb), "given": tb, "extract": extract}
    top = git("rev-parse", "--show-toplevel")
    if not out["commit"] or not top:
        out.update(tree=None, extract_matches_git=False, why="the commit is not in this clone")
        return out
    out["tree"] = git("-C", top, "rev-parse", "%s:testbench" % out["commit"])
    ls = git("-C", top, "ls-tree", "-r", out["commit"] + ":testbench") or ""
    want = {}
    for line in ls.split("\n"):
        if "\t" in line:
            meta, path = line.split("\t", 1)
            want[path] = meta.split()[2]
    have = {}
    if os.path.isdir(extract):
        for r, ds, fs in os.walk(extract):
            ds[:] = [d for d in ds if d != "__pycache__"]
            for f in fs:
                if f.endswith(".pyc"):
                    continue
                p = os.path.join(r, f)
                have[os.path.relpath(p, extract)] = git("hash-object", p)
    diff = sorted(p for p in set(want) & set(have) if want[p] != have[p])
    missing, extra = sorted(set(want) - set(have)), sorted(set(have) - set(want))
    out.update(files_git=len(want), files_extract=len(have), differ=diff[:20], missing=missing[:20], extra=extra[:20],
               extract_matches_git=bool(want) and not (diff or missing or extra))
    return out


def run_part(lst):
    try:
        rp = json.load(open(lst)).get("run_part")
    except (OSError, ValueError):
        return None
    return {"part": rp.get("part"), "mode": rp.get("mode")} if rp else None


def main(a):
    run, img, tb, lst, rc, started = a[:6]
    extract = a[6] if len(a) > 6 else os.path.join(".private", "tb-%s" % tb, "testbench")
    d = os.path.join(".private", "product-runs", run)
    os.makedirs(d, exist_ok=True)
    dirty = git("status", "--porcelain", "--untracked-files=no")
    info = {
        "format": "g7250-lane-run-info", "version": 1, "run": run,
        "bench": bench(tb, extract),
        "emulator": {"commit": git("rev-parse", "HEAD"), "branch": git("rev-parse", "--abbrev-ref", "HEAD"),
                     "dirty": len(dirty.split("\n")) if dirty else 0},
        "image": {"folder": img, "g7250_elf_sha256": sha(os.path.join(cfg.IMAGES, img, "g7250.elf"))},
        "list": {"path": lst, "sha256": sha(lst)},
        "run_part": run_part(lst),
        # G7250_MODEL_PROPOSED (2026-12-01): an uncounted trial of proposed decisions; never in a counted run
        "model_proposed": [x.strip() for x in os.environ.get("G7250_MODEL_PROPOSED", "").split(",") if x.strip()] or None,
        # G7250_BUILD_PWR2 (2026-12-01): the endpoint's emulator.build_pwr2 as the run was told (None: not stated)
        "build_pwr2": {"1": True, "0": False}.get(os.environ.get("G7250_BUILD_PWR2", "")),
        # G7250_BUILD_PRF3 (2026-12-13): the endpoint's emulator.build_prf3 as the run was told (an image's BUILD.txt
        # line wins and must agree; None: the run did not state it)
        "build_prf3": os.environ.get("G7250_BUILD_PRF3") or None,
        # G7250_RENODE_EXTRA (2026-12-01, the speed study): Renode settings beside the defaults; never a counted run
        "renode_extra": [c.strip() for c in os.environ.get("G7250_RENODE_EXTRA", "").split(";") if c.strip()] or None,
        # G7250_BREAK_SYMBOLS (2026-12-09, fw's T-A1-85 panic): entry hooks that dump registers and stack; never a counted run
        "break_symbols": [c.strip() for c in os.environ.get("G7250_BREAK_SYMBOLS", "").split(",") if c.strip()] or None,
        # G7250_WALL_FACTOR (2026-12-24): host seconds per emulated second above the default 30; never a counted run
        "wall_factor": os.environ.get("G7250_WALL_FACTOR") or None,
        # G7250_KEEP_ANSWERS (2026-12-09, tb's T-A3-13): fixtures whose whole answers the fixture log keeps; diagnostics
        "keep_answers": [c.strip() for c in os.environ.get("G7250_KEEP_ANSWERS", "").split(",") if c.strip()] or None,
        # G7250_TIME_SCALE (2026-12-02, the pacer): radio seconds per host second above 1; never a counted run
        "time_scale": float(os.environ["G7250_TIME_SCALE"]) if os.environ.get("G7250_TIME_SCALE", "").strip() not in ("", "1", "1.0") else None,
        "lane": {"gate": os.environ.get("G7250_LANE_GATE"), "port_base": os.environ.get("G7250_LANE_PORT_BASE") or "search",
                 "multi_lane": os.environ.get("G7250_MULTI_LANE"), "no_fixed_ports": os.environ.get("G7250_NO_FIXED_PORTS") == "1"},
        "host": socket.gethostname().split(".")[0],
        "started": datetime.datetime.fromtimestamp(int(started), datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "ended": datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "runner_exit": int(rc),
    }
    json.dump(info, open(os.path.join(d, "run-info.json"), "w"), indent=1)
    print(line(info))
    return 0


def line(i):
    b, e = i["bench"], i["emulator"]
    rp = i.get("run_part")
    return "run-info %s: bench %s (extract %s%s), emulator %s%s, image %s, %s %s%s" % (
        i["run"], (b.get("commit") or b.get("given"))[:7],
        "as git" if b.get("extract_matches_git") else "NOT as git",
        "" if b.get("extract_matches_git") else " (%d files vs git %d; differ %s, missing %s, extra %s)" % (
            b.get("files_extract", 0), b.get("files_git", 0), b.get("differ"), b.get("missing", [])[:3], b.get("extra", [])[:3]),
        (e.get("commit") or "?")[:7], " DIRTY %d" % e["dirty"] if e.get("dirty") else "", i["image"]["folder"], i["host"],
        "gate %s port_base %s" % (i["lane"]["gate"], i["lane"]["port_base"]),
        ", part %s (rgate --%s)" % (rp.get("part"), rp.get("mode")) if rp else "") + (
        ", MODEL.PROPOSED %d decisions: an uncounted trial" % len(i["model_proposed"]) if i.get("model_proposed") else "") + (
        ", build_pwr2 %s" % ("true" if i["build_pwr2"] else "false") if i.get("build_pwr2") is not None else "") + (
        ", build_prf3 %s" % i["build_prf3"] if i.get("build_prf3") else "") + (
        ", RENODE EXTRA %s: a speed study, not a counted run" % "; ".join(i["renode_extra"]) if i.get("renode_extra") else "") + (
        ", BREAK %s: diagnostics, not a counted run" % ", ".join(i["break_symbols"]) if i.get("break_symbols") else "") + (
        ", KEEP ANSWERS %s: diagnostics" % ", ".join(i["keep_answers"]) if i.get("keep_answers") else "") + (
        ", WALL FACTOR %s: diagnostics, not a counted run" % i["wall_factor"] if i.get("wall_factor") else "") + (
        ", TIME SCALE %s: a speed study, not a counted run" % i["time_scale"] if i.get("time_scale") else "")


if __name__ == "__main__":
    if sys.argv[1:2] == ["--show"]:
        p = os.path.join(".private", "product-runs", sys.argv[2], "run-info.json")
        print(line(json.load(open(p))) if os.path.isfile(p) else "run-info %s: none (a run before 2026-11-30)" % sys.argv[2])
    else:
        sys.exit(main(sys.argv[1:]))
