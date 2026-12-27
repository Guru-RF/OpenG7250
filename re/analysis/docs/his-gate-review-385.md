# HIS gate review 385: fw/v2-m4 07d02618..ae240c9c

Verdict: **CLEARED**, no findings. Tests only. Check (b) of 27 Dec is largely met. One note (N1).
Cleared fw/v2-m4 head: ae240c9c.

## Range
- 07d02618 (cleared in 378) is an ancestor of origin/fw/v2-m4 ae240c9c. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed: crates/radio/tests/keyed_timeout_b10_5.rs (+97 -1). The one removed line is the empty `pins_back`, now recording. No assert is removed.
- Saved in .work/clean-room/r385/.
- **Full line** (rgate-test-ae240c9c.log):
  - 325 "test result: ok", none with failures;
  - FULL-LINE-OK 2;
  - eleven ==RUN== and eleven CLIPPY-OK;
  - no FAILED;
  - ==COMMIT== ae240c9c;
  - "rgate: ended DONE code 0".
- Flash is unchanged: A and B 224556.
- openg7250 reports the test passes in emu-keys, emu-keys-ddc0 and prf3-mode0.

## Scans
- Diff token scan: PA10 and PB14, cleared HIS names, in comments.
- stock, V1.0.1, V2.0.1, factory: 0.

## Content
- **What the test drives.** It uses the real KeyPath, TxCore and UnkeyRun with a recording board, over twelve entries:
  - the keyed timeout;
  - the maximum TX time;
  - the release;
  - a keyed retune;
  - PA disabled;
  - the arm's drop for each cause: host disarm, watchdog, fault, session change, session end, maintenance and link down.
- **What it asserts for each entry.**
  - The unkey's steps come once and in UNKEY_ORDER, then pins_back.
  - The T/R step comes at least `t_rf_off` (30 ms) after RF off.
  - SEND is released no later than the T/R step, in that order.
  - The T/R step's own pin list (safe_level_writes) has every T/R line before PA10, with PA10 last.
  - Chain A's frame after the pins rests on gate 303's layout pin.
  - The backstop's PB14-only rests on its existing pin.
- **What it proves.** This shows at host level that the key path's unkey entries share the one sequence in item 4's order. That is the MCU-side half of the T-A3-81 question. The emulator half is emu's store-exact rerun (check (d)).
- **What it does not cover.** The unexpected stop and the found-out reassert (383 N1; spec b998af1f's open item) are not covered. They follow in 90edbd24, as openg7250 says.
- **Clean-room.** Tests on our own firmware. No hardware fact, no stock behaviour.

## Note
- **N1. Add the SWR limit, and the other key-path unkeys.**
  - The entries include one limit, the maximum TX time. They do not include the SWR UNKEY of Table A3-2, which is T-A3-81 (b)'s own path, the one the question came from.
  - Nor do they include the key path's other unkeys: the CWX cap and the ATU tune time.
  - They are likely the same sequence through `unkey` and `unkey_limit`, but the test should show it. Add an SWR UNKEY entry (a reverse-power sample above S2, as T-A3-81 (b)), the CWX cap and the ATU time.
