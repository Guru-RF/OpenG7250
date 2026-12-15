# HIS gate review 131: spec/draft eaf03572..55f4b1e6 (decision 0141)

Date: 2026-12-15. Reviewer: openg7250-gate (RE side). Cleared HIS base: his/next 40d38eb1.

## Range

The range starts at the cleared head spec/draft eaf03572 (review 129), so there is no gap. It is
one commit with no merge, by on8st, and the start is an ancestor of the end. On origin,
spec/draft = 55f4b1e6.

### spec 55f4b1e6 (5 files, +131 -3)

- New decision 0141, accepted by ON8ST as option (a).
- B10.7 gains a "DUC I&Q bursts" paragraph:
  - the radio MUST take two packets back to back with no third within 2.5 ms;
  - it MUST take any sequence with packets at least 1 ms apart;
  - firmware note: read 1029 at least every 2 ms;
  - host note: a host SHOULD space packets at least 1 ms apart, at most two back to back.
- Table B2-2's 1029 row now says 2 ms instead of 2.5 ms and points to B10.7.
- Annex X1 gains D34, and new row T-B10-54 is added.
- The PR checklist and traceability-auto are updated.

## Traceability of the hardware figures

| Statement in 0141 or B10.7 | Source | Verdict |
|---|---|---|
| About 0.7 ms to read one 1444-byte datagram over SPI | 0054 and P-NET-1. HIS 40 gives about 17 MHz seen in use (MEDIUM). B10.7 says "at the SPI clock known to work (about 17 MHz, P-NET-1)", the wording settled in review 94 N1 | OK |
| "P-NET-1 at 50 MHz reads a packet in about 0.24 ms" | Only in 0141's Recommendation, as a hypothetical: a faster clock "would give the margin later". 50 MHz is below the chip's 62 MHz limit (HIS 40, VERIFIED, datasheet). It is not claimed to work on the board, and B10.7 says the figures do not depend on P-NET-1 | OK as a conditional |
| About 0.12 ms per packet on a 100 Mbit/s wire | The CH394 has a 10/100 MAC (spec analysis ch394-network-budget, from the datasheet). Arithmetic | OK |
| Port 1029 holds two packets (4 KB, 1452 bytes with the 8-byte header); the 16 KB receive pool is fully given out | Decision 0053, Table B2-2. The 8-byte header is CH394DS1 §12.2.4 (HIS 40, VERIFIED) | OK |
| "Sizes are powers of two" (alternative (b)) | The product's own rule, 0053 item 2 (pointer wrap not documented), not a chip claim | OK |
| "UDP: no flow control, a datagram that does not fit is dropped" ([CH394]); losses "without a count of their own" | Already stated in 0053 (seen on the emulator; [CH394] cited). It is the conservative reading: loss is possible and shows only in gap_1029 and as an underflow | OK, as before |
| Host behaviour (Thetis, piHPSDR, SparkSDR) | Public host source code at named commits. This is host software, not the radio's stock firmware | OK, not stock |

No statement draws on the stock firmware. The figures are the product's own requirements, sized
from the transfer time and the buffer split already in the spec.

## Safety (0023, 0025)

0141 is about receive throughput on port 1029. Losses beyond the figures show as gap_1029 and as a
DUC0 underflow (B10.5), which the existing keyed rules already handle. No key, RF or safety path
changes.

## Checks

- Token scan (r67/scan.py) hits:
  - CH394 and SPI or MHz, covered in the table above;
  - status byte 30 bit 2, the product's own status.
- No pin, register, stock sequence, timing or value, EEPROM calibration or crystal value appears.

## Verdict

CLEARED, no findings. The cleared head is now spec/draft 55f4b1e6. No findings are open.
