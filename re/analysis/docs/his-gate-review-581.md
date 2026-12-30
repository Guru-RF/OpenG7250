# HIS gate review 581: spec/draft 2205d4bd..da0fbfa2 (net-task-ended, for fw-m4's 3045890a)

Verdict: **CLEARED**, no findings, two notes. Cleared spec/draft head: da0fbfa2. b5d5525d (0155) is held on 2205d4bd and is not reviewed here.

## Range
- 2205d4bd is an ancestor of origin/spec/draft da0fbfa2. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+13 -3): spec/CHANGELOG.md, spec/network-interface.md and spec/register-map.yaml (regenerated).
- Saved in .work/clean-room/r581/.

## Scans
- Diff token scan: no hits. Message scan: "register" (the register map).
- stock, V1.0.1, V2.0.1, factory: 0.
- spec's rv (as reported): lint 0, 611 ids, trace 0, regmap 0, scan clean.

## Content
- **A3.5 Entry** gains, after the dl1-cycle-counter case: "or the end of the firmware's network task, its run returning (logged net-task-ended; B2.2 ...), so that a radio is never left able to key with no limits running (INTERNAL_ERROR, Table B8-3)".
- **Table B8-3 code 19** and the register map's text gain the same case. No new code. The CHANGELOG has one Editorial line.
- **This is my condition from 3045890a's word.** A class-2 entry gives unkeyed, disarmed and TX blocked until a reset (A3.5 Effect), which covers every key path, PTT and the key inputs included, not only the network ones.
- **spec's three points:**
  1. "SEND" read as the CH394's socket send command, not the rear SEND line: right. The informative text says "a socket send on it". CH394 is a part already in the product and in cleared HIS (review 225).
  2. No normative paragraph of its own, the class-2 effect from A3.5 and Table B8-3: agreed. See N1.
  3. No test row: see N2.

## N1: how the fault is cleared with no network
- A3.5 Effect clears a class-2 fault by a reset: RESTART or a power cycle. With the network task gone, RESTART cannot arrive, so in practice only a power cycle clears it. A self-reset is also possible, if the firmware chooses it after the log entry.
- One informative sentence would keep an operator from waiting on a radio that cannot answer: with the network task ended, the console and the log are the only signs, and a power cycle is the way back.
- Not blocking.

## N2: a test row is worth its id
- This path exists only for safety: the limits run in the network task, and its end must not leave a keyable radio. An emulator case like T-A3-83 is worth the one id more:
  - a CH394 socket send that never ends, keyed;
  - RF gone first, then the fault 19 line `net-task-ended`;
  - no key on PTT or the key inputs afterwards;
  - no recovery but a reset.
- emu would need a fixture to hold a socket send. Ask emu and tb when 3045890a comes for review.

## Clean-room
Spec text on our own firmware's behaviour. The part name is from cleared HIS. No stock behaviour.
