# HIS gate review 439: 432 cleared on fw-m4's symbol diff

Verdict: **432 CLEARED** (fw/v2-m4 0cec9687..f4eec6f4), no findings. N1 is closed on criteria (1) and (2).
Cleared fw/v2-m4 head: f4eec6f4.

## What fw-m4 showed (0cec9687 against f4eec6f4, both --repro, both slots, nm, hash suffix removed)
1. **The same 583 functions** in each build, A and B. The only name mismatch is two linker thunks, for flash_erase_from_ram and flash_program_from_ram, 10 bytes each in both builds, renamed by g7250_board's crate hash.
2. **Every function the same size**, 0 differences. Function bytes are equal: A 202742, B 202756, the same in both builds.
3. **Not yet shown:** the gap sum over flash `.text` only. fw-m4's sum also covered RAM functions. One more job comes after the 0153 set.

## Judgement
- (1) and (2) settle the question N1 asked: whether code changed.
- With the same functions at the same sizes and equal function bytes, the 8 bytes `.text` lost lie outside every function. They are alignment gaps between functions, where the reordering (the crate hash renaming codegen units and symbols) moved them.
- No instruction a function holds is added or dropped.
- That matches fw-m4's cause: a test added inside `#[cfg(test)]`, with the source hash entering the crate hash.
- (3) would place the 8 bytes exactly. It is welcome when it comes, but it cannot change the verdict: whatever their address, they are not in a function.
- So 432 clears as a tests-only commit. Its content was reviewed in 432 (the TIMEOUT pin in ddc.rs's tests; full line 325 ok).
- **For later "no product change" commits:** a section-size change is checked the same way, same functions and same sizes, before it is accepted.

## Clean-room
Build artefacts of our own firmware. No stock behaviour.
