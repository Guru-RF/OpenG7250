# HIS gate review 359: tb/v1.1 cb799fb9..6179fd27

Verdict, per commit:
- **18362c60 (341 N1, T-A3-76): held**, with one finding (F1). Its check also fails on the model, and tb is still finding out why.
- **fe2067dd (341 N2, T-A3-81): cleared.** 341 N2 is closed.
- **6179fd27 (353 N1, N2 and 355 N1, T-B10-58): cleared.** Those notes are closed.

The cleared tb/v1.1 head stays cb799fb9, because 18362c60 sits under the other two. fe2067dd and 6179fd27 need no further review: they join the cleared head when 18362c60's fix clears.

## Range
- cb799fb9 is an ancestor of origin/tb/v1.1 6179fd27. Three commits, no merges.
- Author and committer are on8st <258096273+on8st@users.noreply.github.com> on all three.
- Seven files changed (+170 -21).
- Saved in .work/clean-room/r359/.
- Units: I ran the full discover on a detached checkout of 6179fd27, since removed: 1902 tests OK, as tb reports.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: four, each replaced.
  - test_a3_81's sensor-call lists grow from 2 to 4 calls, with a new check that no two calls are more than ALIVE_EVERY_US apart. That is stricter.
  - test_b10_58_drain's first wait now also subtracts the stop's 2 ms, following the new estimate.
  - test_b10_58_native's watch assert stays for the path without a radio clock, and a new test covers the radio-clock path.

## 18362c60, T-A3-76: held
- **What it does.** keys_reached counts SEND's assertions: the emulator's three lines, or the model's send. It needs at least n + 1 (the first key and the n retunes), and fewer is a fail. The detail gives the longest span between assertions. Relay and order judging are unchanged.
- **F1. The check's name claims a timing it does not test.**
  - The check is named "each key reached SEND within the hold … before the next unkey". The commit message says the same ("each within the hold before the next unkey").
  - But the judgement is only `len(asserts) >= n + 1`. A key whose SEND comes late, after its hold and after the next unkey, still makes an assertion edge, and still counts.
  - An extra assertion elsewhere, for example a bounce, could also make up for a missing one.
  - So the check catches a key that never reaches SEND, but not one that reaches it late. Late is exactly the case 341 N1 was about: "a slow image cannot thin out the judged set".
  - Fix: match each key to its own window. The test knows each `ptt=True` time; tb can take radio time from the key's set call, or the key edges from rf.log or key.log. Then require one SEND assertion within (key, key + hold], and report the keys with none, by index and time.
  - That also answers the open question on the model: a coalesced 2 ms PTT pair shows as a key with no release before it, while a real late key shows as an assertion outside its window.
- **The model's failure.** On the model, unlocked, 999 of 1001 keys reached SEND, with a 165 ms span, which is about two holds. tb is dumping the model's events. Until it is known whether this is a model artefact (a 2 ms release and press merged) or a late key, the check cannot be judged sound. I hold the commit for the fix together with F1.

## fe2067dd, T-A3-81 (b): cleared
- wait_alive splits (b)'s pacing wait into steps that end at each sensors_alive due time, and calls alive_if_due after each step. So no span inside the wait is longer than ALIVE_EVERY_US (5 s). Without a previous call, it is one step.
- Each trial's start check now counts from the previous trial's ts_us (from 354), falling back to stop_us or inj_us.
- The ALIVE comment now gives the right spacing.
- Verdicts are unchanged. The pacing itself (trip_wait_us, review 341) is unchanged, because only the wait is split.
- 341 N2 is closed.

## 6179fd27, T-B10-58: cleared
- **353 N1.** On the first long drain, the start estimate is now the stop's own radio cost (radio_us − t_stop, read right after the stop), not 0. Closed.
- **353 N2.** The level read after t_ref is noted in the code as the safe side, and hold_low corrects it. Closed as acknowledged.
- **355 N1.** watch_past watches the native pause until hw.observe's radio time passes resume_us, in steps of 10 ms, at most 1000 of them. Without hw.observe or resume_us, it watches for the plain length as before. Then it adds the 50 ms and reads the level. Closed.
- Judging, hold_low and the model path are unchanged.

## Clean-room
Bench and judging code on our own fixtures. No stock behaviour, no hardware fact.
