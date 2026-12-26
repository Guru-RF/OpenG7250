# HIS gate review 373: tb/v1.1 bf1559ce..8352d389

Verdict: **CLEARED**, no findings. One note (N1).
Cleared tb/v1.1 head: 8352d389.

## Range
- bf1559ce is an ancestor of origin/tb/v1.1 8352d389. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+207 -30):
  - testbench/t_emu_a3.py and trace.py;
  - unit/test_a3_76_keys.py;
  - unit/test_trace_seq.py (new).
- Saved in .work/clean-room/r373/.
- Units: I ran the full discover on a detached checkout of 8352d389, since removed: 1926 tests OK, as tb reports.
- openg7250 reports the model: T-A3-75 passes in U and S; T-A3-76 U 1000 of 1001 (one named drop at 51.1 ms) and S 999 (two drops at 31 ms), order problems 0.

## Scans
- Diff token scan: pin names (PA10, PA11, PF6, PC7, PH11), all cleared HIS names, plus SPI1 and "latch" for chain A. These are tb's own test terms.
- Message scan: the same.
- stock, V1.0.1, V2.0.1, factory: 0.
- "Removed asserts": two hits are code lines whose variable is named `asserts`. The third is one test message, extended. No test assert is removed.

## Content
- **(1) Ordering by hw.trace's seq.**
  - send_line_changes can now return each change's write number (seq).
  - trace.later_in_same_us counts a move at SEND's release's own t_us as a later write only when every chain A write at that t_us (PA10, PA11, the SPI frame bytes) has a seq after the release's.
  - This is used in T-A3-76's band_change_order_lines, and in T-A3-75 only for a tie. Without seq, the order is by t_us as before.
  - **Within the spec.** A3.9a item 4 and spec 77b16ffd ask for the relays "in a later write" than SEND's release. Review 297 refused the same t_us only because nothing then ordered writes within one µs; hw.trace's seq now does. cd9a22ac makes PA10 its own write after the T/R lines, and emu's rerun shows seq 58 to 62 in one µs.
  - **Errs toward failing.** Any SPI byte at that µs with an earlier seq makes it false. With no seq, or no chain A write at that µs, it is false too.
- **(2) Key starts on the emulator from key.log's hp PTT edges** (b4 bit 1, socket arrival on the radio's clock, which is the arrival B10.5 counts from).
  - An edge under 10 ms after the last packet with the bit at 1 is B11.6a's ignored edge. It is counted apart, not as a key, and named as a part.
  - starts + ignored must equal n + 1.
  - Without key.log, or when key.log reports dropped entries, the key latch is used as before, with its window opening 100 µs before the latch (SEND comes 0 to 21 µs before it).
  - Verdict classes and fails are unchanged from 370.
- **Clean-room.** Judging code on our own fixtures. No stock behaviour, no hardware fact.

## Note
- **N1. The bench's 2 ms PTT pair can run into B11.6a's 10 ms rule.**
  - The bench releases PTT and presses again 2 ms later. B11.6a ignores a 0→1 less than 10 ms after the last packet with the bit at 1.
  - So whenever the bench's own keepalive with PTT at 1 came within about 8 ms before the release, the new edge is ignored and that retune is a part, not a test.
  - The radio is right to ignore it, and the run stays honest, because ignored edges are counted and named. But the judged set thins out, as in 341 N1.
  - If the ignored count is more than a few, tb can time the release so the new edge comes at least 10 ms after the last packet with the bit at 1. One way is no keepalive at PTT 1 in the 10 ms before the release.
