# HIS gate review 506: tb/v1.1 16a8bf9e..0a5aab3f (T-B10-51's PTT case and T-B10-32 per 2ba134a1)

Verdict: **CLEARED**, no findings, one note (N1).
Cleared tb/v1.1 head: 0a5aab3f.

## Range
- 16a8bf9e (cleared in 502) is an ancestor of origin/tb/v1.1 0a5aab3f. Two commits (3f0b545f, 0a5aab3f), no merges.
- Author and committer are on8st <258096273+on8st@users.noreply.github.com> on both.
- Saved in .work/clean-room/r506/.
- **Units:** I ran the full discover on a detached checkout of 0a5aab3f, since removed: 2121 tests OK.

## Scans
- Diff token scan: no hits. Message scan: "bias" and "latch", our own terms.
- stock, V1.0.1, V2.0.1, factory: 0. The scan shows only the catalogue hash.
- Removed asserts:
  - one renamed;
  - "a key after the release fails" replaced by "RF after the release fails" plus "the T and R bit alone is not the key". That follows 2ba134a1, and is no looser on RF;
  - the rest is spec prose in the import.

## Content
- **3f0b545f.** tb's product/spec tree is 5a5b735b, identical to spec/draft 2ba134a1's (cleared in 504). 75fc30f7 follows in tb's next import.
- **T-B10-51's break-in-clear PTT case,** per 2ba134a1:
  - "no element and no RF" means no SEND (hw.trace's SEND lines; rf.log send on the model), no rf 1, and no nonzero drive word over 300 ms;
  - "nothing latched" means TX_STATE unkeyed after;
  - the plan check is the release (key.log arrival) before the key of A3.1a (the settle's end);
  - on the emulator, press and release are placed 5 ms apart by net.inject.
  - Chain A's T/R bit inside the settle is no longer read as the key, as 2ba134a1 says.
- **T-B10-32,** per 503 and spec's answer, runs from the key of A3.1a to RF off:
  - the key is the relay move + `t_settle`, or without a relay move, item 4's first step;
  - RF off comes from `rf_off_of`: rf.log rf 0, else hw.trace's FPGA TX enable clear, else the TX_STATE push with bit 0 clear, else a part with `no_pass`;
  - never key 0 (the T/R return);
  - the bound is the underrun time to underrun + 10 ms, with the source named.
  - On the model, 76.5 and 75.5 ms.

## Note
- **N1. Small reference skews, all on the strict side for the upper bound.**
  - The key is taken as the first relay move + `t_settle`. Where the T/R or other relays are commanded later inside the same settle, the settle runs from the last command, so the true key is up to that difference later (0.19 ms in emu's trace).
  - The last fallback for RF off, the TX_STATE push, can come after RF off.
  - Both make the measured interval longer, so the upper bound (underrun + 10 ms) is stricter and the lower bound looser by that much. Neither can pass an RF-off that comes too late.
  - Take the key from the last relay command in the settle, and name a TX_STATE-push fallback as such in the detail. Next commit. Not blocking.

## Clean-room
Judging code and the spec import. No stock behaviour.
