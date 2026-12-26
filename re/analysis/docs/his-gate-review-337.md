# HIS gate review 337: tb/v1.1 5f2d18b8..3a643810

Verdict: **CLEARED**, no findings.
Cleared tb/v1.1 head: 3a643810.

## Range
- 5f2d18b8 is an ancestor of origin/tb/v1.1 3a643810. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed:
  - catalogue/build.py: TIMEOUTS["T-B5-23"] = 300, with its derivation;
  - catalogue.json: timeout_s 300 on T-B5-23;
  - testbench/t_p2.py (+44 -6);
  - the new unit/test_b5_23_timeout.py (+93).
- Saved in .work/clean-room/r337/.

## Scans
- Diff token scan: no hits. Message scan: no hits. stock, V1.0.1, V2.0.1, factory: 0.
- No assert was removed.
- The new unit file carries the joint MIT notice.

## Content
- **The budget.** It is derived from the row's own bench bounds in radio time:
  - the lease's power cycle and reach: 60 s (wait_reachable's bound);
  - per case: about 2 s of bursts, plus up to RENEW_TRIES (7) renewals. Each renewal waits up to T1 = RENEW_LEASE_S / 2 = 10 s, plus a 0.2 s burst.
  - That gives 60 + 2 x 73.4 = 206.8 s, or 208 s as rounded in build.py.

  300 s is at least 1.25 x the bound, and the unit test pins that. This is not a stock timing: the lease length and the RFC 2131 T1 are the bench's own choice.
- **The guard.** b5_23_guard(ctx, clock, r0) counts radio time from the row's start, so the power cycle counts. It mirrors T-B6-09's budget_left, cleared in 328 to 332.
  - It is checked before each case, for 3 s plus one renewal's wait where renew is set.
  - It is checked before each renewal burst, for the wait to its renewal plus the burst plus 1 s.
  - If a step does not fit, the guard writes a part naming it ("a bench limit, no verdict on the image") and sets no_pass. The row then cannot pass.
- **Can a bad image hide behind it?** The 331 F1 question. It cannot:
  - The budget is radio time, which the image cannot slow down.
  - The reach is still bounded by wait_reachable (Missing = fail, review 336).
  - Each burst's hp_rx +20 is judged as it runs. A judgement already written stays, including a fail.
  - The guard only stops steps not yet started, and with no_pass the row cannot become a pass.
  - With 300 s against a worst case of about 208 s, the guard should only trip if the bench itself overruns.
- **renewal_burst's early return.** It leaves through the existing finally, which stops sock.log. The "every burst missed" part is not written on that path, but the guard's own part and no_pass take its place.
- **Units (6):**
  - the catalogue covers the bound with margin;
  - B5_23_BUDGET_S equals the catalogue's timeout;
  - emu's observed 46.4 s plus a power cycle fits;
  - the pure fits edge;
  - a run-out gives a part with no pass;
  - renewal_burst stops at the guard before net.inject, with sock.log stopped in the finally.
- **Model.** openg7250 reports that T-B5-23 passes in U, L and S, in about 2.1 s, with the DHCP case a part as before. I did not rerun it.
- **Clean-room.** Bench timing only. The emulator's figures (13 time.wait calls, 46.4 s, 37.3 s emulated) are the bench's own calls as observed. There is no hardware fact and no stock behaviour.
