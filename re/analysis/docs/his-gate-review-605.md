# HIS gate review 605: re/emu e0851993..22a6b71e (one sync point per machine, no double count)

Verdict: **CLEARED**, no findings, one note (N1).
- Read-only review ahead of the smoke, from emu's bundle (branch emu/timfix at 22a6b71e). The bundle verifies; it needs 007653f9, which this clone has.
- The push may follow the whole smoke's pass with no further gate step, if the pushed commit is 22a6b71e itself (same id, so the same tree).

## Range
- One commit on e0851993, no merges.
- Files: re/emu/docs/CLOCKS-model.md, re/emu/firmware-tests/bench/net_test.c, re/emu/models/csharp/G7250Dwt.cs, re/emu/models/csharp/G7250Tim.cs, re/emu/tests/fakebench/runner-selfcheck.json, re/emu/tests/fakebench/testbench/__main__.py. +144, -46.
- Everything stays inside re/emu. Nothing touches his/ or product/, and nothing goes to the product side.
- Saved in .work/clean-room/r605/.

## Scans
- **Token hits:** TIM2, TIM5, TIM6, TIM12 and the TIM2 base and enable bit in net_test's own scaffolding. These are generic reference-manual timer facts used by our own test image, in re/emu.
- stock and similar words: 0.
- No asserts removed.
- The message and comments name our own images (7cb933ef, e0851993), the smoke runs (hds24) and self-check ids. No stock behaviour, sequence or value.

## Content
- **One sync point per machine.** G7250Tim (every instance) and G7250Dwt now share one array per machine:
  - It is held in a ConditionalWeakTable in the AppDomain under one key, keyed on the machine object. The table is a BCL type, so two models compiled apart can use the same cast. A new machine gets a new array, and the table does not keep a removed machine alive.
  - It holds the sync instructions, time, MIPS, valid and hooked flags. Slot 3 is unused.
  - The hooked flag makes the first instance install the one SyncHook handler; the others skip it. If the hook cannot be installed, every instance falls back as before (valid stays 0, the read returns -1).
  - Every read and the hook lock the array. Both files carry the same code (diffed side by side).
  - This removes the cause of hds24's tim6_test 7 of 8: each instance's own largest-seen value moved only at that instance's own reads.
- **No largest-seen value.** A read takes core = sync time + (instructions since) / MIPS. If the synced time is later, the sync point moves to this read (its instruction count, the synced time), and the read gives the synced time.
  - Reads stay monotonic. Between moves, core rises with the instruction count. A move sets the point to a later time at a later count, and the synced time never falls.
  - Two reads with instructions between them never read equal. Every read is itself an instruction, so the count rises.
  - Because the move is shared, the next read on any timer or on CYCCNT counts from the same point.
- **The carry at a sync is kept.** p = sync time + (instructions since) / MIPS, and the new sync time is max(t, p).
  - After a move, p uses the move's count and time, so instructions from before the time source moved on are no longer counted twice.
  - With an exact time source, p is at most t, so the carry adds nothing. It only keeps reads from stepping back.
  - The double count in 46fec538 is named in CLOCKS-model.md and in T-EMU-25's comment. T-EMU-25's 20 us length check on the masked 4 s erase is the guard: hds24 read 4000059 us. CYCCNT, TIM5 and TIM12 agree with each other there, so only the length shows the error.
- **T-EMU-96's TIM2-against-TIM6 check.**
  - net_test's Fu starts TIM2 free-running with PSC 0 and ARR 0xFFFFFFFF, beside TIM6 at ARR 0xFFFF, on the same kernel clock. Each TIM6 read is followed by a TIM2 read.
  - The offset (TIM2 - TIM6) & 0xFFFF is taken against the first read's offset, sign-extended from 16 bits. A TIM6 read at or above 0xF000 is left out, because the model may hold a read there below the update.
  - The row checks min ≥ -32 and max ≤ 32 ticks (0.5 us), with at least 60 reads used. At 40 handlers that is 80 reads, about 6 % left out, so 60 is reachable.
  - The reply grows from 38 to 50 bytes; the runner reads 12 words and sign-converts words 9 and 10. TIM2 is stopped at the end.
  - The test is our own scaffolding on generic timer facts.

## Note
- **N1: the lag after an idle wake, to name in CLOCKS-model.md.** The old text named 46fec538's overstatement. The new text names the double count but not the error the new rule leaves.
  - After a WFI wake the synced time stands at the wake until the next sync. The instructions from the wake to the first read are not counted: if the read moves the point, they are dropped; if it does not, the read lacks the wait.
  - So a read in the quantum after a wake lags true time by up to min(wait, instructions from the wake to the read / MIPS). The next sync's max(t, p) takes t and catches it up. Reads stay monotonic throughout.
  - The lag is the short direction. A span on the image's own clocks (CYCCNT, TIM6, the backstop clock) that starts before an idle wait and ends inside that quantum reads short by at most that much.
  - This does not block 22a6b71e, the smoke or the push. DL1's spans lie inside one EXTI15_10 entry with no sleep between (review 604), so they are not affected.
  - Asked for: one sentence in CLOCKS-model.md giving the bound and its direction. Also, before a counted gap row (600's hp_gap_beside_us, T-A3-82 (f), 601 N2's command measure) is judged on the image's own clocks across a WFI, say whether it is read on the emulator's virtual time (hw.pcgap) or allows this bound.
