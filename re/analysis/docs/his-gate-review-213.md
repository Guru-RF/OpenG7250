# HIS gate review 213: tb/v1.1 94faaf5f..4fabc8b6

Requested by openg7250 on 2026-12-21, after the gate asked for a numbered review. The
range starts at the last cleared tb head, 94faaf5f (review 192). It has eight commits,
pushed, and openg7250 reviewed each before its push (clean export units, last 1614 OK).

| Commit | What it does |
|---|---|
| 1c2995dd | T-A3-81 (b) paced against SWR_REPEATED; the fault cleared before (c) and at the end. |
| 73c250dc, b53f803c | The sensor words moved in each trial; time.advance in steps of at most 300 s. |
| 5d8a39a0 | hw.trace reads SPI1 from spi_byte events too; chain A frames at the rising PA11 edge; a decoder gap fails the safe check. |
| bd1f4235 | T-A3-13: the watchdog standby's result and age noted. |
| 554b4a43 | T-A1-50: a DHCP borrow gap of 16 s or more; the repeat's wait converges on the radio clock. |
| 0cfaed0b | T-B5-23: a DHCP renewal's borrow placed under the bursts. |
| 4fabc8b6 | The spec f4b990b6 split: T-A3-81 and T-A3-73 time RF off from key.log's rf list, and SEND from the key off after it; testlist-format v1.13. |

## Range checks
- 94faaf5f is an ancestor of 4fabc8b6. The range has no merges. origin/tb/v1.1 is
  4fabc8b6.
- Author and committer are on8st on all eight.
- 35 files changed: 31 under testbench, and 4 under product/spec from the spec import.
- **Spec import:** `git diff f4b990b6 4fabc8b6 -- product/spec` is empty. The import
  equals the cleared spec head exactly.
- Saved for the record: .work/clean-room/r213/tb.diff and msgs.txt.

## Hardware terms, against the cleared HIS at f36227a6
All of them are in HIS 85:

| Term | HIS 85 |
|---|---|
| Chain A, latch PA11, OE PA10 | Pin table and the chain A text |
| Chain B, latch PH12, OE PH10 | Pin table and the chain B text |
| A chain A frame is one byte; a chain B frame is three bytes, MSB first, SPI1 | The frame text |
| The latch on the rising edge | MEDIUM |
| Bias channels 2, 7 and 8; the drive on channel 1 | The channel map |

**The MEDIUM tag.** tb uses the rising edge only for timing. The safe-state check takes
any edge, which is never weaker. That is the right way to rely on a MEDIUM fact. The
decoder-gap check makes the safe check stricter: it fails when the trace has SPI1 bytes
or PA11 level changes but no decoded frame.

**DRIVE_CH = 1.** This was already in t_emu_a3.py before this range. The spec ties it to
B10.8 and decision 0086, and HIS 85 gives channel 1 as the drive level. The new
T-A3-73 note reads the bench trace's `pa_dac` kind on that channel only to place the
REDUCE's drive 0 in time. It is information, and it leaves that timing as a part.

## Review 212's note for tb
The new key.log text (testlist-format v1.13, t_a3_81.py and t_emu_a3.py) names only
key.log, rf, t_us, on, from_rf, count_rf and next_rf, and says "the bench reads RF off".
It describes the rf list as the emulator's model of RF from the drive setting, not a
measured output. hw.trace's SEND is information only. The note is met.

The older helpers that still name chain A or channel 1 use HIS-cleared terms. Rewording
them is a nicety, and tb does it in its own commit, which comes as its own review.

## The four checks
- **Traceability:** pins, chains and channels trace to HIS 85. Registers and values
  (TX_STATE 0x02040000, FAULT_CLASS 0x0213, SAFETY_STATE, Table A3-2 and B8-2) are the
  product's own management interface from the spec, not stock items.
- **Tags:** the MEDIUM latch edge is used no more strongly than its tag allows.
- **Indirect leaks:** none. No stock sequence, timing, chosen value, format or default
  enters. The emulator speeds and run figures in the messages (a38194, 3683aa56) come
  from the product's own images.
- **Safety under 0023 and 0025:**
  - The safe-state check is stricter, with the decoder-gap failure.
  - The SWR pacing keeps three trips from falling inside 10 s, so the trials measure what
    the row asks for and do not step into SWR_REPEATED.
  - A class 2 fault ends the trials, and the bench never tries to lift it.

## Scans
- **Token scan of the diff:** 122 lines. The hits are chain A and B, PA10, PA11, PH12,
  SPI1, latch, the bias and drive channels, and the product's own register addresses and
  values. All of them are HIS 85 terms or the spec's own.
- **Commit-message scan:** 0x02040000 (TX_STATE), HIS 85, PA10, PA11, PH12, SPI1, SPI2,
  gpio, latch and register. These are the same cleared or product names. No withheld
  stock item is described.

## Verdict
CLEARED, no findings. The cleared tb head is now 4fabc8b6.
