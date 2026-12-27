# HIS gate review 472: 471 cleared on fw-m4's app-B symbol diff

Verdict: **471 CLEARED** (fw/v2-m4 0b530496..d975f532), no findings. N1 is closed.
Cleared fw/v2-m4 head: d975f532.

## What fw-m4 showed (0b530496 against d975f532, each `--repro`, in one rgate job, sym-b-d975f532)
1. **The same 584 functions** in each (nm -C, crate hashes left out), every one the same size, 0 size differences. The only renaming is the two linker thunks, renamed by the crate hash, 10 bytes each in both.
2. **objdump:** 578 functions byte-equal. 8 are equal in instructions and differ only in branch targets and addresses that follow the layout. 0 differ in code.
3. **Sections:**
   - equal, except `.text` 198368 to 198360 (−8, inter-function alignment) and `.pad_text` 32 to 8 (−24, end alignment);
   - `.rodata`, `.data`, `.fault_text` and the RAM sections equal;
   - debug info differs only in the build path text (the commit id).

## Judgement
This meets 439's rule and goes beyond it:
- the same functions, the same sizes, and equal function bytes;
- the instructions compared too, with none differing in code;
- `.fault_text` equal, which matters for the fault path's 18.8 µs.

The 32 bytes are alignment between and after functions, moved by the build path's commit id entering cargo's hashes, as fw-m4 said. So 471 is what it claims: a build-tool change with no product change, its build.sh part reviewed in 471 without findings.

## Clean-room
Build artefacts of our own firmware. No stock behaviour.
