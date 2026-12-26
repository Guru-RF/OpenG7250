# HIS gate review 365: spec/draft 20297def..19d16964

Verdict: **CLEARED**, no findings. "Editorial" is right.
Cleared spec/draft head: 19d16964.

## Range
- 20297def is an ancestor of origin/spec/draft 19d16964. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+12 -2): spec/network-interface.md (B11.7, Table M-6 `rx_late`, T-B11-18) and spec/CHANGELOG.md.
- Saved in .work/clean-room/r365/.
- openg7250 reports ff ok, lint 0 of 609, trace 0, regmap clean and scan clean.

## Scans
- Diff token scan: only the [HIS] HIS 80 references, which are cleared.
- Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## Is it editorial?
Yes. The new sentence follows from B11.7 as it already stood, which is why it starts with "So".
- **Already in B11.7.** The paragraph says that across a stop, "samples the radio's buffers hold or take in until the reading stops, are discarded without a skip, without byte 30 bit [0] and without counting in `rx_lost`: a stop is no loss". An edge left from before the start, with its sample, is such a sample. Counting it in `rx_late` would count a stop as a loss, which the existing text forbids.
- **The time since the last read.** B11.7's estimate rule is "the time since the last sample read", and it applies only within one run ("Within one run of DDC0 (from its start or resume to its next stop)"). So counting that time from the start states what the run boundary already means.
- **Table M-6 `rx_late`.** It already excluded the first read after a retune, a rate change, and the key and unkey sequence. Adding "after DDC0 starts or resumes" names one more case of the same planned discard.
- **T-B11-18** judges the existing rule with more cases: a stop and restart raising neither counter and setting no byte 30 bit [0]. It also takes T-B6-09's window-edge rule for its `GET_STATS` windows, already cleared with T-B6-09.
- **No requirement moves.** The 660a2a4e image counting the edge as late was out of line with B11.7 as it already read, so the fix belongs in fw, not in the spec.
- **No radio check needed.** "The signal may run on at the rate while DDC0 is stopped; [HIS] HIS 80 does not say" is tagged correctly. The spec makes no hardware claim: the rule holds whether or not the signal runs on.

## Clean-room
Our own counting rule. No stock behaviour. No new hardware fact, and the open point is named as not in the HIS.
