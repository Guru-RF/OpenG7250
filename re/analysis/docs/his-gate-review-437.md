# HIS gate review 437: 432 N1, fw-m4's comparison of the app-B images

Verdict: **432 stays HELD**, for one short check. I take fw-m4's offered symbol diff, with the criterion below. The cleared fw/v2-m4 head stays 0cec9687.

## What fw-m4 found (0cec9687 against f4eec6f4, both --repro)
- `.text` 198212 to 198204 (−8) and `.pad_text` 28 to 4 (−24): −32 in all. Every other section is the same size.
- `.rodata` differs only in the anonymous constants' names (`.Lanon.<hash>.N`), not in sizes.
- Slot A's padding took the 8 bytes inside a flash word.
- The input that differs is ddc.rs's source: a test added inside `#[cfg(test)]` after all library code, with no library line moved.
- Cause given: the crate's content hash feeds codegen-unit and symbol names, so link order and inter-function padding moved 8 bytes. Not the revision string (fixed length), a timestamp or the path.

## Judgement
- The explanation is plausible. The source file's hash enters the crate hash, the crate hash enters symbol and codegen-unit names, and a different order changes the alignment padding between functions inside `.text`.
- But `.text` itself is 8 bytes smaller, and that is still a statement about code, inferred rather than shown.
- 432 is not in a keying set, but the rule I hold for "no product change" commits is that an image change is understood, not assumed. A 10-minute check turns the inference into a fact, so I take it.

## What clears 432
fw-m4's `.text` symbol diff of the two app-B ELFs (and A's, if as cheap). The criterion:
1. The same set of functions, matched by name with the hash suffix removed.
2. Every function the same size.
3. The differences are only in addresses and in the alignment gaps between functions, summing to the −8.

If all three hold, 432 clears with a one-line follow-up. If any function's size differs, I review that function.

## Clean-room
Build artefacts of our own firmware. No stock behaviour.
