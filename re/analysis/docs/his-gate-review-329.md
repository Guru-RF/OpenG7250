# HIS gate review 329: fw/v2-m4 6605ef21..09eb8f02 (0152 (a) cut T6)

Requested by openg7250 on 2026-12-25. One pushed commit on the product side (the firmware):
- cut T6: `consume_into` gives the forward-power window one update per millisecond;
- a paired flash saving;
- the doc lines for 318 N1, 320 N1 and 320 N2.

## Range checks
- 6605ef21, the cleared m4 head, is an ancestor of 09eb8f02. origin/fw/v2-m4 is 09eb8f02.
- There is one commit and no merges. Author and committer are on8st.
- 6 files changed, 156 lines in and 6 out: duc_fifo.rs, net.rs, p2.rs, telemetry.rs, limits.rs
  and tests/stop_bound.rs.
- Saved for the record: .work/clean-room/r329/diff.txt and msgs.txt.

## Full line
rgate-test-09eb8f02.log, run at the commit itself, shows:
- 325 "test result: ok", FAILED 0, FULL-LINE-OK 2;
- eleven ==RUN== and eleven CLIPPY-OK;
- "rgate: ended DONE code 0", and ==COMMIT== 09eb8f02;
- slot A 225708 bytes (96 less), slot B 225740 bytes (64 less).

## Clean-room scan
The scan hits only the firmware's own doc text (TLM_*, read_1027) and the test's seed. There are
no hits for "stock", "V1.0.1", "V2.0.1" or "factory".

## Content
- **Merge.** A `Merge` holds the current millisecond's (ms, max, sum, n). A piece for the same
  millisecond takes the max and adds sum and n with saturation. A new millisecond flushes the old
  one as one `FwdWindows::run`, and `flush` sends the last.
  - `run` itself takes the max and adds with saturation, and every term is non-negative. So one
    merged run leaves the bin and its block exactly as the calls for each piece did.
  - The zeros of an underflow merge the same way, as n only.
  - Within a consume the milliseconds rise. A millisecond split across two consumes gets two
    runs, which add up the same way.
  - Each run still gets the packet's max, never below its own, so it stays on the safe side.
  - The last-non-zero time, the underflow mark and the whole-segment debug assert are unchanged.
- **The test.** `consume_into_s_merged_runs_give_the_window_sample_by_sample_0152_a_t6` covers
  20 random runs, with irregular push and consume steps and the FIFO running empty now and then.
  At every millisecond, the window equals a twin fed through `consume_into_unmerged` (the old
  form, test-only).
- **The paired saving.** `P2::duc_stream_running` and `limits::swr_above` are marked
  `#[inline(never)]`. That moves code out of line and leaves the results the same; the SWR
  comparison itself is untouched.
- **The docs.**
  - **318 N1:** start_write's comment says a short datagram is sent lean and waited for, and that
    today only DDC0's 1444-byte packets come there.
  - **320 N1:** telemetry.rs's module doc now states the premise. The words' age is bounded only
    while the safety tick runs in every pass that builds a status packet: from every 1027 check
    once due (A3.10), in the same P2 pass.
  - **320 N2:** the old "reading at ask" text is gone, and stop_bound.rs no longer names
    telemetry::latest.
- **A3.10's tick work.** The window's values are the same, so the limits get the same inputs.

**318 N1, 320 N1 and 320 N2 are closed.**

## Verdict
CLEARED, no findings. The cleared fw/v2-m4 head becomes 09eb8f02.
