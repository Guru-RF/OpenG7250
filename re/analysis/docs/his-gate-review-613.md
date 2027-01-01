# HIS gate review 613: fw/v2-m4 61522506..6d05d6ac (compare output in the log; the commit-id reorder class)

Verdict: **CLEARED**, no findings, three notes.
- 610 N1 is closed.
- 610 N2 is met for 61522506's six ELFs against 08fa2302's (my rerun, below).
- Cleared fw/v2-m4 head: 6d05d6ac. This is tools only, with no firmware code; the radio hold carries.

## Range
- 61522506 is an ancestor of origin/fw/v2-m4 6d05d6ac. Two commits, no merges. Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
  - **0d76ab33:** 610 N1. compare-sections' lines are prefixed. test_compare_sections prints a summary and exits 1 on failure. build.sh keeps both outputs and self-compares A and B.
  - **6d05d6ac:** the "commit-id reorder" class.
- Files: board/compare-sections.py, board/test_compare_sections.py, build.sh. +361, -8.
  - The two removed asserts (main's exit codes) are kept, re-indented inside a capture at lines 283 and 284.
- Saved in .work/clean-room/r613/.

## Scans
- No message hits, stock and similar words 0.
- The only asserts "removed" are the two re-indented ones.

## Full line (fw-m4's log rgate-test-6d05d6ac, job myd1zgf3)
- ==COMMIT== 6d05d6ac74b2.
- 325 ok, 0 FAILED, 12 CLIPPY-OK, FULL-LINE-OK twice, 13 ==RUN==. DONE code 0, after 14 min.
- Flash: A and B each 225940.
- In the log:
  - "test_compare_sections: 22 tests, 0 failed: ok";
  - the A and B self-compares, every section equal, "result: pass";
  - the poll and sleep check lines.
- That closes 610 N1.

## My own checks
- test_compare_sections.py at 6d05d6ac, run here: 22 tests, 0 failed.
- **The six-ELF compare.** compare-sections.py at 6d05d6ac, run here on fw-m4's images of 08fa2302 against 61522506 (product A, B, boot; emu-keys-ddc0 A, B, boot).
  - Exit 0, all six "result: pass".
  - MOVWs, each at map(old) with no stale reference: 77 each for product A and B, 90 each for emu-keys-ddc0 A and B, 4 for each boot. 342 in all.
  - Output in .work/clean-room/r613/rerun.txt.
- **The pieces are a real swap of whole units** (app A):
  - old order [P0 2841][P1 2][P2 83];
  - new order [P2 83][P1 2][P0 2841];
  - P2 holds the start line with the revision, and P1 is the 2-byte terminator the span's edge cuts.
  - Boot: two pieces, 68 and 67 bytes, with 1 byte of padding.
- **The source diff 08fa2302..61522506** (condition 7) is comment lines in p2.rs, mgmt.rs and wdg_gap.rs, plus build tools and test scripts. I filtered the .rs, .toml, linker and lock changes for non-comment lines and found none. So the class backs carrying 08fa2302's DL1 group over to 61522506's sets.
- **MOVW references outside .text:** 0 MOVW/MOVT pairs into .rodata in any other allocated section (.fault_text, .data and the rest) of 08fa2302's A, B, boot and emu-keys-ddc0 A. N1's gap therefore does not reach this pair.

## Content: my conditions 1 to 7
- **(1) One span.** The span runs from .rodata's first differing byte to its last. It must hold each ELF's own header revision as a whole hex run, and the two revisions must be the same length. Every other section is equal, apart from the header's revision field and CRC; .text is checked under (3). Layout is checked before.
- **(2) The map.** It is built over the span alone, with the old revision swapped for the new.
  - Pieces of 8 bytes or more are taken longest first. Each is found once in the whole new span, at offsets no other piece holds.
  - A short leftover run in old is a piece only if it equals exactly one leftover run in new and no other leftover on either side. This is fw-m4's reading for the cut terminator, and I accept it: it is unique both ways.
  - Remaining bytes must be 0x00, with as many on each side.
  - fw-m4's reason for building the map from the span alone is sound: matching into the equal bytes beyond the edges had put a length byte onto the wrong string.
- **(3) .text.** A change must lie in a T3 MOVW on both sides (a MOVW halfword cannot be mistaken for a second halfword, because bit 15 is clear), with the same Rd.
  - The paired MOVT is the next MOVT of that Rd within 16 halfwords. It must be at the same offset and byte-equal.
  - The old address must be in a piece of the span, and the new one exactly map(old).
  - A MOVT further away fails closed.
- **(4) Completeness:**
  - every MOVW/MOVT pair in old .text whose target lies in a moved or unheld span byte, not changed to map(old), fails;
  - every aligned 32-bit word of every section with contents, the span included, that points there fails.
- **(5) Refusal tests** cover each case I listed, plus an updated literal word and a .data word into the span. There is one real-reorder pass test with its pieces and each MOVW.
- **(6) Output:** the span, each piece with its move, and each MOVW with Rd, old and new address and its piece. It goes into the set's evidence.
- **(7) Scope:** stated in the script's doc. I check the source diff at the set review, as above.
- After a reorder pass, the result is ok only if the header's lines carry no "other". The earlier per-class lines for .rodata and .text are replaced by the reorder lines.

## Notes
- **N1: completeness covers MOVW pairs in .text only.** A MOVW/MOVT pair left stale in another code section (.fault_text, or RAM code in .data) would not be seen. Condition (4) covers every code section.
  - There are none in these images (above), so this pair is unaffected.
  - Fix before the class is used on another pair: scan every allocated section with contents for MOVW/MOVT pairs, as the word scan already does. Add a refusal test with a stale pair in .fault_text.
- **N2: object extent.** The tool checks each piece's bytes and each reference's start address, not the referenced object's length. An object split across two pieces that moved apart would pass.
  - Here the pieces are whole units (above).
  - At each use I check at the set review that the pieces read as whole strings or terminators. Optionally, the tool could show, for each piece boundary inside the span, the bytes on both sides in old and new.
- **N3: the old side must be the counted bytes.** The compared 08fa2302 ELFs are fw-m4's rebuild. fw-m4 says its emu-keys-ddc0 set equals the published set's bytes.
  - In the set evidence for any radio install that claims 08fa2302's DL1 group, give the sha256 of each old ELF used, matched against the SHA256SUMS of the sets the group ran on.
  - A compare for a later commit (6d05d6ac or after) is its own run.

## Clean-room
- Our own build tools and tests.
- No hardware fact beyond the Thumb-2 MOVW/MOVT encodings (Arm architecture, public).
- No stock behaviour, sequence or value. No emulator detail.
