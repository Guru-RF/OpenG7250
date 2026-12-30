# HIS gate review 575: spec/draft 32b32083..074bdf0a (573 N1: an input that cannot be read)

Verdict: **FINDINGS**, one finding, one note. Cleared spec/draft head stays 32b32083.

## Range
- 32b32083 is an ancestor of origin/spec/draft 074bdf0a. One commit, no merges. 80db2f2f (0155) is held on top and is not reviewed here.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+14 -1): spec/CHANGELOG.md and spec/network-interface.md.
- Saved in .work/clean-room/r575/.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- spec's rv (as reported): lint 0, 610 ids, trace 0, regmap 0, scan clean.

## Content
- A paragraph above Table A3-2. While armed or keyed, a row whose input cannot be read (its reader failed, or its value unknown for a reason other than the build not being calibrated) acts as tripped:
  - UNKEY, and the next key refused, not latched (A3.1a), while the input stays unreadable;
  - whether or not P-SEN-2 lists that sensor;
  - with the plausibility row judging in addition, for the sensors it lists.
- This closes my 573 N1 as asked.
- The CHANGELOG has a line for it, and 32b32083's line now cites 573.

## On the two parts spec flagged
- **"Not latched ... while the input stays unreadable."** Agreed. It matches A3.1a. A firmware that marks a reader failed until a reset keeps the input unreadable by its own choice, which the text allows. A transient should not latch, which is fw-m4's B.
- **"A row whose input the hardware does not have ... is not judged."** Acceptable, with N1.

## F1: "with that row's limit id" is ambiguous when one reader fails
- TX_STATE [31:24] carries one limit id. A failed reader makes several rows unreadable at once:
  - on ADC1 (HIS 85): SWR, forward power, PA temperature, supply, current and RF-while-not-keyed;
  - and the plausibility row, LIMIT_SENSOR 9, trips too.
- "UNKEY with that row's limit id" does not say which id the one unkey carries. It also conflicts with fw-m4's planned C, which unkeys with LIMIT_SENSOR. Without a rule, tb cannot pin the id, and two firmwares may differ.
- **Fix: state the rule.**
  - A failed reader, detected as such, unkeys with LIMIT_SENSOR (9).
  - A single row whose own value is unknown for another reason unkeys with that row's id.
  - LIMIT_STATUS bit 16 + n is set for every row that tripped, so all of them stay visible.

  The reference-model case spec offers should then pin LIMIT_SENSOR for the failed reader. I agree it should be a test: armed, SWR's inputs left out of P-SEN-2, the reader failed, UNKEY with that id, the next key refused. That is one id more, worth it.

## N1: "the hardware does not have" must be a hardware fact
- A row is not judged only where HIS records the input as absent: the current row's "if any", per HIS-11 and record telemetry, B4.8.
- It must never be a firmware or calibration choice. Otherwise a build could declare an input absent and turn its row off, the fail-open this paragraph is meant to close.
- Add "(as HIS-11 records it)" or similar.

## Clean-room
Spec text on our own firmware's behaviour. No hardware value added, no stock behaviour.
