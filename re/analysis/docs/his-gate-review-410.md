# HIS gate review 410: fw/v2-m4 988fc4f1..96ac206e

Verdict: **CLEARED**, no findings. The revert of 253cc532 is exact, as 389 asked.
Cleared fw/v2-m4 head: 96ac206e.

## Range
- 988fc4f1 (cleared in 402) is an ancestor of origin/fw/v2-m4 96ac206e. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+7 -44): board/app/src/net.rs, crates/radio/src/mgmt.rs and crates/radio/tests/mgmt.rs.
- Saved in .work/clean-room/r410/.
- **Full line** (rgate-test-96ac206e.log):
  - 325 "test result: ok", none with failures;
  - twelve ==RUN== and twelve CLIPPY-OK;
  - FULL-LINE-OK at the chain's end;
  - no FAILED;
  - ==COMMIT== 96ac206e;
  - "rgate: ended DONE code 0".
- **Flash:** A 224716, B 224716. That is 384 under ef9bbf45 on each, so 253cc532's temporary +832 is gone.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: three. They are 253cc532's own: the load line bound < 1950 and > 1860, and the STEP constants with STEPS 22. They go back to the earlier form.

## Content
- **An exact mirror.** I compared the sorted changed lines of 988fc4f1..96ac206e with those of 253cc532 reversed. They are identical, over the same three files (+7 −44 against +44 −7).
- **19d23008's 32-byte console chunking stays** (`const CHUNK: usize = 32;` in console.rs at 96ac206e). It was not part of 253cc532.
- **The measurement's result is reported before the revert:** the keyed management parts are each under 1 ms (release notes 4.1 and 404). So no split of the handling is needed for that path, which closes the purpose 389 set for the revert.
- **Clean-room.** Our own firmware's measurement code, removed. No hardware fact, no stock behaviour.
