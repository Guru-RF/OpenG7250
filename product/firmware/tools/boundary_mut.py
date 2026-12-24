#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
"""Boundary mutation of a crate's thresholds, by hand (no cargo-mutants needed): every <, <=, >,
>= in the crate's non-test code is flipped at its boundary (< to <=, <= to <, > to >=, >= to >),
and every inclusive range (a..=b) has its upper bound dropped and its lower bound raised by 1,
one mutant at a time; the crate's host tests then run. A mutant whose tests all pass survives: no
test sits at that boundary, or the boundary changes nothing (equivalent).

It reads and writes only this tree: each mutant is written into the source file and the file is
put back before the next, whatever happens. It refuses to run on uncommitted changes in crates/.

A mutant that makes a test hang (over ten times the unmutated run) counts as killed, and so does
one whose cargo test process tree goes above MEM_LIMIT_KB resident ("killed: memory"; a mutated
bound can make a test loop allocate without end). The peak resident size of each mutant's tree is
kept, and the run's peak and the mutants that hit the cap are printed at the end.

With --ops logic, the second operator set instead (coordinator, 10 Dec; fw-m2's list of the TX
path's logic without a comparison): && and || swapped, a ! dropped, a match arm's true or false
flipped, | and & swapped (bitwise and pattern alternatives; a swap that does not compile counts as
a build error), and an Option's .or(..) dropped.

usage: boundary_mut.py list|run <crate>... [--out FILE] [--features F] [--ops boundary|logic] [--files a.rs,b.rs]
  <crate>: a folder name under crates/ (safety, radio, store, update, proto, layout).
  list: the sites. run: every mutant, its result (the tests that kill it), and the counts.
  --files: only these files of the crates (by file name).
"""
import os
import re
import signal
import subprocess
import time
import sys
import threading

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)  # product/firmware
FLIP = {"<": "<=", "<=": "<", ">": ">=", ">=": ">"}
# A comparison operator with spaces around it (the code's style); not <<, >>, ->, =>, generics.
OP = re.compile(r"(?<=[\w)\]]) (<=|>=|<|>) (?=[\w(&*!-])")
RANGE = re.compile(r"[(]([\w. ]+?)(\.\.=)([\w. ]+?)[)]")
# The second operator set (--ops logic). A binary && or || between operands, spaced as the code's
# style (a closure's || follows "(" or ", ", so it is not matched).
LOGIC = re.compile(r"(?<=[\w)\]?]) (&&|\|\|) (?=[\w(&*!-])")
SWAP = {"&&": "||", "||": "&&", "|": "&", "&": "|"}
# A ! before an operand: not != and not a macro (name!), nor #![..].
NOT = re.compile(r"(?<![\w)\]!#])!(?=[\w(])")
# A match arm whose value is a bool literal.
ARM = re.compile(r"=> (true|false)\b")
# A bitwise | or & (or a pattern's |), spaced on both sides: not || or &&, not a closure's |x|
# nor a reference &x.
BIT = re.compile(r"(?<=[\w)\]]) (\||&) (?=[\w(!-])")
# An Option's .or( (not .or_else).
OR = re.compile(r"\.or\(")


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


# The test module: #[cfg(test)] followed by `mod tests` (fw-m4, 10 Dec). Other #[cfg(test)] items
# before it (a test-only constructor, a test hook) are skipped on their own; the code after them
# is the crate's and is mutated.
TEST_MOD = re.compile(r"#\[cfg\(test\)\]\s*\n\s*(?:pub(?:\([\w:]+\))?\s+)?mod tests\b")
TEST_ITEM = re.compile(r"#\[cfg\(test\)\]")


def non_test_end(s):
    """Where the file's non-test code ends: at its test module, or at the end of the file."""
    m = TEST_MOD.search(s)
    return m.start() if m else len(s)


def test_items(s, end):
    """The spans of the #[cfg(test)] items before `end` (not the test module): from the attribute
    to the item's end, its closing brace at depth 0 or its `;` before any brace."""
    spans = []
    for m in TEST_ITEM.finditer(s, 0, end):
        i, depth = m.end(), 0
        while i < len(s):
            c = s[i]
            if c == "{":
                depth += 1
            elif c == "}":
                depth -= 1
                if depth == 0:
                    i += 1
                    break
            elif c == ";" and depth == 0:
                i += 1
                break
            i += 1
        spans.append((m.start(), i))
    return spans


def code_spans(s):
    """The end of the file's non-test code (its test module, if any), and a function that tells
    whether a match at `at` lies in code (not in a comment, not in a #[cfg(test)] item)."""
    end = non_test_end(s)
    tests = test_items(s, end)

    def in_code(at):
        if any(a <= at < b for a, b in tests):
            return False
        a = s.rfind("\n", 0, at) + 1
        b = s.find("\n", at)
        text = s[a:b if b >= 0 else len(s)]
        code = text.split("//")[0]
        return not text.lstrip().startswith("//") and at - a < len(code)

    return end, in_code


def logic_sites(path):
    """The second operator set's mutants (--ops logic), as sites() gives them."""
    s = open(path).read()
    end, in_code = code_spans(s)

    def line_of(at):
        a = s.rfind("\n", 0, at) + 1
        b = s.find("\n", at)
        return s.count("\n", 0, at) + 1, s[a:b if b >= 0 else len(s)].strip()

    out = []
    for rx, kind in ((LOGIC, "logic"), (BIT, "bit")):
        for m in rx.finditer(s, 0, end):
            if in_code(m.start(1)):
                op = m.group(1)
                ln, text = line_of(m.start())
                out.append((m.start(1), m.end(1), SWAP[op], f"{op} -> {SWAP[op]}", ln, text))
    for m in NOT.finditer(s, 0, end):
        if in_code(m.start()):
            ln, text = line_of(m.start())
            out.append((m.start(), m.start() + 1, "", "! dropped", ln, text))
    for m in ARM.finditer(s, 0, end):
        if in_code(m.start(1)):
            v = m.group(1)
            ln, text = line_of(m.start())
            out.append((m.start(1), m.end(1), "false" if v == "true" else "true", f"arm {v} -> {'false' if v == 'true' else 'true'}", ln, text))
    for m in OR.finditer(s, 0, end):
        if not in_code(m.start()):
            continue
        depth, i = 1, m.end()
        while i < len(s) and depth:
            depth += {"(": 1, ")": -1}.get(s[i], 0)
            i += 1
        ln, text = line_of(m.start())
        out.append((m.start(), i, "", ".or(..) dropped", ln, text))
    return sorted(out)


def sites(path):
    """(start, end, replacement, what, line, text) of each mutant in the file's non-test code."""
    s = open(path).read()
    end, in_code = code_spans(s)
    out = []

    def line_of(at):
        a = s.rfind("\n", 0, at) + 1
        b = s.find("\n", at)
        return a, s.count("\n", 0, at) + 1, s[a:b if b >= 0 else len(s)]

    for m in OP.finditer(s, 0, end):
        a, ln, text = line_of(m.start())
        code = text.split("//")[0]
        if not in_code(m.start(1)):
            continue  # a comment, the part of the line after //, or a #[cfg(test)] item
        if "impl<" in code or "where" in code.split():
            continue  # generics
        op = m.group(1)
        out.append((m.start(1), m.start(1) + len(op), FLIP[op], f"{op} -> {FLIP[op]}", ln, text.strip()))
    for m in RANGE.finditer(s, 0, end):
        a, ln, text = line_of(m.start())
        if not in_code(m.start(2)):
            continue
        out.append((m.start(2), m.end(2), "..", "upper bound ..= -> ..", ln, text.strip()))
        out.append((m.start(1), m.end(1), m.group(1) + " + 1", "lower bound +1", ln, text.strip()))
    return out


# The resident size above which a mutant's cargo test process tree (cargo, rustc, the test
# binaries) is killed: 4 GB. One mutant runs at a time, so the job's own need stays near this.
MEM_LIMIT_KB = 4 * 1024 * 1024

# How often the process tree's resident size is read, in seconds.
POLL_S = 0.2


def tree_rss_kb(pgid):
    """The resident size, in KiB, of every process in the process group `pgid` (the mutant's cargo
    test was started as a session of its own, so its group holds cargo, rustc and the test
    binaries). Read with ps, on macOS and Linux alike."""
    r = subprocess.run(["ps", "-A", "-o", "pgid=,rss="], capture_output=True, text=True)
    total = 0
    for line in r.stdout.splitlines():
        f = line.split()
        if len(f) == 2 and f[0].isdigit() and f[1].isdigit() and int(f[0]) == pgid:
            total += int(f[1])
    return total


def run_watched(cmd, cwd, limit_s, mem_limit_kb):
    """Run `cmd` in a process group of its own; kill the whole group if it runs past `limit_s` or
    its resident size goes above `mem_limit_kb`. (status, output, peak KiB): status is "exit N",
    "timeout" or "memory"."""
    p = subprocess.Popen(cmd, cwd=cwd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, start_new_session=True)
    chunks = []
    reader = threading.Thread(target=lambda: chunks.append(p.stdout.read()), daemon=True)
    reader.start()
    t0 = time.monotonic()
    peak = 0
    status = None
    try:
        while p.poll() is None:
            rss = tree_rss_kb(p.pid)
            peak = max(peak, rss)
            if rss > mem_limit_kb:
                status = "memory"
            elif time.monotonic() - t0 > limit_s:
                status = "timeout"
            if status:
                os.killpg(p.pid, signal.SIGKILL)
                p.wait()
                break
            time.sleep(POLL_S)
    except BaseException:
        # Stopped from outside: no cargo or test binary is left running on the mutant.
        try:
            os.killpg(p.pid, signal.SIGKILL)
        except ProcessLookupError:
            pass
        raise
    reader.join()
    return (status or f"exit {p.returncode}", "".join(chunks), peak)


# The peak resident size of the run, and the mutants that hit MEM_LIMIT_KB.
PEAK = {"kb": 0, "at": None}
MEMORY_KILLS = []

# `--features f`: the tests run with these cargo features too (a measurement build's code and
# tests are behind the feature `measurement`; without it their mutants survive unjudged).
FEATURES = []


def judge(status, out, limit_s):
    """A mutant's result from its run: killed by a hang, by memory or by failing tests; a build
    error; or SURVIVED."""
    if status == "timeout":
        return f"killed (a test hangs: over {limit_s} s)"
    if status == "memory":
        return f"killed: memory (over {MEM_LIMIT_KB // (1024 * 1024)} GB resident)"
    if status == "exit 0":
        return "SURVIVED"
    failed = sorted(set(re.findall(r"---- ([A-Za-z0-9_:]+) stdout ----", out)))
    if not failed:
        return "build-error" if "error[" in out or "could not compile" in out else "killed (no test name)"
    return "killed by " + ", ".join(f.split("::")[-1] for f in failed[:3]) + (" ..." if len(failed) > 3 else "")


def run_tests(pkg, limit_s, what=None):
    """The crate's tests on the mutant, watched: past `limit_s` (a test loops) or above
    MEM_LIMIT_KB resident (a test allocates without end) the whole process group, test binaries
    included, is stopped and the mutant counts as killed."""
    status, out, peak = run_watched(["cargo", "test", "-q", "-p", pkg] + FEATURES, ROOT, limit_s, MEM_LIMIT_KB)
    if peak > PEAK["kb"]:
        PEAK["kb"], PEAK["at"] = peak, what
    if status == "memory":
        MEMORY_KILLS.append(what)
    return judge(status, out, limit_s)


def main(argv):
    out_path = None
    if "--out" in argv:
        k = argv.index("--out")
        out_path, argv = argv[k + 1], argv[:k] + argv[k + 2:]
    if "--features" in argv:
        k = argv.index("--features")
        FEATURES[:] = ["--features", argv[k + 1]]
        argv = argv[:k] + argv[k + 2:]
    find = sites
    if "--ops" in argv:
        k = argv.index("--ops")
        ops, argv = argv[k + 1], argv[:k] + argv[k + 2:]
        if ops not in ("boundary", "logic"):
            raise SystemExit(__doc__)
        find = logic_sites if ops == "logic" else sites
    only = None
    if "--files" in argv:
        k = argv.index("--files")
        only, argv = set(argv[k + 1].split(",")), argv[:k] + argv[k + 2:]
    if len(argv) < 2 or argv[0] not in ("list", "run"):
        raise SystemExit(__doc__)
    todo = []
    for crate in argv[1:]:
        for p in rust_files(crate):
            if only is None or os.path.basename(p) in only:
                todo += [(crate, p, *x) for x in find(p)]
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
            r = run_tests(package(crate), limit[crate], f"{os.path.relpath(p, ROOT)}:{ln}: {what}")
        finally:
            open(p, "w").write(s)
        counts[next(k for k in counts if r.startswith(k))] += 1
        line = f"{os.path.relpath(p, ROOT)}:{ln}: {what}  {text[:100]}\n    {r}"
        print(line, flush=True)
        if o:
            o.write(line + "\n")
            o.flush()
    print(counts)
    print(f"peak resident: {PEAK['kb'] // 1024} MB ({PEAK['at'] or 'an unmutated run'})")
    print(f"killed: memory ({len(MEMORY_KILLS)}):" + "".join(f"\n    {m}" for m in MEMORY_KILLS))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
