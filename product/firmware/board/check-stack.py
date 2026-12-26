#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
"""Check that the stack holds the deepest call chain of the application. Usage:
check-stack.py <ELF>...

The stack lies between the end of .bss (_stack_end) and the log ring (_stack_start); below it is
.bss, so an overflow corrupts statics without a fault. The executor builds a task's future on the
stack before it moves it into the task's static (embassy-executor write_in_place), so a future's
size is stack at its spawn: a network task future of 43 KB once overflowed it at every start
(fw-512764a, a start loop with no line before the reset).

The bound, from the disassembly:
  - the frame of a function: its pushes (push, stmdb sp!, vpush, str with pre-decrement of sp)
    and its sp subtractions by an immediate, summed over the whole function;
  - its depth: its frame plus the deepest of the functions it calls directly (bl, and a b or
    b.w to another function: a tail call, counted as a call);
  - the need: the depth of main (cortex-m-rt; the executor loop) plus the deepest task poll
    (TaskStorage::poll, which the executor calls through a pointer) plus the deepest interrupt
    handler (vector 11 and up, one level of nesting) plus 32 bytes of exception frame;
  - plus RESERVE for what the disassembly does not show: calls through a register (blx; the
    formatting machinery among them), and a second nested interrupt.
A recursion is reported and its back edge counted once. A stack with less room than the need
plus RESERVE fails the build.
"""
import bisect
import re
import subprocess
import sys

RESERVE = 8192


def run(*a):
    return subprocess.run(a, check=True, capture_output=True, text=True).stdout


def regs(text):
    n = 0
    for part in text.split(","):
        part = part.strip()
        m = re.fullmatch(r"([a-z]+)(\d+)-[a-z]+(\d+)", part)
        n += int(m[3]) - int(m[2]) + 1 if m else 1
    return n


def analyse(elf):
    names, starts, frame, calls = {}, [], {}, {}
    cur = None
    raw_calls = []
    for line in run("arm-none-eabi-objdump", "-d", "-C", "--no-show-raw-insn", elf).splitlines():
        m = re.match(r"^([0-9a-f]{8}) <(.*)>:$", line)
        if m:
            cur = int(m[1], 16)
            names[cur] = m[2]
            starts.append(cur)
            frame[cur] = 0
            continue
        m = re.match(r"^\s+[0-9a-f]+:\s+(\S+)\s*(.*)$", line)
        if not m or cur is None:
            continue
        op, args = m[1], m[2].split("@")[0].split(";")[0].strip()
        if op in ("push", "push.w") or (op.startswith("stmdb") and args.startswith("sp!")):
            frame[cur] += 4 * regs(args[args.index("{") + 1:args.index("}")])
        elif op.startswith("vpush"):
            frame[cur] += 8 * regs(args[args.index("{") + 1:args.index("}")])
        elif op.startswith("str") and re.search(r"\[sp, #-(\d+)\]!", args):
            frame[cur] += int(re.search(r"\[sp, #-(\d+)\]!", args)[1])
        elif op.startswith("sub") and re.match(r"sp, (sp, )?#(\d+)", args):
            frame[cur] += int(re.match(r"sp, (sp, )?#(\d+)", args)[2])
        elif op in ("bl", "b", "b.w"):
            t = re.match(r"([0-9a-f]+) <", args)
            if t:
                raw_calls.append((cur, int(t[1], 16), op == "bl"))
    starts.sort()

    def owner(a):
        i = bisect.bisect_right(starts, a) - 1
        return starts[i] if i >= 0 else None

    for f, t, is_call in raw_calls:
        o = owner(t)
        if o is not None and (is_call or o != f):
            calls.setdefault(f, set()).add(o)

    memo, active, recursion = {}, set(), set()

    def depth(f):
        if f in memo:
            return memo[f]
        if f in active:
            recursion.add(names[f])
            return 0
        active.add(f)
        d = frame.get(f, 0) + max((depth(c) for c in calls.get(f, ())), default=0)
        active.discard(f)
        memo[f] = d
        return d

    sys.setrecursionlimit(100000)
    by_name = {v: k for k, v in names.items()}
    main = depth(by_name["main"])
    polls = [(depth(a), n) for a, n in names.items() if "TaskStorage<" in n and n.endswith(">::poll")]
    # The vector table: word 11 (SVCall) and up, each handler once (bit 0 is the Thumb bit).
    vt = run("arm-none-eabi-objdump", "-s", "-j", ".vector_table", elf)
    words = []
    for l in vt.splitlines():
        m = re.match(r"^ [0-9a-f]+ ((?:[0-9a-f]{8} ?){1,4})", l)
        if m:
            words += [int.from_bytes(bytes.fromhex(w), "little") for w in m[1].split()]
    irqs = []
    for w in set(words[11:]):
        a = w & ~1
        if a in names:
            irqs.append((depth(a), names[a]))
    syms = run("arm-none-eabi-nm", elf)
    at = {l.split()[-1]: int(l.split()[0], 16) for l in syms.splitlines() if len(l.split()) == 3}
    room = at["_stack_start"] - at["_stack_end"]
    poll = max(polls, default=(0, "none"))
    irq = max(irqs, default=(0, "none"))
    need = main + poll[0] + irq[0] + 32
    return room, need, main, poll, irq, sorted(recursion), sum(1 for f, t, c in raw_calls)


bad = []
for elf in sys.argv[1:]:
    room, need, main, poll, irq, recursion, _ = analyse(elf)
    print(f"check-stack: {elf}: stack {room} bytes; need {need} (main {main}, deepest task poll {poll[0]} {poll[1]}, deepest interrupt {irq[0]} {irq[1]}) plus {RESERVE} reserve: margin {room - need - RESERVE}")
    for r in recursion:
        print(f"check-stack: {elf}: recursion through {r} (counted once)")
    if need + RESERVE > room:
        bad.append(f"{elf}: the stack ({room} bytes) does not hold the deepest call chain ({need} bytes) plus {RESERVE} reserve")
if bad:
    print("\n".join(bad))
    sys.exit(1)
