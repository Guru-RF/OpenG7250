# HIS gate review 433: spec/draft cf351edf..bc907afc

Verdict: **FINDINGS**, two (F1, F2). The normative change itself is right, and nothing safety-relevant is weakened beyond the one margin noted below. The cleared spec/draft head stays cf351edf.

## Range
- cf351edf is an ancestor of origin/spec/draft bc907afc. Two commits (5d506100, bc907afc), no merges.
- Author and committer are on8st <258096273+on8st@users.noreply.github.com> on both.
- 7 files changed (+50 -19).
- Saved in .work/clean-room/r433/.
- openg7250 reports ff, lint 0 of 609, trace 0, regmap and scan clean.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## The normative change (0153 (a), ON8ST 2026-12-27)
Moved together and consistent in network-interface.md:
- **A3.9a item 3.** For an edge that waits on an unkey (one that arrives while still keyed, or while RF is going), the bound is `t_rf_off` + `t_step` + `t_settle`, counted from the later of the edge and the unkey. Every other edge keeps `t_rf_off` + `t_settle` from the edge.
- **`t_step` = 1 ms**, a firmware duty under A3.10. It covers the time from `t_rf_off` to RF gone being judged, plus the step from RF gone to the relay command (SEND released, then the relays in a later write, item 4).
- **B10.5.** The key latency now includes `t_step`, so `t_rf_off` + `t_settle` ≤ 97.75 ms. The arithmetic holds: underrun ≥ latency + 1.25 ms and ≤ 100 ms gives 100 − 1.25 − 1 = 97.75. The time to the unkey is not part of the key latency for an edge that arrives while keyed; that is reasoned in the text (the FIFO emptied at the unkey, B10.7).
- **The followers:**
  - A1.12 item 1 (97.75, and the underrun check with `t_step` + 1.25 ms);
  - Table P-1 P-RF-3 ("97.75 ms (98.75 ms less `t_step`, 0153)", in both places in the row);
  - Annex P "Measurement build" mode 1 (`t_rf_off` = 97.75 ms − `t_settle`);
  - T-A3-76 (the `t_step` duty at every unkey, and the keyed-retune bound);
  - T-B10-32 (the underrun floor with `t_step`);
  - the header, 0153's Status, Decision and Applied, the CHANGELOG, and traceability.
- **Analysis docs:** measurement-protocols.md guard time (step 3) and step 5's check; the radio-day keyed-timeout row (the `t_step` judgement on the radio).
- **bc907afc** records ON8ST's acceptance of the keying stop as relayed (27 Dec), in the checklist's stop item. That matches HANDOVER.

## Safety
- **Unchanged:** the unkey and key order (RF off, RF gone, SEND released, relays in a later write, `t_settle`, SEND), "no relay under RF", the threshold mode's "RF gone only below `P_rf_off`" (0116), and every reaction time of A3.
- **New, and tighter:** `t_step` is a duty the firmware did not have.
- **The bound for a waiting edge is longer, not shorter:** it counts from the later of edge and unkey. A key may wait a little longer. Nothing moves sooner.
- **The one margin given up** is the measurement build's mode-1 guard time: 97.75 ms − `t_settle`, 1 ms shorter than before. Relays may move 1 ms sooner after RF off on that build than under the old text.
  - The guard is still a fixed bound under 0123, and the build still keys only at limited power on the bench.
  - This is the cost of (a), which ON8ST accepted, so it is not a finding.
  - The radio day's mode-0 path (step 5) still requires the measured decay plus 10 % within the budget.

## Findings
- **F1. Live followers still at 98.75 ms.** Decisions 0022, 0088, 0116 and 0123, past CHANGELOG entries, the dated question file of 2026-11-30, m4-evidence and the 2026-11-30 open-points analysis are history and may keep 98.75. These live documents state the bound in force, and they did not move:
  1. **analysis/radio-day-checklist.md:126**, the bias-settle row: "B10.5's 98.75 ms check". It should be 97.75 (0153).
  2. **analysis/release-notes-r1.0-draft.md:160**, the P-RF-3 row: "`t_rf_off` + `t_settle` ≤ 98.75 ms". It should be 97.75 (0153).
  3. **analysis/his-open-questions-order.md:41**, row 7 (HIS-07): "`t_rf_off` + `t_settle` ≤ 98.75 ms". This is what the radio day asks the hardware to meet, so it should be 97.75.
  4. **open-questions-his.md:100**, the "Added by 0022 §57" line: either 97.75 or "98.75 ms (97.75 ms since 0153)", with the reason extended (key latency + `t_step` + 1.25 ms).
  5. **product-handover.md**'s decision table ends at 0152. It needs a 0153 row ("accepted (2026-12-27, (a))"). Its 0123 row ("guard 98.75 ms − t_settle") can stay as 0123's own text, if the 0153 row says it changed the guard to 97.75 ms − `t_settle`.
- **F2. The implementation follow-ups are not tracked.** fw/v2-m4 still implements 98.75:
  - calset.rs's `LatencyOver` (it refuses above 98.75 ms);
  - provisional_rf.rs's mode-1 guard (98.75 ms − `t_settle`, with its tests);
  - the underrun floor without `t_step`.

  tb has no `t_step` check yet in T-A3-76, and no `t_step` in T-B10-32's floor.

  Until fw follows, its guard is 1 ms longer than the spec's, which is the safe side. But it accepts a pair between 97.75 and 98.75 ms that the spec now refuses, and with `t_step` the underrun floor could then pass 100 ms.

  The checklist has no 0153 item. Add one (owners fw-m4 and tb), open until:
  - fw's LatencyOver, mode-1 guard and underrun floor follow 0153;
  - tb's T-A3-76 judges `t_step` at every unkey, and T-B10-32 adds it to the floor.

  Note that the j5 set (0cec9687) is built before 0153. Its keying clearance is judged on the rules it was built to, and the j5 runs do not include `t_step` until tb has it. The fw follow-up then needs its own full line.

## Clean-room
No stock behaviour. No hardware fact beyond the cleared HIS.
