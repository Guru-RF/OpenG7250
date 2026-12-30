#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
"""Check, in a built application ELF, that no sleep instruction (WFI, WFE) can run inside an
interrupt handler, so that every span DL1's fail-safe judges on the DWT cycle counter is counted
with the core clock running (gate's add (2) after emu's time fault, 30 Dec).

On the Cortex-M7 CYCCNT may stop in sleep while the core clock is gated. The spans DL1 judges
(rx.rs dl1_cycles_us: ExtiEnter's read to ExtiLeave's, and ExtiEnter's to the second service's
read) start and end inside one EXTI15_10 entry. A sleep there, or in a handler that preempts it,
could leave a span of 0 cycles and latch INTERNAL_ERROR dl1-cycle-counter on a radio idling
between interrupts. Thread code cannot run until the handler returns, so a sleep only in thread
mode is outside every span.

The check: every WFI and WFE in the image is in embassy's thread-mode executor loop
(embassy_executor::platform::thread::Executor::run), and that loop is called only from
cortex-m-rt's main (thread mode), never from a handler. Usage: check-no-sleep-in-handler.py <elf>...
"""
import re
import subprocess
import sys

FUNC = re.compile(r"^([0-9a-f]{8}) <(.+)>:$")
LINE = re.compile(r"^\s*([0-9a-f]{7,8}):\s+(\S+)\s*(.*)$")
SLEEP = re.compile(r"^(wfi|wfe)(\.n|\.w)?$")
CALL = re.compile(r"^(bl|blx|b|b\.w|b\.n)$")
THREAD_RUN = "embassy_executor::platform::thread::Executor>::run"
THREAD_MAIN = "__cortex_m_rt_main"


def check(elf):
    dis = subprocess.run(["arm-none-eabi-objdump", "-d", "-C", "--no-show-raw-insn", elf], capture_output=True, text=True, check=True).stdout
    cur, sleeps, run_addrs, calls = None, [], {}, []
    for line in dis.splitlines():
        m = FUNC.match(line)
        if m:
            cur = m.group(2)
            if THREAD_RUN in cur:
                run_addrs[int(m.group(1), 16)] = cur
            continue
        m = LINE.match(line)
        if not m or cur is None:
            continue
        op, ops = m.group(2), m.group(3)
        if SLEEP.match(op):
            sleeps.append((m.group(1), op, cur))
        if CALL.match(op):
            t = re.search(r"([0-9a-f]{7,8})\s*<", ops)
            if t:
                calls.append((cur, int(t.group(1), 16)))
    if not run_addrs:
        sys.exit(f"{elf}: no thread-mode executor loop ({THREAD_RUN})")
    for a, op, f in sleeps:
        if THREAD_RUN not in f:
            sys.exit(f"{elf}: {op} at {a} in {f}: a sleep outside the thread-mode executor loop could run inside a handler and stop CYCCNT in a DL1 span")
    for f, t in calls:
        if t in run_addrs and THREAD_RUN not in f and THREAD_MAIN not in f:
            sys.exit(f"{elf}: {f} calls the thread-mode executor loop: its sleep could run outside thread mode")
    print(f"{elf}: {len(sleeps)} sleep instruction(s), all in the thread-mode executor loop called from main only: no sleep inside a handler, so none inside a DL1 span")


def main():
    for elf in sys.argv[1:]:
        check(elf)


main()
