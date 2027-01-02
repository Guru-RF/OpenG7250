# HIS gate review 621: tb draft branch tb/draft-b10-55-lead, c46c1382..4fc3b8b9 (local, read-only)

Range: four draft commits on tb's local branch, marked not for push,
reviewed from the last cleared tb head c46c1382 (review 622) through a
local fetch.

Verdict: **CLEARED as drafts, no findings.** They may go to tb/v1.1 once
the emulator A/B is shown to me: three runs each of T-B10-55, A at
e2843dee against B at the drafts.

## What changed

- **02a7ced8, T-B10-55.** At or below `ddc0_keyed_max`, the lead is
  built before the key by the feed alone, 1250 us a packet, within 0141
  item 2. The feed runs until the latest status packet's DUC depth reads
  2400 samples, at most 1.0 s more of radio time. The depth at the key is
  information.
  - The earlier `duc.feed {ahead}` burst is gone, with its unit. It sent
    8 packets 500 us apart, which is outside 0141 item 1.
  - The judgements stay: the keyed depth at least 1920 in every status
    packet, and 48 ksps keyed running without loss or underflow with
    gap_1029 flat.
- **024d9218, T-B10-58.** The top-up stops the feed and places packets
  1000 us apart (0141 item 2; it was 500), then restarts the feed.
  `topup_count(n) = ceil((1.25 n + 1) / 0.25)`, so 9 for one packet and
  44 for eight. The same spacing applies on the model. No judgement
  changed.
- **3ffddc0b, T-A3-27.** On the emulator the key is RF on (rf.log rf 1),
  judged at least t_settle less TOL_US after the later of the band's
  relay_word latch and the T/R step.
  - The 14 MHz word must be latched after the edge and before RF on.
  - The return is judged on what this build shows. After RF is gone come
    the unkey's frame with bit 7 clear and tr 0. No band other than the
    7 MHz word is latched after the unkey.
  - The reference-model path is unchanged.
- **4fc3b8b9, T-A3-20, -29, -52 and -54.** The same key, through
  `key_emu` and `settle_emu`.
  - T-A3-52's bound is now on RF on, which is stricter.
  - The DDC0-only deferral to the next unkey is a part on this build,
    because the build writes no chain A frame for a receive state.
  - T-A3-43 is unchanged; it is model only.

## Checks made here

- Range: ancestor ok, 0 merges, author and committer on8st, 0 stock
  words, no removed asserts outside the units that the new forms replace
  (the old `lead_topup` and `{ahead}` pins). The message hits (latch,
  bias, PA10, MHz) are bench terms already used in rf.log and the
  cleared rows.
- **The arithmetic.** The feed is stopped from the lead to one spacing
  after the last packet. So m packets take lead + m ms and add 1.25 m ms,
  a gain of 0.25 m less the 1 ms lead. For n packets' gain:
  - m = (1.25 n + 1) / 0.25;
  - n = 1 gives 9, n = 8 gives 44, as the code says.
  - LEAD_BUILD_DEPTH 2400 is 1920 (10 ms) plus two packets of 240.
- **No bound widened.** TOL_US stays 2 ms. The RF-on check is
  `rf_on - last >= t_settle + RF_DELAY_US - TOL_US`, with RF_DELAY_US 0
  as the bench sends DUC-specific byte 13. The keyed-depth and 48 ksps
  checks are unchanged.
- **The controls I asked for are in the units:**
  - `test_a3_27_settle` (11): RF on 15 ms after a real change fails;
    after the band latch alone fails; a word that never changes fails;
    another band's word fails; the bound is exact at t_settle less
    TOL_US; the return fails on key 0 before RF is gone, on no return,
    and on another band latched.
  - `test_rfpath_key_emu` (16): RF on early after the T/R step fails;
    another state at RF on fails; past the bound fails; an edge outside
    the return fails; no T/R step before RF on fails.
  - `test_0142`: with the lead met, DDC0 withheld keyed fails, reason 17
    with the margin held fails, and a keyed loss fails. The top-up's
    spacing is at least 1 ms.
- In a clean worktree at 4fc3b8b9, the units in `testbench` give Ran
  2306, OK.
- No hardware fact and no stock basis. l08c's emulator figures (21.30 ms
  and 20.85 ms) pass as fw-m4 and emu read them.

## Notes (no finding)

N1. The "later of the band latch and the T/R step" rule is the literal
reading of A3.9a item 2: t_settle since the last relay change, and the
T/R relay is a relay. Item 4 puts the T/R step inside the one settle, so
a firmware that keys t_settle after the band latch, with the T/R step
late in the settle, would fail here. That may be stricter than item 4
means. 08fa2302 passes with margin, so this is not urgent. Spec should
say which point item 4's settle runs from, and the row should follow it.

N2. T-A3-52's and T-A3-54's DDC0-only deferral is now a part on the
emulator build, because it has no receive frame to observe. The deferral
stays judged on the reference model, and stays open as a part for the
radio. It is listed as not covered on emu-keys, not dropped.

N3. `build_lead` waits on the depth the radio reports. Unkeyed beside
DDC0, the image reads port 1029 at about 66 % (dl2a). The 2400 may then
not be reached in 1.0 s, and the keyed depth check fails. That is the
right outcome, and it is where spec's 619 N1 (no floor on item 2's
reads) shows up. Name the depth reached at the key in the failure text,
as the information check already does.

Cleared as drafts: 4fc3b8b9 on tb/draft-b10-55-lead. The tb/v1.1 head
stays c46c1382 until the A/B is shown.
