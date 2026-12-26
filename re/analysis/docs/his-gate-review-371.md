# HIS gate review 371: spec/draft d067c539..73063464

Verdict: **CLEARED**, no findings. "No normative change" is right. Two notes (N1, N2) on the options' consequences, for ON8ST's choice.
Cleared spec/draft head: 73063464.

## Range
- d067c539 is an ancestor of origin/spec/draft 73063464. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+89):
  - decisions/0153-bounded-wait-and-the-send-release-step.md (new, proposed);
  - spec/CHANGELOG.md (a Decisions line, "proposed, not applied");
  - spec/traceability-auto.md (a row, 0 requirements and 0 tests, "proposed, not applied").
- Saved in .work/clean-room/r371/.
- openg7250 reports ff, lint 0 of 609, trace 0 and scan clean.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## No normative change
network-interface.md, the annexes and the tests are untouched. 0153 is "proposed", with Decision "Open (ON8ST)", and both the CHANGELOG and the traceability row say "not applied". Correct.

## The context, checked against the spec
- **Item 3.** A3.9a item 3 bounds the wait by `t_rf_off` + `t_settle` "from the edge". It names "an edge right after an unkey, while RF is going (item 1) or the deferred changes and the return to receive are being applied (item 4)" among the covered cases.
- **Item 4.** Item 4 fixes the order: RF gone, SEND released, the relays in a later write, then `t_settle`.
- **The contradiction.** An edge at the unkey can key no sooner than `t_rf_off` + *s* + `t_settle`, where *s* is the step from RF gone to the relay command. With *s* > 0, that misses the bound. The contradiction is real.
  - It is only softened where RF gone comes sooner than `t_rf_off`, through P-RF-3's threshold reading below `P_rf_off`. That does not apply in mode 1's fixed wait, which the emulator uses.
- **B10.5.** "the key latency is the longest time from the arrival of the edge to the key, the bound `t_rf_off` + `t_settle` of A3.9a item 3", and the underrun time is at least the key latency + 1.25 ms and at most 100 ms at the floor. So the budget is 98.75 ms, as stated.

## The options' consequences
- **(a) t_step in the bound.**
  - The arithmetic holds: `t_rf_off` + `t_settle` ≤ 98.75 − `t_step` = 93.75 ms at 5 ms.
  - The cost list is complete as far as I can see: A3.9a item 3, B10.5 Bounds, Table P-1 P-RF-3, A1.12 item 1, Annex P mode 1, T-A3-76, T-B10-32, an fw constant, and tb's bound.
- **(b) `t_settle` from the relay command.**
  - "As item 3a already counts it for the return to receive" matches T-A3-52: the key comes one `t_settle` after the switch to the TX state.
  - The stated cost is right: B10.5's key latency loses its number, and with it the underrun time's lower bound.
- **(c) Narrow item 3.** Right as stated: *s* is the firmware's own time, which a host cannot know.
- **Safety.** None of the three changes an unkey or its timing. Each either delays a key, by at most `t_step` under (a), or refuses it, under (c). The A3.4 limits, the keyed timeout and the backstop are untouched. So no option weakens a safety function. (a) narrows the hardware budget for P-RF-2 and P-RF-3, which are still unmeasured; 0153 says so.

## Notes
- **N1. The 5 ms has no measurement behind it yet.**
  - 0153 takes `t_step` = 5 ms from "the longest tick gap fw-m4's keyed-timeout bound assumes; gate review 358 N2". In 358 N2 I flagged that figure as an assumption that the build cannot check. It is not a measurement of *s*.
  - The only reading given is fw-m4's: 85 keys dropped at 55 to 64 ms, "always just past the bound", against a simulated bound near 50 ms. If that overshoot is *s*, it already reaches about 14 ms on the emulator, and (a) at 5 ms would not make item 3's case key.
  - Before ON8ST chooses the figure, 0153 should give *s* as measured on the f3857a77 rerun: the time from RF gone to the relay command, for the keys that keyed and for the drops. Then `t_step` should be chosen to cover it, or the firmware's step shortened to fit 5 ms.
- **N2. Under (a), *s* ≤ `t_step` becomes a firmware timing requirement.**
  - Option (a) turns item 4's step into a bounded figure. That makes it a firmware MUST under A3.10 ("load MUST NOT delay").
  - It should be stated as such and judged: T-A3-76's bound covers it on the emulator, and on the radio it belongs with the slower-steps check of the radio-day row (360).
  - 0153's cost list names T-A3-76's figures but not this new duty.
