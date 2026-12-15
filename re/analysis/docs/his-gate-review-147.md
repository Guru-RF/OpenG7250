# HIS gate review 147: spec/draft 750e4817..ad70470b

Requested by openg7250 (15 Dec). Cleared spec/draft head before: 750e4817 (review 145).
Gap check: one commit, ad70470b, on 750e4817, no merge; ad70470b is origin/spec/draft.

## Scope (editorial, 0142)

- B10.7 "DDC0 beside a DUC stream": the phrase means while the owner's DUC I&Q feeds the DUC, so 1029 is read in full for it. Keyed with radio-formed CW or the tune carrier (A3.4c), the host's I&Q does not feed the DUC and is discarded as in item 3, and DDC0 runs at its rate. Item 3's list of discard cases gains that case.
- B4.8 `ddc0_keyed_max` and Annex P "Emulator keying and DDC0 build": the combined emulator build may carry 48 as its value under test. Every other build keeps 0 until the run has passed, and no build has a run-time override.
- CHANGELOG entry.

## Checks

1. Token scan over the diff and the commit message: no hit. No pin, register, address, clock or chip fact. 0xCF is the record offset cleared in review 144.
2. The text names only spec and product terms (A3.4c tune carrier, item 3, Annex P). Nothing is stock-derived.
3. Safety (0023, 0025): discarding the host's I&Q under radio-formed CW or tune changes no TX path. Those modes do not take host samples. The value 48 is limited to the gate-reviewed emulator-only build. No run-time override means a release build cannot be switched to it. No safe state is relaxed.

## Verdict

CLEARED, no findings. Cleared spec/draft head: ad70470b.
