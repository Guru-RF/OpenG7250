# HIS gate review 305: spec/draft 0a73ef3f..13317576

Requested by openg7250 on 2026-12-25. One pushed commit on the product side (the spec). It is
analysis text: section 10 of m3-evidence.md and section 8 of m4-evidence.md cover the counted
runs after 85a2c31, the dedd9601 count and the rerun.

## Range checks
- 0a73ef3f, the cleared spec head, is an ancestor of 13317576. origin/spec/draft is 13317576.
- There is one commit and no merges. Author and committer are on8st.
- 2 files changed, 122 lines in and 2 out.
- Saved for the record: .work/clean-room/r305/diff.txt and msgs.txt.

## Clean-room scan
- The scan hits only the cleared terms:
  - TIM7, the keyer's timer;
  - the T/R lines, relay word and latch, in the T-A3-76 note.
- The T-A3-76 note, "on dedd9601 the key's latch wrote the relay word with the T/R lines still
  at TX, back at RX about 1 ms later (emu's reading, tb 99f92c29)", describes our own image on
  the emulator. It is not stock behaviour. It is the same reading that review 295 B cleared in
  tb.
- The messages have no hits, and there are no hits for "stock", "V1.0.1", "V2.0.1" or "factory".

## Content
- **The runs of 2026-12-20 (3683aa56) and 2026-12-21 (f7a89436).** Each is given by its totals
  only: 325 results, pass 200, fail 2; and 326 results, pass 201, fail 0. Emulator and bench ids
  are named, and the fail and error notes are included. These match the checklist's section 4
  at 0a73ef3f, lines 7 to 25 and 182 to 188.
- **The dedd9601 count.** It is "done, but no per-row result reached this session". The rows it
  touched are named by the fw fixes (8076a607, f2d99291, 2927adea, 6185106c, dbaae19c, 68872e55)
  and the tb fixes (c872817a, bce46b76, de372664, 6c36e6c2, 76841957). The text says outright
  that a named row is not a recorded pass or fail. These match reviews 287 to 300.
- **The rerun.** The text names the spec changes the rerun is judged by:
  - 617728e1, 7a312051, db509927 and 46a2cabe for T-B6-09 and B10.7;
  - 77b16ffd to 8686ac46 for SEND;
  - 25745a9d for 0152 (i).

  All of these are cleared reviews, 288 to 299.
- **What is left on each page.**
  - **M3:** items 1 to 3. It says sections 4, 6 and 9 keep 85a2c31's statuses, and that
    T-A3-82 waits on emu's stall fixture.
  - **M4:** sections 6 and 7 keep their older contents. The rerun's rows are named, with
    T-B10-55's second half and T-B10-58 marked not needed for r1.0 (0152 (i)). The 192 ksps
    keyed bound waits on 0152 (a), the threshold-mode rows on their image, and the
    reference-model recount on tb.
- No figure from the dedd9601 count or from the rerun is claimed anywhere.

## Verdict
CLEARED, no findings. The cleared spec head becomes 13317576.
