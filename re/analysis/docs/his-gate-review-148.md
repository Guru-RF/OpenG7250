# HIS gate review 148: tb/v1.1 b612de06..2eab37b2

Requested by openg7250 (15 Dec). Cleared tb head before: b612de06 (review 146).
Gap check: two commits (0b658da2, 2eab37b2), no merge; 2eab37b2 is origin/tb/v1.1.

## Scope

- 0b658da2: import of spec 750e4817 with its catalogue, no row change.
- 2eab37b2: T-EMU-BUSLOAD rows. The GET_STATS line keeps hp_gap_max_us, net_send_dropped and wdg_gap_max_ms; the steps entries are dropped from it. A new information line gives step_tick_us, step_duc_iq_us, step_events_us and step_send_us from the last "net: load" console line before the session and right after its end, read with console.log across boots. Units follow.

## Checks

1. Spec import: `git diff 750e4817 2eab37b2 -- product/spec` is empty, so it is identical to the spec cleared in review 145. The token scan hits in the diff (CH394, 17 MHz, 62 MHz, record offsets) all sit in that import and were judged in reviews 144 and 145.
2. tb code and the commit messages: no token hit. console.log is a cleared bench fixture (FIXTURES on emu/bench cefa4971; tb already uses it in t_a3 and t_a3_emu). "net: load" and the step_* keys are fw's own console text about its own pass steps. They carry no pin, register, address or bus name.
3. Information only. The actions of the rows are unchanged, and they stay unkeyed. Safety (0023, 0025): no effect.

## Verdict

CLEARED, no findings. Cleared tb/v1.1 head: 2eab37b2.
