# HIS gate review 320: fw/v2-m4 838355c4..6605ef21 (0152 (a) cut S5)

Requested by openg7250 on 2026-12-25. One pushed commit on the product side (the firmware). It
is cut S5: the status packet and limits_step take the published reading as it stands, and
`latest()` is removed. openg7250 asked whether fresh()'s publish every SENSOR_READ_MS, which
bounds the words' age, is still pinned by a test.

## Range checks
- 838355c4, the cleared m4 head, is an ancestor of 6605ef21. origin/fw/v2-m4 is 6605ef21.
- There is one commit and no merges. Author and committer are on8st.
- 3 files changed, 19 lines in and 19 out: board/app/src/telemetry.rs, p2.rs and forbidden.rs.
- Saved for the record: .work/clean-room/r320/diff.txt and msgs.txt.

## Full line
rgate-test-6605ef21.log, run at the commit itself, shows:
- 325 "test result: ok", FAILED 0, FULL-LINE-OK 2;
- eleven ==RUN== and eleven CLIPPY-OK;
- "rgate: ended DONE code 0", and ==COMMIT== 6605ef21;
- slot A and slot B both 225804 bytes.

## Clean-room scan
The scan hits only the doc comment's register names (TLM_*, B9.4). There are no hits for
"stock", "V1.0.1", "V2.0.1" or "factory".

## Content
- **`published()`.** It returns `r.last` when ADC1 is Ready, and None when ADC1 is Off or
  Failed. It does no conversion.
  - The status packet (p2.rs, `status_pass`) takes it.
  - `limits_step` takes it right after `fresh()`.
  - `latest()` had only those two callers. In limits_step it never converted, because fresh()
    had just published. In the status packet it converted 5 channels one call in ten.
  - The values the limits use are unchanged, because they come from fresh() at every tick.
- **The age bound, openg7250's question.** It is still pinned.
  `the_limits_take_a_new_reading_at_every_tick_and_the_registers_the_published_one`
  (forbidden.rs, lines 3652 to 3659) asserts:
  - that `fresh()` contains `let raw = convert_all()?;`;
  - that it contains `>= pending::SENSOR_READ_MS { publish(raw, now); }`;
  - that limits_step reads `let raw = fresh(); let published = published();` in that order;
  - that `published()` converts nothing.

  Beside it, a const assert keeps SENSOR_READ_MS <= 10 (B9.4; radio telemetry.rs line 1236).
  Only latest()'s own cadence pin went, together with latest(). fw-m4's answer says the same.
  So the words are at most SENSOR_READ_MS old, plus the time to the next tick.
- **The build checks.** The status packet's words come from `published()`, and no `fn latest(`
  is left.

## Notes
- **N1 (fw-m4, a premise to state).** The bound now holds only while the safety tick runs
  whenever a status packet is built. Before this commit, latest() refreshed a stale reading
  itself.
  - The status packet goes only to a session owner, and limits_step runs in the same P2 pass
    (p2.rs line 1206), so this holds as far as I can see.
  - Still, one line in `published()`'s doc, or a build pin, would make it explicit: no status
    pass without the tick in that session.
- **N2 (wording).** Two doc texts still describe the old model:
  - telemetry.rs's module doc, lines 7 to 9: "a reading is made when the High Priority status
    packet asks for one ... so the idle radio gains no wakes";
  - radio tests/stop_bound.rs line 465: "telemetry::latest's SENSOR_READ_MS".

## Verdict
CLEARED, no findings. The age bound is still pinned. The cleared fw/v2-m4 head becomes 6605ef21.
