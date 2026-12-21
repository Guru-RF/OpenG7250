# HIS gate review 208: fw/v2-m4 4a77bf73..5a3041be (the CH394's long polls on the load line)

Requested by openg7250, 2026-12-21. Range on origin, fetched. Cleared HIS base: his/next 4333c01a.

## Range

4a77bf73 is an ancestor of 5a3041be. There is one commit, no merges, and author and committer are
on8st.

### The counter

- `g7250_ch394::LONG_POLL_READS = 50`.
- `note_poll(reads)` adds one to `long_polls` (u32, wrapping) when `reads` is 50 or more.
- The two polls bounded by `poll_limit` count their reads exactly:

  | Poll | Reads when it succeeds at turn i | Reads when it ends Stuck |
  |---|---|---|
  | `command_taken` | i + 1 | `poll_limit` |
  | `read_u16_stable` | i + 2 (the first read plus the loop's) | `poll_limit` + 1 |

- `send_wait_polls` is not counted; its drops are `dropped_busy`, as before.
- No return value, error path, limit or order changes. This is a diagnostic only.

### Output

- net.rs copies the counter into `Stats::chip_long_polls`, beside `net_send_dropped`.
- `LoadReport` writes `chip_long_polls=N` last, after the two 1027 gaps. It is not in GET_STATS.
- The longest load line is now about 1522 bytes. tests/mgmt.rs raises its bound from 1500 to 1600
  and adds a lower bound of 1500, so the bound follows the line. The commit says so, as review 202
  O1 asked. The line is still under the 2048-byte ring, by about 520 bytes.

### Tests

The ch394 model test checks four cases: 49 reads are not counted, 50 are, Stuck is, and a stable
read is not. The load line's end is checked with every value at its maximum.

### Slot A

Slot A is 228276, which is -496 against 4a77bf73, although the change only adds code. fw-m4's
report (.work/reports/netcalls2-5a3041be.txt) compares the call sites in the net task:
- every timed path has the same number of call sites;
- the only differences are untimed shared tails (ExtiInputFuture drop, logring log, now,
  print_line) and one more `net::step` site;
- that is an inlining choice, with no change in what runs or in what order.

## Hardware content

Nothing new:
- the CH394, its Sn_CR register and the W5500 section reference were already in the cleared
  ch394 crate (HIS 40);
- the 16 MHz SPI clock is the product's own setting, already in net.rs;
- 50 reads is the product's own threshold;
- no stock sequence, value or timing appears.

## Scans

- Token scan: CH394, Ch394, Sn_CR and 16 MHz SPI. All are cleared or the product's own.
- Commit-message scan: CH394, Ch394, MHz, Sn_ and ch394. The same names.

## Test log

fw-m4's rgate-test-5a3041be.log is the rerun, job mxws9xvs-m5cmini-5624, at 5a3041be. It shows:
- "test result: ok" x294, FAILED x0;
- FULL-LINE-OK x2, ten ==RUN== and ten CLIPPY-OK;
- "rgate: ended DONE code 0", ==COMMIT== 5a3041be.

The first log was overwritten under the same label, as the request says.

## Observation

O1, which replaces review 202 O1: the longest load line is about 1522 bytes of the 2048-byte
ring. In the next count, read the ring's fill at a commanded reset (review 194 O2) with this line.

## Verdict

CLEARED, no findings. The cleared fw head is 5a3041be.
