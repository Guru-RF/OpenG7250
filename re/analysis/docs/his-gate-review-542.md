# HIS gate review 542: fw/v2-m4 040ac513..21e6ffb8 (gate 535's (A): the FactsPending host pin)

Verdict: **CLEARED**, no findings, two notes (N1, N2). Cleared fw/v2-m4 head: 21e6ffb8.
- The firmware outside `#[cfg(test)]` is unchanged from 040ac513, so the pin holds for 040ac513's code.
- With this review, **040ac513's release images (set 536, not the measurement and not the emu-keys images) are cleared by the gate for a non-keying radio-bench install (receive and management)**. Condition: the bench check right after the install. No SEND, no relay move, no drive, nothing on the DG-503 or the HackRF, and the rear SEND contact empty. The install itself still needs ON8ST's go. This clears no image for keying.

## Range
- 040ac513 (cleared in 535) is an ancestor of origin/fw/v2-m4 21e6ffb8. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+135 -0): keypath.rs, all inside its `mod tests`, each item `#[cfg(not(feature = "emu-keys"))]`.
- Saved in .work/clean-room/r542/.

## Full line (rgate my931zzo, fw-m4's log)
- `==COMMIT== 21e6ffb871d10141079afc63a2191402293142a1`.
- 325 "test result: ok", none failing, 12 ==RUN==, 12 CLIPPY-OK, FULL-LINE-OK twice (as before), no FAILED.
- "rgate: ended DONE code 0".
- Release flash: A 224908 (as 040ac513), B 224908 (040ac513: 224940). See N2.

## Scans
- Diff token scan: only `bias_safe`, the existing `SeqActuator` method name. Message scan: bias.
- stock, V1.0.1, V2.0.1, factory: 0.
- **Removed asserts:** none.

## Content
The test's `Board` is set against main.rs's `BoardRf` (`impl Keyer for BoardRf`):

| main.rs | The test |
|---|---|
| `run.start(&IN_FORCE, timing, &mut BoardSequence, now)` | `run.start(&IN_FORCE, timing, &mut pins, 0)`. `Pins` records every `SeqActuator` call |
| `drive_level` through the board's `DriveWriter` | the same type; a code is recorded |
| `relay_state` through `ChainALatch::on_state(state, &CHAIN_A_BITS)`, a release's all `None` | `on_state(state, &[None; ..])`; a frame is recorded |
| `key_timing` stored and given to the run | the same |

The test runs the key path with PTT and CWX edges (break-in and iambic, a DUC word, drive 255), with and without the relays. It also calls the board's key straight with permits for `Source::Ptt`, `Cwx` and `Key`. Every case asserts:
- the board's key was asked;
- every stop is `FactsPending`;
- no `SeqActuator` call (no pins out, key step, unkey step or bias safe);
- no drive code, no chain A frame, no unkey;
- `TX_STATE` bit 0 stays 0.

The release path in main.rs stops sooner than the test models. With a release's chain A bits no frame is latched, so `BoardRf::key` takes the not-latched branch (`abandon`, `Err(FactsPending)`) and never reaches `run.start`. The test always reaches `run.start`, so it pins the later of the two stops. Both refuse. On `Err`, main.rs calls `safe::reassert()`, which writes the safe levels only. The test does not model it.

## Notes
**N1. ATU_TUNE is not in the new test's source loop.**
- The commit message's "every source" covers Ptt, Cwx and Key; `Source::Atu` is not in the list.
- ATU_TUNE is refused before the board's key: `atu_tune` returns `NotCalibrated` without P-ATU-1 and `NotArmed` unless armed, and `tx_request(Source::Atu)` gives `NotCalibrated` (tx.rs's existing pin).
- If it got that far, its key is the same `BoardRf::key` and the same `FactsPending`. The board's `atu_step` gives `Some(false)`.
- This is enough for (A). When the test is next touched, add `Source::Atu` with an ATU-calibrated context, so the loop is truly every source.

**N2. B's size moved with no firmware change.**
- 040ac513: A 224908, B 224940. 21e6ffb8: A 224908, B 224908. 6ca83413's line: A 224940, B 224972.
- The A to B difference has been +32 (the two slots link at different addresses). Here it is 0, and only `#[cfg(test)]` code changed.
- The rule from 439 is that a size change is checked function by function. I take fw-m4's offer of the ELF section and symbol compare of 21e6ffb8's B against 040ac513's B.
- This does not touch the cleared images. Set 536 was checked against its own repro build. No 21e6ffb8 image is installed. But the compare is needed before the next image set is reviewed.

## Clean-room
Our own firmware and tests. No stock behaviour.
