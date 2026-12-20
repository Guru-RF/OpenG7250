# HIS gate review 168

- Range: tb/v1.1 d386c5fd..6fd45bbc (12 commits, no merges). d386c5fd is an ancestor of 6fd45bbc.
- Cleared HIS base: his/next 40d38eb1. Spec cleared through c3ffe6ce (review 166).
- Verdict: **CLEARED, no findings.** Cleared tb head 6fd45bbc.

## Spec imports

- d0dcc5f7 imports spec 96e2fd4a. `git diff 96e2fd4a d0dcc5f7 -- product/spec` is empty.
- d13e6be0 imports spec ab24d9bf. `git diff ab24d9bf d13e6be0 -- product/spec` is empty.
- Both are ancestors of spec/draft c3ffe6ce, which is cleared. product/spec at 6fd45bbc differs from c3ffe6ce only by c3ffe6ce itself, an editorial checklist count.

## Commits

- acdaa0e2, model 0145. Keyed beside a DUC stream, at a rate up to ddc0_keyed_max, a DDC0 slot goes out only while the DUC FIFO holds at least 5 ms, one packet per slot. A packet that falls due while DDC0 waits is lost without intent: rx_lost, then byte 30 bit 0 in the next status packet, never reason 15. `--ddc0-keyed-max` sets record 0xCF (default 0) and is named in the model entry. This is the spec of 0145 (c), as cleared in 166. There is no hardware content.
- 2132c41d, T-A3-51. One dot is now 60 ms at 20 wpm, longer than t_settle (20 ms in the simulated set, Annex P). Test timing only.
- 569d4da3, T-B10-58, T-B10-55's second half and T-B10-56's note, as written in spec 96e2fd4a. The FIFO level is read through the bench's duc.fifo where offered.
- 6b372b8e and 8df309e4, the InjectedFeed timing. A chunk is never placed early; its lateness is made up by extra packets at the mean rate of 192 ksps. Bench code only.
- fd0fce47 and 88b73f07, model diagnostics on stderr. No hardware content.
- 97cb0d47 and 5a491756: Watch.reason, Watch.keyed and Watch.read read STREAM_STATUS without losing the stream; GapFeed for T-B10-58's low-lead run. Bench code only.
- d13e6be0, T-A3-81: A3.10 under a DUC stream, with cases (a) KEYED_TIMEOUT, (b) UNKEY on SWR above S2 and (c) REDUCE between S1 and S2.
  - The thresholds are the simulated Annex P values: S1 2.0, S2 3.0, and the 10 W, 3.6 W and 1.837 W readings derived from them.
  - The P_swr DAC code is read at run time. The 341 in the unit tests is a test fixture.
  - The chain A latch, SPI1, chain A bit 7, the drive DAC channel 1, t_rf_off, LIMIT_STATUS 0x0220 and follow_drive were all in tb before d386c5fd and are cleared there. Nothing new about the hardware is added.
  - The "48 to 62 ms pass" in the catalogue text is a measurement of our own fw on the emulator, not of stock firmware.
- 6fd45bbc: the model runs on one fixed port base, 39800, with no fallback. That gives UDP 40824-40827, 40829, 40835, 47050 and 47051, TCP 47090, and bench UDP 48800-48999. These are host port numbers, not a hardware fact.

## Scans

- The token scan of `git diff d386c5fd 6fd45bbc -- ':!product/spec'` gives 19 lines. All are terms already in tb or in the cleared spec: register, DAC, SPI1, chain A, LIMIT_STATUS.
- The commit-message scan hits "DAC" and "register" twice. These are the same cleared bench terms.
- No stock-firmware sequence, timing, value, format or default was found. No crystal, clock or EEPROM content. No local paths.

## Safety (0023, 0025)

- T-A3-81 tests the safety rows (A3.10) under load. It changes no limit.
- The model's 0145 gate loses DDC0 packets, never DUC samples, and it never unkeys for it.
- The port change keeps the model off the emulator's lane ports and the spec ports. The run fails rather than moving onto the emulator's ports.
