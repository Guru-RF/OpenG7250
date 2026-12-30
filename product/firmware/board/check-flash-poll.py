#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
"""Check, in a built ELF, that each RAM flash routine's wait loop (board/common/src/flash.rs
wait_and_lock, inlined into flash_erase_from_ram and flash_program_from_ram) takes at least
g7250_safety::flash_wait::MIN_POLL_CYCLES core cycles a poll before the give-up (gate 596 N1): the
poll count's bound on a stopped cycle counter is only as good as that lower bound.

The loop is the routine's backward branch to its head (the busy test's bne). A poll before the
give-up feeds the IWDG (the store of 0xAAAA to IWDG1_KR), so its shortest path is the shortest
path through the loop's branches from the head to the backward branch that passes the feed. The
Cortex-M7 issues at most two instructions a cycle, so that path's instruction count, halved and
rounded up, is a lower bound of its cycles (loads and stores and taken branches take longer still).
The sampler (A3.6b, the pins) adds to a poll when on; the shortest path skips it.
Usage: check-flash-poll.py <crates/safety/src/flash_wait.rs> <elf>... (MIN_POLL_CYCLES is read from
the source, so the check and the constant cannot part).
"""
import re
import subprocess
import sys
from collections import deque

COND = re.compile(r"^(b(eq|ne|cs|cc|hs|lo|mi|pl|vs|vc|hi|ls|ge|lt|gt|le)|cbz|cbnz)(\.n|\.w)?$")
UNCOND = re.compile(r"^b(\.n|\.w)?$")
LINE = re.compile(r"^\s*([0-9a-f]{8}):\s+(\S+)\s*(.*)$")


def routine(elf, name):
    syms = subprocess.run(["arm-none-eabi-nm", "-S", elf], capture_output=True, text=True, check=True).stdout
    for l in syms.splitlines():
        p = l.split()
        if len(p) == 4 and p[2] in "tT" and p[3].endswith(name) and int(p[0], 16) >= 0x2000_0000:
            start, size = int(p[0], 16), int(p[1], 16)
            dis = subprocess.run(["arm-none-eabi-objdump", "-d", "--no-show-raw-insn", f"--start-address={start:#x}", f"--stop-address={start + size:#x}", elf], capture_output=True, text=True, check=True).stdout
            ins = []
            for d in dis.splitlines():
                m = LINE.match(d)
                if m:
                    ins.append((int(m.group(1), 16), m.group(2), m.group(3)))
            return ins
    sys.exit(f"{elf}: no RAM routine {name}")


def target(ops):
    m = re.search(r"([0-9a-f]{8})\s*<", ops)
    return int(m.group(1), 16) if m else None


def shortest(ins, src, dst):
    """Fewest instructions from index src to index dst (both counted), over fall-through and branches."""
    at = {a: i for i, (a, _, _) in enumerate(ins)}
    dist = {src: 1}
    q = deque([src])
    while q:
        i = q.popleft()
        if i == dst:
            return dist[i]
        a, op, ops = ins[i]
        nxt = []
        if not UNCOND.match(op):
            nxt.append(i + 1)
        if COND.match(op) or UNCOND.match(op):
            t = target(ops)
            if t in at:
                nxt.append(at[t])
        for j in nxt:
            if j < len(ins) and j not in dist:
                dist[j] = dist[i] + 1
                q.append(j)
    return None


def check(elf, name, min_cycles):
    ins = routine(elf, name)
    # The loop: the last backward branch (to an earlier address in the routine).
    back = [i for i, (a, op, ops) in enumerate(ins) if (COND.match(op) or UNCOND.match(op)) and (target(ops) or a) < a]
    if not back:
        sys.exit(f"{elf}: {name}: no loop")
    b = back[-1]
    head = next(i for i, (a, _, _) in enumerate(ins) if a == target(ins[b][2]))
    # The feed: a store right after 0xAAAA is loaded, inside the loop.
    feed = None
    for i in range(head, b):
        if "#43690" in ins[i][2]:
            feed = next((j for j in range(i, b) if ins[j][1].startswith("str")), None)
            break
    if feed is None:
        sys.exit(f"{elf}: {name}: no IWDG feed in the wait loop")
    n = shortest(ins, head, feed) + shortest(ins, feed, b) - 1
    cycles = (n + 1) // 2
    print(f"{elf}: {name}: a poll before the give-up is at least {n} instructions, {cycles} cycles (MIN_POLL_CYCLES {min_cycles})")
    if cycles < min_cycles:
        sys.exit(f"{elf}: {name}: {cycles} cycles is under MIN_POLL_CYCLES {min_cycles}: the stopped counter's bound would give up early")


def main():
    src = open(sys.argv[1]).read()
    m = re.search(r"pub const MIN_POLL_CYCLES: u32 = (\d+);", src)
    if not m:
        sys.exit(f"{sys.argv[1]}: no MIN_POLL_CYCLES")
    min_cycles = int(m.group(1))
    for elf in sys.argv[2:]:
        for name in ("flash_erase_from_ram", "flash_program_from_ram"):
            check(elf, name, min_cycles)


main()
