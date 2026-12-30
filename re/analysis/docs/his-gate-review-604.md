# HIS gate review 604: fw/v2-m4 7cb933ef..08fa2302 (no sleep inside a DL1 span)

Verdict: **CLEARED**, no findings, one note.
- Closed: my add (2) after emu's time fault, and 603 N1 (the flash-poll lines are now in the counted log).
- Cleared fw/v2-m4 head: 08fa2302. The radio hold on 7cb933ef carries over to it (see N1).

## Range
- 7cb933ef is an ancestor of origin/fw/v2-m4 08fa2302. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files: board/app/src/rx.rs (a comment), board/check-no-sleep-in-handler.py (new), build.sh, crates/layout/tests/forbidden.rs. +113, nothing removed.
- Saved in .work/clean-room/r604/.

## Scans
- **Token hits:** EXTI15_10 and ExtiEnter/ExtiLeave (the DRDY vector, a cleared name, and our own handler names), "latch".
- stock and similar words: 0.
- No asserts removed.

## Full line (fw-m4's log rgate-test-08fa2302, job myakhkcr)
- ==COMMIT== 08fa23028b44.
- 325 ok, 0 FAILED, 12 CLIPPY-OK, FULL-LINE-OK twice, 13 ==RUN==. DONE code 0.
- Flash: A and B each 225940, +0 (a comment only in firmware code).
- check-flash-poll's six lines are now in the log: 39 instructions, 20 cycles against 16, on boot, A and B. That closes 603 N1.

## Content
- **The claim.** Every span the DL1 fail-safe judges starts and ends inside one EXTI15_10 entry:
  - ExtiEnter's CYCCNT read to ExtiLeave's;
  - ExtiEnter's read to the second service's read (dl1_entry_us).
- The only sleep in the image is embassy's thread-mode executor WFE. Thread code cannot run until the handler returns, so no sleep can fall inside a span. A real radio whose CYCCNT stops in sleep cannot latch dl1-cycle-counter this way.
- **check-no-sleep-in-handler.py**, run by build.sh beside each of the six image sets' faultmask checks (product and five test sets). It fails the build if:
  - a WFI or WFE lies outside embassy_executor's thread Executor::run, or that loop has no symbol;
  - anything but cortex-m-rt's main calls the loop directly.
- **It fails closed.** If the loop were inlined into main, its WFE would sit outside Executor::run and the build would fail. fw-m4 tried both failure paths on a copy. The check passed in this line under `set -eu`.
- **forbidden.rs:**
  - the two span ends on EXTI_ENTER;
  - dl1_entry_us's body;
  - dl1_cycles_us used on these two spans only;
  - the vector's handler order, with ExtiEnter first and ExtiLeave last;
  - no WFI, WFE or SLEEPONEXIT in any firmware source;
  - one sleep check beside every faultmask check in build.sh, and the script's two tests.
- **Observation, not a note.** The script resolves direct calls only. A call to Executor::run through a function pointer would not be seen. Nothing in the source does that, and Executor::run diverges and is reached from main alone, so this is accepted as is.
- **Context.** This answers the hardware side of emu's time fault (46fec538, with test fix e0851993). There the emulator, not the image, gave a 0-cycle span across the handler, and the firmware's fail-safe latched as the spec asks.

## N1: the counted DL1 group and 08fa2302
- The radio hold on 7cb933ef lifts when the DL1 group passes on the fixed emulator models and the two IWDG expiries are rechecked.
- This commit changes firmware code by a comment only (flash +0). Either:
  - fw-m4 states that the image sets' code bytes (A, B and the emu-keys-ddc0 set) are equal between 7cb933ef and 08fa2302, so the counted group on 7cb933ef carries over to 08fa2302; or
  - the counted group runs on 08fa2302.
- Any radio install from either still needs its own set review. The non-keying bench install stays 040ac513's release images (542).

## Clean-room
Our own firmware's build check and statement. The vector is a cleared name. No stock behaviour; no hardware value beyond the core's documented sleep behaviour.
