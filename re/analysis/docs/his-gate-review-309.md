# HIS gate review 309: tb/v1.1 519e7d01..57629d6d (307 F1)

Requested by openg7250 on 2026-12-25. One pushed commit on the product side (the bench), text
only. It fixes review 307's F1.

## Range checks
- 519e7d01 is an ancestor of 57629d6d, and origin/tb/v1.1 is 57629d6d. The cleared tb head is
  82797dde, so this review covers 82797dde..57629d6d as a whole, with 307's range.
- There is one commit and no merges. Author and committer are on8st.
- 9 files changed, 36 lines in and 21 out.
- Saved for the record: .work/clean-room/r309/diff.txt and msgs.txt.

## Clean-room scan
- The hits are the cleared HIS 85 names in the new wording: chain A's T/R bit 7, and PC7, PF6
  and PH11.
- There are no hits for "stock", "V1.0.1", "V2.0.1" or "factory".

## Content
- **307 F1.** Every comment and docstring on the gate's list now reads, in some form, "chain A's
  T/R bit 7 (a T/R relay or PA-enable line, HIS 85), ordered with the relays (A3.9a), not
  SEND". That is spec 8686ac46's wording.
- **Beyond the list.** tb also fixed these:
  - t_a3_82.py's `outputs_after` docstring, which said "SEND is its bit 7 on the emulator";
  - two "every relay of A3.9a" lists in t_emu_a3.py;
  - the check names of T-A3-75 and -76: "the low-pass word; chain A's T/R bit 7 ordered with
    them".
- **Leftovers.** A git grep at 57629d6d over testbench and product/refmodel finds none of "one
  of the relays", "is a relay", "(a relay)" or ": a relay,".
- **The code.** No assignment, condition or assert changes. `SEND_BIT = 0x80` keeps its value;
  only its comment moves above it. The two check names change their text only.
- The t_m3_rfpath probe label stays until P-SYS-8, as 307 allowed.

## Verdict
CLEARED, no findings. 307 F1 is closed. The cleared tb head becomes 57629d6d, which covers
82797dde..57629d6d.
