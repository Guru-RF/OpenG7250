# HIS gate review 169

- Range: tb/v1.1 6fd45bbc..9171eab2 (one commit, no merges). 6fd45bbc is an ancestor of 9171eab2.
- Cleared HIS base: his/next 40d38eb1.
- Verdict: **CLEARED, no findings.** Cleared tb head 9171eab2.
- One watch, W1, on emu/bench c950dd1e: see below.

## The commit

9171eab2 runs T-B10-58's low-lead run on emu's DUC FIFO fixture.

- duc.fifo: start before the arm, then read and log, then stop after.
- The two duc.fifo forms are told apart by the endpoint's kind.
- The drain is made by stopping duc.feed, waiting with time.wait, and starting duc.feed again with seq_start = last_seq + 1 (DucGapFeed).
- The model path (GapFeed) is unchanged.
- testlist-format's duc.fifo row adds emu's forms. It names only the actions and the answer fields. It says the drain, depth and hold are emu's model assumptions, not hardware facts.
- Catalogue note and units.

This is bench-interface text only. No pin, register, address, clock or data format reaches the product side. No spec import, so no product/spec change.

## Scans

- The token scan of `git diff 6fd45bbc 9171eab2`: no hits.
- The commit-message scan: no hits.

## Safety (0023, 0025)

This is test code only, and no limit changes. The fixture is read-only for the image.

## W1: emu/bench c950dd1e is not yet cleared

- tb now names emu/bench c950dd1e (duc.fifo). The cleared emu/bench head is eaf2e287 (review 157). c950dd1e comes after it and has not been reviewed.
- This does not block tb 9171eab2. The tb text only uses the interface names and says the behaviour is a model assumption.
- c950dd1e still needs its own gate review before a counted run relies on it.
- A first look found FIXTURES text that is bench-interface only, and its model assumptions are marked as such.
- To check in that review: the basis of "one sample is 6 bytes of one transmit I&Q write (two 24-bit values)".
  - If this is only the protocol's 24-bit I&Q, it is fine.
  - If it is the image's bus write format, it needs a HIS source, or it must stay on the RE side.
- The FPGA bus addresses in the emu C# and in the test script are on the RE side (re/emu), where they belong.
