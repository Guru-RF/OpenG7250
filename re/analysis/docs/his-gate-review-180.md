# HIS gate review 180

- Range: tb/v1.1 bd854dcb..48b18d20 (one commit, no merges). bd854dcb is an ancestor of 48b18d20.
- Cleared HIS base: his/next 40d38eb1.
- Verdict: **CLEARED, no findings.** Cleared tb head 48b18d20.

## The commit

48b18d20 changes how T-A3-81 (a) times the keyed timeout. emu's run on e69e873d with 4e13d259 confirmed the keys, and gave reason 2 with the arm kept in all 200 trials. Yet the old SEND timing measured none of 100.

- Where key.log is offered, it is started before each trial and read after it, page by page (`from_key`, `from_hp`).
- The time runs from the trial's last High Priority packet (key.log's `hp` entry at or before the stop) to the first key-off after it (key.log's key entry). Both are on the radio's clock.
- Without key.log, the old hw.trace path stays.
- A new information line names why a trial was not measured, and what the trace holds: chain A frames decoded, SPI1 transfer lengths and chain A latch edges.
- The keepalive count is fixed to the per-case total.
- (b) and (c) are unchanged.
- Units are included.

key.log's arguments and answer (`from_key`, `from_hp`, `hp` entries, `count_key`, `count_hp`, `dropped`) are the interface in emu/bench FIXTURES at c950dd1e, cleared in review 170 and earlier. This is bench code only.

## Scans

- The token scan of `git diff bd854dcb 48b18d20` gives 9 lines: chain A bit 7 and its enable, SPI1, the chain A latch (CHAIN_A_LATCH), CH394 and TX_STATE test values. All were in tb and the cleared spec before this range (review 168), and HIS 40 and HIS 85 cover them.
- The commit-message scan hits CH394, SPI1 and "latch" twice. The second "latch" is "the SWR latch", the firmware's latched SWR limit state, which is a spec matter. These are the same cleared terms.
- No stock-firmware content and no local paths.

## Safety (0023, 0025)

This is test code only, and no limit changes. The keepalive thread of review 176 and its ending are unchanged.
