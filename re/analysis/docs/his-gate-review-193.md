# HIS gate review 193: fw/v2-m4 12d05d7a..06ecebdb (table CRC-32, one image check in UPDATE_VERIFY, audit re-check)

Requested by openg7250, 2026-12-20, as 29e4ab83..06ecebdb. Range on origin, fetched. I reviewed
from the last cleared fw head 12d05d7a (review 190), so 29e4ab83 is included. Cleared HIS base:
his/next 4333c01a.

## Range

- 12d05d7a is an ancestor of 29e4ab83 and of 06ecebdb; three commits (29e4ab83, 423eee1c,
  06ecebdb), no merges. Author and committer on8st on each. No product/spec change.

## Scans

- Token scan: the CRC-32 constants (polynomial, check value 0xCBF43926 and table entries, all
  public IEEE 802.3 values), test seeds, "64 MHz HSI" (the product image's own clock), and HIS 80
  in the frame_writable comment. No stock value.
- Commit-message scan: MHz (the product clock), "register" (the CRC register), 0xCBF43926 and
  HIS 80. The disassembly cited is of the product's own image 3683aa56.

## Content

- 29e4ab83: review 189's O1 as a comment at `rx_frame::frame_writable`. It matches O1 and the
  HIS 80 MUST. Comment only.
- 423eee1c, CRC-32: a 256-entry table built at compile time from the old bitwise form, which
  stays as the reference. Tests check the standard value, table entries, the bitwise form over
  random buffers of every length 0 to 1100 with random splits and start registers, and two whole
  256 KiB fills. Standard algorithm, no hardware content.
- 423eee1c, one image check: `Stager::checks` returns the header of its `image::check_for`.
  A good verify stores it, and `Port::verify` hands it once (`take_checked`) to `judge_with`,
  which then skips its own second pass. The two checks use the same slot, RAM range and emulator
  test (forbidden.rs asserts this in the source). `checked` is cleared before every verify's
  checks and taken right after a good one, so a failed verify hands nothing (tested). The plain
  `judge` (at start and at ROLLBACK) still runs its own check.
- 423eee1c, the IWDG bound: `VERIFY_BOUND_MS` = 697 ms for a whole slot at 170 cycles a byte at
  64 MHz. Compile-time assertions tie it to the board's CORE_HZ and to the board's IWDG timeout
  less the watchdog task's 250 ms. All are product constants, not HIS or stock values.
- 06ecebdb, tx-lock-audit.md re-checked on 29e4ab83: the one changed audited path is the RF off
  of `BoardRf::unkey`, which now refuses a frame with bit 2 and faults (0146). That is a refusal
  only, and the statement is correct against reviews 188 and 189. Byte 23 is named, but no value
  is given for it.
- Safety under 0023 and 0025: no key, permit, fact, order or limit change. The verify change
  shortens the time without an IWDG feed. A reset during a verify is unchanged in kind.

## Test logs

fw-m4's rgate-test logs for 29e4ab83, 423eee1c and 06ecebdb: each "test result: ok" x285,
FAILED x0, FULL-LINE-OK, "rgate: ended DONE code 0", and the right ==COMMIT== line.

## Verdict

CLEARED, no findings. Cleared fw head 06ecebdb.

- O1 (observation): the 697 ms bound is a cycle estimate, and its flash-read allowance (10 cycles
  a read) is not measured. The next image set's emulator run of T-A1-07 and T-A1-08 should show
  the request-to-reply time well under 697 ms; emu measured about 741 ms on the old three-pass
  path. If it does not, the bound has to be re-derived before the image set is counted.
