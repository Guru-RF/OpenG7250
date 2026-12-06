#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 ON8ST
"""Boundary mutation of a crate's thresholds, by hand (no cargo-mutants needed): every <, <=, >,
>= in the crate's non-test code is flipped at its boundary (< to <=, <= to <, > to >=, >= to >),
and every inclusive range (a..=b) has its upper bound dropped and its lower bound raised by 1,
one mutant at a time; the crate's host tests then run. A mutant whose tests all pass survives: no
test sits at that boundary, or the boundary changes nothing (equivalent).

It reads and writes only this tree: each mutant is written into the source file and the file is
put back before the next, whatever happens. It refuses to run on uncommitted changes in crates/.

A mutant that makes a test hang (over ten times the unmutated run) counts as killed.

usage: boundary_mut.py list|run <crate>... [--out FILE]
  <crate>: a folder name under crates/ (safety, radio, store, update, proto, layout).
  list: the sites. run: every mutant, its result (the tests that kill it), and the counts.
"""
import os
import re
import signal
import subprocess
import time
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)  # product/firmware
FLIP = {"<": "<=", "<=": "<", ">": ">=", ">=": ">"}
# A comparison operator with spaces around it (the code's style); not <<, >>, ->, =>, generics.
OP = re.compile(r"(?<=[\w)\]]) (<=|>=|<|>) (?=[\w(&*!-])")
RANGE = re.compile(r"[(]([\w. ]+?)(\.\.=)([\w. ]+?)[)]")


def rust_files(crate):
    src = os.path.join(ROOT, "crates", crate, "src")
    for root, dirs, files in os.walk(src):
        # Test modules in a `tests` folder under src (keypath/tests/radio.rs) are test code, as
        # a `tests.rs` file is.
        dirs[:] = sorted(d for d in dirs if d != "tests")
        for f in sorted(files):
            # Test modules and test models in their own files are not the crate's code.
            if f.endswith(".rs") and f not in ("tests.rs", "sim.rs"):
                yield os.path.join(root, f)


def package(crate):
    t = open(os.path.join(ROOT, "crates", crate, "Cargo.toml")).read()
    return re.search(r'^name\s*=\s*"([^"]+)"', t, re.M).group(1)


def sites(path):
    """(start, end, replacement, what, line, text) of each mutant in the file's non-test code."""
    s = open(path).read()
    end = s.find("#[cfg(test)]")
    end = len(s) if end < 0 else end
    out = []

    def line_of(at):
        a = s.rfind("\n", 0, at) + 1
        b = s.find("\n", at)
        return a, s.count("\n", 0, at) + 1, s[a:b if b >= 0 else len(s)]

    for m in OP.finditer(s, 0, end):
        a, ln, text = line_of(m.start())
        code = text.split("//")[0]
        if text.lstrip().startswith("//") or m.start() - a >= len(code):
            continue  # a comment, or the part of the line after //
        if "impl<" in code or "where" in code.split():
            continue  # generics
        op = m.group(1)
        out.append((m.start(1), m.start(1) + len(op), FLIP[op], f"{op} -> {FLIP[op]}", ln, text.strip()))
    for m in RANGE.finditer(s, 0, end):
        a, ln, text = line_of(m.start())
        if text.lstrip().startswith("//"):
            continue
        out.append((m.start(2), m.end(2), "..", "upper bound ..= -> ..", ln, text.strip()))
        out.append((m.start(1), m.end(1), m.group(1) + " + 1", "lower bound +1", ln, text.strip()))
    return out


# `--features f`: the tests run with these cargo features too (a measurement build's code and
# tests are behind the feature `measurement`; without it their mutants survive unjudged).
FEATURES = []


def run_tests(pkg, limit_s):
    """The crate's tests on the mutant. A run past `limit_s` (a mutant that makes a test loop) is
    a kill: the whole process group, test binaries included, is stopped."""
    p = subprocess.Popen(["cargo", "test", "-q", "-p", pkg] + FEATURES, cwd=ROOT, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, start_new_session=True)
    try:
        out, _ = p.communicate(timeout=limit_s)
    except subprocess.TimeoutExpired:
        os.killpg(p.pid, signal.SIGKILL)
        p.communicate()
        return f"killed (a test hangs: over {limit_s} s)"
    except BaseException:
        # Stopped from outside: no cargo or test binary is left running on the mutant.
        os.killpg(p.pid, signal.SIGKILL)
        raise
    r = subprocess.CompletedProcess(p.args, p.returncode)
    if r.returncode == 0:
        return "SURVIVED"
    failed = sorted(set(re.findall(r"---- ([A-Za-z0-9_:]+) stdout ----", out)))
    if not failed:
        return "build-error" if "error[" in out or "could not compile" in out else "killed (no test name)"
    return "killed by " + ", ".join(f.split("::")[-1] for f in failed[:3]) + (" ..." if len(failed) > 3 else "")


def main(argv):
    out_path = None
    if "--out" in argv:
        k = argv.index("--out")
        out_path, argv = argv[k + 1], argv[:k] + argv[k + 2:]
    if "--features" in argv:
        k = argv.index("--features")
        FEATURES[:] = ["--features", argv[k + 1]]
        argv = argv[:k] + argv[k + 2:]
    if len(argv) < 2 or argv[0] not in ("list", "run"):
        raise SystemExit(__doc__)
    todo = []
    for crate in argv[1:]:
        for p in rust_files(crate):
            todo += [(crate, p, *x) for x in sites(p)]
    if argv[0] == "list":
        for _crate, p, _a, _b, _new, what, ln, text in todo:
            print(f"{os.path.relpath(p, ROOT)}:{ln}: {what}  {text[:110]}")
        print(len(todo), "mutants")
        return 0
    dirty = subprocess.run(["git", "status", "--porcelain", "--", "crates"], cwd=ROOT, capture_output=True, text=True).stdout
    if dirty.strip():
        raise SystemExit("crates/ has uncommitted changes; commit or stash them first:\n" + dirty)
    # A stop (SIGTERM from rgate or a terminal, SIGINT) raises SystemExit, so the `finally` below
    # puts the mutated file back before the script ends.
    for sig in (signal.SIGTERM, signal.SIGINT, signal.SIGHUP):
        signal.signal(sig, lambda *_: sys.exit(1))
    o = open(out_path, "w") if out_path else None
    # The time limit per mutant: ten times the unmutated run of each crate's tests (at least 60 s).
    limit = {}
    for crate in dict.fromkeys(c for c, *_ in todo):
        t0 = time.monotonic()
        base = run_tests(package(crate), 3600)
        if base != "SURVIVED":
            raise SystemExit(f"{crate}: the unmutated tests do not pass ({base})")
        limit[crate] = max(60, int(10 * (time.monotonic() - t0)))
    counts = {"killed": 0, "SURVIVED": 0, "build-error": 0}
    for crate, p, a, b, new, what, ln, text in todo:
        s = open(p).read()
        try:
            open(p, "w").write(s[:a] + new + s[b:])
            r = run_tests(package(crate), limit[crate])
        finally:
            open(p, "w").write(s)
        counts[next(k for k in counts if r.startswith(k))] += 1
        line = f"{os.path.relpath(p, ROOT)}:{ln}: {what}  {text[:100]}\n    {r}"
        print(line, flush=True)
        if o:
            o.write(line + "\n")
            o.flush()
    print(counts)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
