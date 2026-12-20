# HIS gate review 177

- Range: tb/v1.1 4e13d259..bd854dcb (two commits, no merges). 4e13d259 is an ancestor of bd854dcb.
- Cleared HIS base: his/next 40d38eb1.
- Verdict: **CLEARED, no findings.** Cleared tb head bd854dcb.

## Commits

### 793d4cc0, model

- The High Priority status bytes 35–36 now carry the DUC FIFO's fill in samples, big-endian and saturating, as it is when the packet is built.
- This fixes a model bug: record status_fill bit 8 was set while the bytes stayed 0.
- Basis: spec B9.2. The status table row "31–32, 35–36 | DDC and DUC buffer depth in samples, from the firmware's own buffers | 0004" is in the cleared spec c3ffe6ce, network-interface.md.
- Bytes 31–32 stay 0, because the model holds no DDC samples.
- A cargo test is added. There is no hardware content.

### bd854dcb, bench

T-B10-58 is now judged from the image's own DUC depth in status bytes 35–36, read from every status packet the watch keeps:

- "under 5 ms" means below 960 samples in every status packet of the low interval;
- "at least 10 ms" means at or above 1920 samples.

960 and 1920 are 5 ms and 10 ms at the protocol's 192 kS/s. 0145 (c) is the spec basis, cleared in review 166.

Other changes:

- The gap is scheduled from RF on, after t_settle. This is fw-m4's account of our own firmware's drain start, not a hardware fact.
- emu's duc.fifo (review 170) is kept in the code behind `EMU_DUC_FIFO_USED = False`. No build writes TX I/Q to the FPGA, so duc.fifo would read 0. This was openg7250's decision, and it is a fact about our own builds.
- Catalogue note and units.

This is bench and model code only. No pin, register address, bus format or clock reaches the product side.

## Scans

- The token scan of `git diff 4e13d259 bd854dcb`: no hits.
- The commit-message scan hits "latch" once, in "the key latch". That is the key latch already cleared for key.log in earlier emu reviews.
- No stock-firmware content and no local paths.

## Safety (0023, 0025)

This is test and model code only, and no limit changes.
