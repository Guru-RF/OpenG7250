# HIS gate review 151: tb/v1.1 2eab37b2..6eec2fb1 (0142 rows)

Requested by openg7250 (15 Dec). Cleared tb head before: 2eab37b2 (review 148).
Gap check: six commits (c241ac9a, 7ceb40e2, 10dfba53, 0a14d9e7, 58a93644, 6eec2fb1), no merge; 6eec2fb1 is origin/tb/v1.1.

## Scope

- c241ac9a: the reference model sends record 1.2 (cap_version 0x00010002, cap_length 208, ddc0_keyed_max 0 at 0xCF); T-B4-12 in t_p2.
- 7ceb40e2: import of spec ad70470b. `git diff ad70470b 6eec2fb1 -- product/spec` is empty, so it is identical to the spec cleared in review 147.
- 10dfba53: the model's keyed DDC0 pause beside a DUC stream (reason 15; CW and tune run DDC0); refmodel tests.
- 0a14d9e7: T-B5-20 runs without a DUC stream.
- 58a93644: t_0142 with T-B5-25, T-B10-55, -56 and -57; catalogue rows, all with target emulator and also host; units.
- 6eec2fb1: T-B6-09's keyed half is judged only up to ddc0_keyed_max, and the rest is a part.

## Checks

1. Token scan over the non-spec diff and the six commit messages: the hits are record values from the spec (0x00010002, 0xCF), spec commit ids, and a 32-bit sequence mask in t_0142. No pin, register, address, bus or chip name.
2. Fixtures: bus.load, net.inject and time.wait (all cleared bench names), plus duc.feed by way of the earlier helpers. Nothing new.
3. Safety (0023, 0025): the keyed cases run only on the reference model (host) or the emulator (catalogue target emulator, also host). On the emulator only an image that keys runs them, and that is the combined build cleared in reviews 149 and 150. There is no radio target and no RF.
4. The model's keyed-pause behaviour follows spec B10.7 item 1 and ad70470b. It is product-side model text, not emulator or stock behaviour.

## Verdict

CLEARED, no findings. Cleared tb/v1.1 head: 6eec2fb1.
