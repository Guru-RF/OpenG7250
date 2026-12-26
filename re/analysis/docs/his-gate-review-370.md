# HIS gate review 370: tb/v1.1 1ece02a7..bf1559ce

Verdict: **CLEARED**, no findings. 363 N1 and 367 N1 are closed.
Cleared tb/v1.1 head: bf1559ce.

## Range
- 1ece02a7 is an ancestor of origin/tb/v1.1 bf1559ce. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Six files changed (+102 -13):
  - product/refmodel/src/radio.rs (+5) and tests/rfpath.rs (+20);
  - testbench/t_emu_a3.py and t_rx_loss.py;
  - unit/test_a3_76_keys.py and test_b11_18_edge.py.
- Saved in .work/clean-room/r370/.
- Units: I ran the full discover on a detached checkout of bf1559ce, since removed: 1919 tests OK, as tb reports.
- openg7250 reports:
  - the refmodel's rfpath tests at 51;
  - the model at bf1559ce: T-A3-76 U1 1001 of 1001, U2 1000 (one named drop at 51.6 ms), S 998 (three drops at 31 to 32.5 ms against S's 30 ms bound), with no coalesced, unreleased or late keys;
  - T-B11-18 skipped, with its stop-and-restart checks passing.

## Scans
- Diff token scan: no hits beyond tb's own words. Message scan: "latch", meaning the image's key latch.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: three, each replaced by a stricter form. Each list gains a third check, for the new sequence check, and one message is reworded, with a new failing case added.

## Content
- **363 N1. Closed.**
  - **The model.** The reference model now notes rf.log "ptt_release" at the packet that clears the PTT bit. This is model only: a note in our own reference model of the spec, not a hardware fact, and not V2.0.1-driven. A refmodel test checks three things:
    - the note comes at the clearing packet;
    - RF off follows within 10 ms;
    - keepalives with the bit already at 0 add no note.
  - **key_windows,** for a key with no unkey since the key before:
    - no release seen means the bench's pair, a named part;
    - a release seen, with RF off or the latch released within 10 ms of it, is a slow but correct unkey, and the key is then classed on (late, never or dropped);
    - a release seen with no unkey within 10 ms is "unreleased", a FAIL.
  - On the emulator, where rf.log notes no release, the label stays "coalesced", and the docstring says why.
  - Together this answers the note: the bench is blamed only when the radio saw no release, and a release left without an unkey within 10 ms (B10.5, A3.9a) fails.
- **367 N1. Closed.** stop_restart now also checks the sequence across the stop: the first DDC0 packet after the restart must be numbered one past the last before it (B11.7, B2.7). An unflagged skip there now fails. A packet lost on the host's own link would fail it too, which is the safe direction.
- **Clean-room.** Judging code, and a model-only log note. No stock behaviour, no hardware fact.
